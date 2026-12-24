#!/usr/bin/env python3
"""Balanced 30 Hz PTY comparison of four existing executables (no builds).

    python3 scripts/perf_matrix.py A B C D --out target/matrix
    python3 scripts/perf_matrix.py --report target/matrix

Each round runs one single-binary perf_pty per arm per scenario. Keep all
attempts; any failure invalidates the matrix. Re-report from disk without
needing the executables. Compare run medians and median within-round deltas
(later label minus earlier; rates in percentage points). Totals separately
pool interval counts per scenario, never percentiles or cross-run gaps.
CPU is whole-process; frames, bytes and gaps use the measured window.
"""
import argparse
import itertools
import json
import math
import os
from pathlib import Path
from statistics import median
import subprocess
import sys

if __package__:
    from . import perf_pty as pty, perf_segments
    from .perf_compare import LABELS, ORDERS
else:
    import perf_pty as pty, perf_segments
    from perf_compare import LABELS, ORDERS

HARNESS = Path(pty.__file__).resolve()
SCENARIOS = ('idle', 'mixed')
METRICS = ('fps', 'cpu_pct', 'over_30hz', 'over_30hz_pct', 'excess_30hz_ms',
           'p99_excess_30hz_us', 'over_100ms', 'frame_bytes', 'bytes_per_s')


def plan(seconds, rounds):
    if type(seconds) is not int or seconds < 2:
        raise ValueError('need at least 2 measured seconds')
    if type(rounds) is not int or rounds < 1 or rounds % len(ORDERS):
        raise ValueError('rounds must be a positive multiple of four')
    return [f'{scenario}-{i:03d}-{arm}' for scenario in SCENARIOS
            for i, order in enumerate(ORDERS * (rounds // len(ORDERS)), 1) for arm in order]


def collect(out, paths, seconds, rounds):
    names = plan(seconds, rounds)
    binaries = {}
    for arm, path in zip(LABELS, paths, strict=True):
        path = path.resolve(strict=True)
        if not path.is_file() or not os.access(path, os.X_OK):
            raise ValueError(f'not executable: {path}')
        binaries[arm] = dict(path=str(path), sha256=pty.digest(path))
    out.mkdir(mode=0o700, parents=True)
    harness = pty.digest(HARNESS)
    pty.save(out / 'manifest.json', dict(seconds=seconds, rounds=rounds, binaries=binaries,
                                        harness_sha256=harness, plan=names))
    with (out / 'attempts.jsonl').open('x') as journal:
        for name in names:
            binary = binaries[name[-1]]
            cmd = [sys.executable, str(HARNESS), binary['path'], '--out', str(out / name),
                   '--seconds', str(seconds), '--repeat', '1', '--present-hz', '30',
                   '--independent-reader', '--memory-capture', '--reader-timing']
            if name.startswith('idle-'):
                cmd.append('--idle')
            print(name, flush=True)
            attempt = dict(name=name, argv=cmd, load_before=os.getloadavg(), rc=None)
            try:
                if pty.digest(Path(binary['path'])) != binary['sha256'] or pty.digest(HARNESS) != harness:
                    raise ValueError(f'{name}: binary or harness changed')
                with (out / f'{name}.log').open('xb') as log:
                    attempt['rc'] = subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT).returncode
            finally:
                attempt['load_after'] = os.getloadavg()
                print(json.dumps(attempt), file=journal, flush=True)
            if attempt['rc']:
                print(f"{name}: rc={attempt['rc']}; see {name}.log", file=sys.stderr)


def sample(folder, manifest):
    scenario, _, arm = folder.name.split('-')
    seconds = manifest['seconds']
    child = json.loads((folder / 'manifest.json').read_text())
    expected = dict(binaries={'A': manifest['binaries'][arm]}, harness_sha256=manifest['harness_sha256'],
                    scenario=scenario, seconds=seconds, repeat=1, idle=scenario == 'idle',
                    env=dict(pty.ENV, GTT_PRESENT_HZ='30'), independent_reader=True,
                    memory_capture=True, reader_timing=True)
    for key, value in expected.items():
        if child[key] != value:
            raise ValueError(f'{folder}: mismatched {key}')
    run = json.loads((folder / '01-A/run.json').read_text())
    if type(run['seconds']) is not int or run['seconds'] != seconds or (
            run['scenario'] != scenario or run['present_hz'] != 30):
        raise ValueError(f'{folder}: mismatched workload')
    perf_segments.analyze(run)  # Verify exit, schedule, duration, receipts, counts and coverage.
    gaps = run['gaps_ns']
    metrics = run['metrics']
    cpu = run['cpu_pct']
    for key in ('frames', 'frame_bytes', 'over_30hz', 'over_100ms'):
        if type(metrics[key]) is not int:
            raise ValueError(f'{folder}: invalid count {key}')
    if not math.isfinite(cpu) or cpu < 0 or any(type(g) is not int for g in gaps):
        raise ValueError(f'{folder}: invalid CPU or gaps')
    computed = dict(fps=(len(gaps)+1)/seconds, cpu_pct=cpu, bytes_per_s=metrics['frame_bytes']/seconds,
                    over_100ms=sum(g > 100*pty.MS for g in gaps), **pty.cadence(gaps))
    for key in METRICS:
        if key in computed and metrics[key] != computed[key]:
            raise ValueError(f'{folder}: inconsistent {key}')
    return dict(intervals=len(gaps), **{key: metrics[key] for key in METRICS})


def report(out):
    manifest = json.loads((out / 'manifest.json').read_text())
    names = plan(manifest['seconds'], manifest['rounds'])
    attempts = [json.loads(line) for line in (out / 'attempts.jsonl').read_text().splitlines()]
    failures = {a['name']: a['rc'] for a in attempts if a['rc'] != 0}
    if failures:
        raise ValueError(f'failed attempts (rc): {failures}')
    if manifest['plan'] != names or [a['name'] for a in attempts] != names:
        raise ValueError('incomplete, duplicate or out-of-order attempts')
    folders = {p.name for p in out.iterdir() if p.is_dir()}
    if folders != set(names):
        raise ValueError(f'missing or unexpected captures: {sorted(folders ^ set(names))}')
    samples = {}
    for name in names:
        try:
            samples[name] = sample(out / name, manifest)
        except (ValueError, KeyError, TypeError, IndexError, AttributeError) as exc:
            raise ValueError(f'{name}: invalid capture: {exc}') from exc
    summary = {}
    for scenario in SCENARIOS:
        rounds = [{arm: samples[f'{scenario}-{i:03d}-{arm}'] for arm in LABELS}
                  for i in range(1, manifest['rounds']+1)]
        medians = {arm: {k: median(r[arm][k] for r in rounds) for k in METRICS} for arm in LABELS}
        paired = {f'{b}_minus_{a}': {k: median(r[b][k]-r[a][k] for r in rounds) for k in METRICS}
                  for a, b in itertools.combinations(LABELS, 2)}
        # Faster arms deliver more frames. Keep both the absolute stall count
        # over equal durations and the fraction of actual intervals that missed.
        totals = {}
        for arm in LABELS:
            counts = {k: sum(r[arm][k] for r in rounds)
                      for k in ('intervals', 'over_30hz', 'over_100ms', 'excess_30hz_ms')}
            counts['over_30hz_pct'] = 100 * counts['over_30hz'] / counts['intervals']
            totals[arm] = counts
        summary[scenario] = dict(medians=medians, paired_medians=paired, totals=totals)
    return dict(samples=samples, summary=summary)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('binaries', type=Path, nargs='*')
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--out', type=Path, help='new directory')
    mode.add_argument('--report', type=Path, help='validate and print an existing matrix')
    parser.add_argument('--seconds', type=int, default=32)
    parser.add_argument('--rounds', type=int, default=4)
    args = parser.parse_args()
    if len(args.binaries) != (4 if args.out else 0):
        parser.error('supply A B C D with --out, no binaries with --report')
    try:
        if args.out:
            collect(args.out, args.binaries, args.seconds, args.rounds)
        result = report(args.out or args.report)
        if args.out:
            pty.save(args.out / 'report.json', result)
        print(json.dumps(result['summary'], indent=2))
    except (OSError, ValueError, KeyError, TypeError, IndexError) as exc:
        parser.error(str(exc))


if __name__ == '__main__':
    main()
