#!/usr/bin/env python3
"""Interleave four existing GTT libtest executables (no builds).

    python3 scripts/perf_compare.py A B C D --out target/comparison

Use builds with identical tour fixtures, controls, toolchain and hash format.
The tour exports tick/state/cell hashes, not the control bytes themselves.
This measures unpaced authority + paint + in-memory backend, not PTY/display.

Each round runs one fresh process per build. Four rounds balance positions
and immediate predecessors within rounds. Frame zero is cold, others warm.
Distributions use nearest ranks on actual total_ns, not summary percentiles.
Speedup is the median of paired round ratios (earlier label / later label;
>1 is faster). Limits are conservative two-sided 95% sign-test intervals for
the median assuming independent rounds, not independent frames. Fewer than
six rounds give no finite interval. Limits are pointwise, not simultaneous;
regressions are descriptive flags, not multiple-testing-adjusted findings.
"""
import argparse
from collections import defaultdict
import csv
import hashlib
import itertools
import json
import math
from pathlib import Path
import platform
import re
import statistics
import subprocess
import sys
import tempfile
import time

LABELS = 'ABCD'
ORDERS = ('ABDC', 'BCAD', 'CDBA', 'DACB')
TEST = 'postcards::perf_tour::world_tour'
COMMAND = ['--ignored', '--exact', TEST, '--test-threads=1', '--nocapture']
CASES = '''idle_spawn camera downtown_walk downtown_drive highway_speed sunhaven
canyon mountains helicopter high_flight climb roof interior lift rail sea storm
encounter collision atlas split_near split_far vehicle_transitions multiplayer'''.split()
PARITY = 'size mode case frame tick state visual'.split()
FRAMES = 'size mode case rep frame tick sim_ns paint_ns backend_ns total_ns'.split()
METRICS = ('mean_ns', 'p50_ns', 'p95_ns', 'p99_ns')


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def table(path, header):
    with path.open(encoding='ascii', newline='') as stream:
        rows = csv.reader(stream, delimiter='\t', quoting=csv.QUOTE_NONE)
        if next(rows, None) != header:
            raise ValueError(f'{path}: unexpected header')
        return list(rows)


def read_tour(folder, size, modes, frames, reference):
    parity = table(folder / 'parity.tsv', PARITY)
    raw = table(folder / 'frames.tsv', FRAMES)
    expected = len(CASES) * len(modes) * frames
    if len(raw) != expected or len(parity) != expected:
        raise ValueError(f'{folder}: expected {expected} rows, got {len(raw)} timings, {len(parity)} hashes')
    groups = defaultdict(list)
    authority = {}
    keys = itertools.product(CASES, modes, range(frames))
    for i, (case, mode, frame) in enumerate(keys):
        where = f'{folder} {case}/{mode} frame {frame}'
        key = [size, mode, case]
        p, r = parity[i], raw[i]
        if (len(p) != len(PARITY) or p[:4] != key + [str(frame)]
                or not p[4].isdigit() or not all(re.fullmatch('[0-9a-f]{16}', x) for x in p[5:])):
            raise ValueError(f'{where}: invalid parity row {p}')
        if reference is not None and p != reference[i]:
            raise ValueError(f'{where}: parity mismatch: {reference[i]} vs {p}')
        if frame and int(p[4]) != int(parity[i - 1][4]) + 1:
            raise ValueError(f'{where}: nonconsecutive ticks')
        if authority.setdefault((case, frame), p[4:6]) != p[4:6]:
            raise ValueError(f'{where}: authority differs between modes')
        if (len(r) != len(FRAMES) or r[:6] != key + ['0', *p[3:5]]
                or not all(x.isdigit() for x in r[6:])):
            raise ValueError(f'{where}: invalid timing row {r}')
        sim, paint, backend, total = map(int, r[6:])
        if not total or sim + paint + backend != total:
            raise ValueError(f'{where}: inconsistent total {r}')
        phase = 'warm' if frame else 'cold'
        for scope in [(mode, case), (mode, 'ALL'), ('ALL', 'ALL')]:
            groups[(*scope, phase)].append(total)
    return parity, groups


def distribution(samples):
    ns = sorted(samples)
    n = len(ns)
    misses = sum(x * 30 > 1_000_000_000 for x in ns)
    stalls = sum(x > 100_000_000 for x in ns)
    return dict(n=n, mean_ns=statistics.fmean(ns),
                **{f'p{p}_ns': ns[(n * p - 1) // 100] for p in (50, 95, 99)},
                max_ns=ns[-1], miss30=misses, miss_pct=100 * misses / n,
                stalls100=stalls, stall_pct=100 * stalls / n)


def limits(values):
    # Choose the narrowest symmetric order statistics whose two binomial
    # tails together cover at most 5% under the population median.
    ordered = sorted(values)
    n = len(values)
    tail = 0
    for k in range(n // 2 + 1):
        tail += math.comb(n, k)
        if 40 * tail > 2 ** n:
            return (ordered[k - 1], ordered[-k]) if k else (None, None)


def compare(a, b):
    for metric in METRICS:
        ratios = [x[metric] / y[metric] for x, y in zip(a, b, strict=True)]
        speed = statistics.median(ratios)
        lo, hi = limits(ratios)
        yield dict(metric=metric, rounds=len(ratios), speedup=speed,
                   time_change_pct=100 * (1 / speed - 1),
                   min_speedup=min(ratios), max_speedup=max(ratios),
                   mad_speedup=statistics.median(abs(x - speed) for x in ratios),
                   lower95=lo, upper95=hi, regression=speed < 1,
                   upper95_below_one=hi < 1 if hi is not None else None)


def write_tsv(path, rows, fields=None):
    with path.open('w', newline='') as stream:
        writer = csv.DictWriter(stream, fieldnames=fields or rows[0], delimiter='\t', lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


def report(out, samples):
    stats, comparisons, variability = [], [], []
    for (mode, case, phase), runs in sorted(samples.items()):
        scope = dict(mode=mode, case=case, phase=phase)
        per_round, pooled = {}, {}
        for label in LABELS:
            rows = per_round[label] = [distribution(xs) for xs in runs[label]]
            aggregate = pooled[label] = distribution(itertools.chain.from_iterable(runs[label]))
            for i, row in enumerate(rows, 1):
                stats.append(dict(**scope, build=label, round=i, **row))
            stats.append(dict(**scope, build=label, round='pooled', **aggregate))
            for metric in METRICS:
                values = [r[metric] for r in rows]
                mid = statistics.median(values)
                variability.append(dict(**scope, build=label, metric=metric, rounds=len(rows),
                                        median=mid, minimum=min(values), maximum=max(values),
                                        mad=statistics.median(abs(v - mid) for v in values)))
        for base, candidate in itertools.combinations(LABELS, 2):
            a, b = pooled[base], pooled[candidate]
            for row in compare(per_round[base], per_round[candidate]):
                comparisons.append(dict(**scope, base=base, candidate=candidate, **row,
                                        pooled_speedup=a[row['metric']] / b[row['metric']],
                                        extra_misses=b['miss30'] - a['miss30'],
                                        extra_stalls=b['stalls100'] - a['stalls100']))
                if mode == case == 'ALL' and phase == 'warm':
                    ci = ('insufficient rounds' if row['lower95'] is None else
                          f"[{row['lower95']:.3f}, {row['upper95']:.3f}]")
                    print(f"{candidate} vs {base} {row['metric']}: {row['speedup']:.3f}x 95% CI: {ci}")
    write_tsv(out / 'distributions.tsv', stats)
    write_tsv(out / 'variability.tsv', variability)
    write_tsv(out / 'comparisons.tsv', comparisons)
    regressions = [r for r in comparisons if r['case'] != 'ALL' and
                   (r['regression'] or r['extra_misses'] > 0 or r['extra_stalls'] > 0)]
    print(f'{len(regressions)} case/metric rows with slower paired time or more misses/stalls')
    write_tsv(out / 'regressions.tsv', regressions, comparisons[0].keys())


def launch(binary, digest, folder, settings, timeout):
    def check_binary():
        if sha(binary) != digest:
            raise RuntimeError(f'{binary} changed during benchmark')

    check_binary()
    folder.mkdir()
    with tempfile.TemporaryDirectory(prefix='gtt-tour-') as home, (folder / 'test.log').open('wb') as log:
        env = dict(settings, HOME=home, TMPDIR=home, GTT_TOUR_OUT=str(folder))
        subprocess.run([binary, *COMMAND], cwd=home, env=env, stdin=subprocess.DEVNULL,
                       stdout=log, stderr=subprocess.STDOUT, timeout=timeout, check=True)
    check_binary()
    # libtest can exit successfully with zero matching tests.
    if b'test result: ok. 1 passed; 0 failed;' not in (folder / 'test.log').read_bytes():
        raise RuntimeError(f'{folder}: expected exactly one passing tour')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for label in LABELS:
        parser.add_argument(label, type=Path)
    parser.add_argument('--out', required=True, type=Path, help='new directory')
    parser.add_argument('--rounds', type=int, default=8)
    parser.add_argument('--frames', type=int, default=40)
    parser.add_argument('--mode', choices=['both', 'solid', 'glyph'], default='both')
    parser.add_argument('--size', default='120x40')
    parser.add_argument('--timeout', type=int, default=900, help='seconds per process')
    args = parser.parse_args()
    if args.rounds < 1 or args.frames < 2 or args.timeout < 1:
        parser.error('need positive rounds and timeout and at least two frames')
    match = re.fullmatch(r'([1-9][0-9]{0,4})x([1-9][0-9]{0,4})', args.size)
    if not match or not (48 <= int(match[1]) <= 65535 and 8 <= int(match[2]) <= 65535):
        parser.error('expected WIDTHxHEIGHT, minimum 48x8, maximum 65535x65535')
    modes = ['solid', 'glyph'] if args.mode == 'both' else [args.mode]
    builds = {label: getattr(args, label).resolve(strict=True) for label in LABELS}
    hashes = {label: sha(path) for label, path in builds.items()}
    settings = dict(GTT_TOUR_REPS='1', GTT_TOUR_FRAMES=str(args.frames),
                    GTT_TOUR_MODE=args.mode, GTT_TOUR_SIZE=args.size)
    orders = [ORDERS[i % 4] for i in range(args.rounds)]
    out = args.out.resolve()
    out.mkdir(parents=True)
    manifest = dict(settings=settings, binaries=builds, sha256=hashes, orders=orders,
                    command=COMMAND, timeout=args.timeout, platform=platform.platform(),
                    python=sys.version, script_sha256=sha(Path(__file__)), started=time.time())
    (out / 'manifest.json').write_text(json.dumps(manifest, default=str, indent=2) + '\n')
    samples = defaultdict(lambda: defaultdict(list))
    reference = None
    for i, order in enumerate(orders, 1):
        for label in order:
            folder = out / f'{i:03d}-{label}'
            print(folder, flush=True)
            launch(builds[label], hashes[label], folder, settings, args.timeout)
            parity, groups = read_tour(folder, args.size, modes, args.frames, reference)
            if reference is None:
                reference = parity
                parity_hash = sha(folder / 'parity.tsv')
            elif sha(folder / 'parity.tsv') != parity_hash:
                raise ValueError(f'{folder}: parity.tsv differs byte-for-byte from first tour')
            for key, values in groups.items():
                samples[key][label].append(values)
    report(out, samples)


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, RuntimeError, csv.Error, subprocess.SubprocessError) as exc:
        sys.exit(f'comparison failed: {exc}')
