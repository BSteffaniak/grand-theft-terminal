"""Run release-built GTT tests. Without a mode, run the quick smoke checks."""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor, as_completed
import fcntl
import json
import os
from pathlib import Path
import subprocess
import sys
import time

from evidence import changed, checksum, digest, inputs, reservation, save
from libtest import FEATURES, STATE, build, inventory, run_batch
from policy import MODES, SUBSYSTEMS, batches, plan

LATEST = STATE / 'latest.json'
COSTS = STATE / 'costs.json'


def arguments(argv):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False,
        epilog='Visual and endurance include ignored checks. Release always runs the full '
               'three-feature matrix fresh. Reports: target/verify/latest.json and runs/*/.')
    parser.add_argument('mode', nargs='?', default='quick', choices=(*MODES, 'status', 'explain', 'subsystem'))
    parser.add_argument('scope', nargs='?', choices=MODES, help='mode for explain or subsystem')
    parser.add_argument('--feature', choices=FEATURES, help='default, headless or native')
    parser.add_argument('--base', help='Git comparison revision for changed (default HEAD)')
    parser.add_argument('--list', '--explain', dest='preview', action='store_true',
                        help='build and print the complete inventory and selection; do not run')
    parser.add_argument('--resume', action='store_true', help='reuse only matching ordinary successes')
    parser.add_argument('--jobs', '-j', type=int, choices=range(1, 9), default=min(4, os.cpu_count() or 1))
    parser.add_argument('--exact', action='append', help='narrow to a selected full test name; repeatable')
    ignored = parser.add_mutually_exclusive_group()
    ignored.add_argument('--ignored', action='store_true', help='only ignored tests within scope')
    ignored.add_argument('--include-ignored', action='store_true')
    args = parser.parse_args(argv)
    if args.mode == 'explain':
        args.mode, args.preview = args.scope or 'changed', True
    elif args.mode == 'subsystem' and args.scope in SUBSYSTEMS:
        args.mode = args.scope
    elif args.scope or args.mode == 'subsystem':
        parser.error('use subsystem driving|architecture|transit|network, or explain MODE')
    if args.base and args.mode != 'changed':
        parser.error('--base requires changed')
    if args.mode == 'release' and (args.feature or args.ignored or args.exact or args.resume):
        parser.error('release cannot be narrowed or resumed')
    if args.mode == 'status' and (args.feature or args.ignored or args.exact or args.resume or args.preview):
        parser.error('status reads the latest report without running')
    return args


def discover(args, paths):
    matrix = {}
    for feature in FEATURES if args.mode == 'release' else [args.feature or 'default']:
        start = time.monotonic()
        binary = build(feature, args.jobs)
        built = time.monotonic()
        names = inventory(binary)
        rows, reasons = plan(args, names, paths)
        matrix[feature] = dict(binary=str(binary), sha256=checksum(binary), tests=rows,
                               reasons=reasons, build_seconds=built - start,
                               discovery_seconds=time.monotonic() - built)
        print(f'{feature}: {sum(r["status"] == "pending" for r in rows.values())}/{len(rows)} selected; '
              f'{sum(names.values())} ignored in binary; build {built-start:.2f}s')
        print(*reasons, sep='\n')
        if args.preview:
            for name, row in rows.items():
                print(feature, name, 'ignored' if row['ignored'] else 'regular',
                      'exclusive' if row['exclusive'] else 'parallel', row['reason'])
    return matrix


def reuse(tests, previous, fingerprint):
    if not previous or previous.get('fingerprint') != fingerprint:
        return
    for name, row in tests.items():
        old = previous['tests'].get(name, {})
        if (row['status'] == 'pending' and not row['exclusive']
                and old.get('status') in ('passed', 'reused') and Path(old['log']).is_file()
                and checksum(Path(old['log'])) == old.get('log_sha256')):
            row.update(status='reused', log=old['log'], seconds=old['seconds'], log_sha256=old['log_sha256'])


def record(rows, batch):
    # Even an apparent success is untrusted if the process crashed, reported
    # fewer cases, or failed another assertion. Re-run the entire batch then.
    log_digest = checksum(Path(batch['log']))
    for name in batch['names']:
        verdict, seconds = batch['results'].get(name, ('missing', None))
        rows[name].update(status='passed' if batch['passed'] else 'failed',
                          verdict=verdict, seconds=seconds, log=batch['log'], log_sha256=log_digest)
    if not batch['passed']:
        print(f'FAILED (exit {batch["exit"]}): {batch["log"]}', file=sys.stderr)
        print(Path(batch['log']).read_text()[-2000:], file=sys.stderr)


def execute(feature, suite, jobs, directory, locks, checkpoint):
    _, lock = locks
    rows = suite['tests']
    routine, exclusive = batches(rows, jobs)
    suite['batches'] = []

    def run(i, names):
        return run_batch(suite['binary'], names, rows[names[0]]['ignored'],
                         directory / f'{feature}-{i:04}.log', locks)

    def complete(batch):
        record(rows, batch)
        suite['batches'].append({k: v for k, v in batch.items() if k != 'results'})
        checkpoint()

    with ThreadPoolExecutor(max_workers=jobs) as pool:
        work = [pool.submit(run, i, group) for i, group in enumerate(routine)]
        try:
            for future in as_completed(work):
                complete(future.result())
        finally:
            for future in work:
                future.cancel()
    if exclusive:
        fcntl.flock(lock, fcntl.LOCK_EX)
        for i, group in enumerate(exclusive, len(routine)):
            print(f'{feature}: exclusive {group[0]}', flush=True)
            complete(run(i, group))
        fcntl.flock(lock, fcntl.LOCK_SH)


def summary(report):
    print(f'{report["mode"]}: {report["status"]} ({report["seconds"]:.2f}s) {report["directory"]}')
    for feature, suite in report['matrix'].items():
        rows = suite['tests']
        print(feature, dict(Counter(row['status'] for row in rows.values())))
        measured = sorted(((row['seconds'], n) for n, row in rows.items()
                           if row.get('seconds') is not None), reverse=True)
        for seconds, name in measured[:10]:
            print(f'  {seconds:8.3f}s  {name}')


def verify(args, lock):
    start = time.monotonic()
    stamp = inputs()
    paths = changed(args.base or 'HEAD') if args.mode == 'changed' else []
    matrix = discover(args, paths)
    if args.preview:
        return 0
    if inputs() != stamp:
        raise RuntimeError('verification inputs changed during build; retry')
    directory = STATE / 'runs' / str(time.time_ns())
    directory.mkdir(parents=True)
    report = dict(mode=args.mode, jobs=args.jobs, inputs=stamp, paths=paths, base=args.base,
                  matrix=matrix, directory=str(directory), status='running')
    previous = json.loads(LATEST.read_text()) if args.resume and LATEST.exists() else {}
    costs = json.loads(COSTS.read_text()) if COSTS.exists() else {}
    for feature, suite in matrix.items():
        key = digest([stamp, args.mode, args.base, paths, args.jobs, feature, suite['sha256'], suite['tests']])
        suite['fingerprint'] = key
        reuse(suite['tests'], previous.get('matrix', {}).get(feature), key)
        observations = costs.setdefault(feature, {})
        for name, row in suite['tests'].items():
            if name in observations:
                row['estimate_seconds'] = observations[name]

    def checkpoint():
        report['seconds'] = time.monotonic() - start
        save(LATEST, report)

    checkpoint()
    try:
        for feature, suite in matrix.items():
            execute(feature, suite, args.jobs, directory, lock, checkpoint)
        if inputs() != stamp or any(checksum(Path(s['binary'])) != s['sha256'] for s in matrix.values()):
            raise RuntimeError('inputs or binary changed during verification')
        valid = {'passed'} if args.mode == 'release' else {'passed', 'reused', 'excluded'}
        ok = all(row['status'] in valid for s in matrix.values() for row in s['tests'].values())
        for feature, suite in matrix.items():
            costs[feature].update({name: row['seconds'] for name, row in suite['tests'].items()
                                   if row['status'] == 'passed'})
        save(COSTS, costs)
        report['status'] = 'passed' if ok else 'failed'
    except BaseException as error:
        report['status'] = 'interrupted' if isinstance(error, KeyboardInterrupt) else 'error'
        if not isinstance(error, KeyboardInterrupt):
            for s in matrix.values():
                s.pop('fingerprint', None)
        raise
    finally:
        checkpoint()
        save(directory / 'report.json', report)
        summary(report)
    return int(not ok)


def main(argv=None):
    # Remove shell bookkeeping from both child environments and fingerprints.
    for key in ('_', 'SHLVL', 'RUST_TEST_NOCAPTURE', 'GTT_STORE_TEST_CHILD_DIR'):
        os.environ.pop(key, None)
    args = arguments(argv)
    try:
        if args.mode == 'status':
            if not LATEST.exists():
                print('No verification report yet.')
                return 1
            report = json.loads(LATEST.read_text())
            if 'message' in report:
                print(report['mode'], report['status'], report['message'])
                return 2
            summary(report)
            if inputs() != report['inputs'] or any(
                    checksum(Path(s['binary'])) != s['sha256'] for s in report['matrix'].values()):
                print('Stale inputs: run verification again.')
                return 1
            return int(report['status'] != 'passed')
        with reservation() as locks:
            try:
                return verify(args, locks)
            except Exception as error:
                # A failed build/discovery must not leave an old green status.
                if not args.preview:
                    save(LATEST, dict(mode=args.mode, status='error', message=str(error)))
                raise
    except KeyboardInterrupt:
        return 130
    except (ValueError, OSError, RuntimeError, subprocess.CalledProcessError) as error:
        print(f'verify: {error}', file=sys.stderr)
        return 2
