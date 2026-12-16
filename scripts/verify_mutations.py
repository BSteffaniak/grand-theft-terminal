"""Opt-in paired fault probes on private clones of committed GTT and bmux HEADs.

Run `python3 scripts/verify_mutations.py --run [CASE ...]` after committing the
runner. Only the two named tests per case are compared (not suite equivalence).
--exact narrows changed *after* impact selection. A harmless same-path edit must
pass both tests first; then only the witness should fail. Output is JSONL.
Requires trusted repositories/toolchain and an already populated Cargo cache.
"""

import argparse
from contextlib import contextmanager
from dataclasses import dataclass
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
LATEST = Path('target/verify/latest.json')


@dataclass(frozen=True)
class Fault:
    path: str
    before: str
    after: str
    witness: str
    negative: str


CASES = {
    'crew': Fault('src/jobs.rs', 'let cut = base / 2;', 'let cut = base / 3;',
                  'jobs::tests::delivery_can_change_modes_and_pays_once',
                  'jobs::tests::pickup_expires_even_on_idle_tick'),
    'ferry': Fault('src/ferry.rs', 'deck(t + LEG) - h > 0.001', 'deck(t + LEG) - h > 0.01',
                   'ferry::tests::rising_tide_diverts_then_slack_reopens_steps',
                   'ferry::tests::full_launch_reload_and_maintenance'),
    'save': Fault('src/store.rs', '            || !p.jump_floor.is_none_or(f32::is_finite)\n', '',
                  'store::tests::rejected_replacements_keep_last_commit',
                  'store::tests::restore_preserves_other_tables'),
    'yaw': Fault('src/net/interpolate.rs', 'p.yaw = angle(old.yaw, p.yaw);',
                 'p.yaw = lerp(old.yaw, p.yaw);',
                 'net::interpolate::tests::split_seats_stay_live_while_remote_pose_wraps',
                 'net::delta::tests::lost_update_requires_full_before_deltas_resume'),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def environment(scratch):
    # Do not inherit Git redirects, world paths, compiler wrappers or target overrides.
    env = {k: os.environ[k] for k in ('PATH', 'HOME', 'CARGO_HOME', 'RUSTUP_HOME',
                                     'RUSTUP_TOOLCHAIN', 'SDKROOT', 'DEVELOPER_DIR', 'LANG')
           if k in os.environ}
    env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM='1',
               GIT_OPTIONAL_LOCKS='0', TMPDIR=str(scratch), PYTHONDONTWRITEBYTECODE='1',
               CARGO_TARGET_DIR=str(scratch / 'gtt/target/verify/cargo'), CARGO_NET_OFFLINE='true')
    return env


@contextmanager
def copies(root):
    sibling = (root.parent / 'bmux').resolve(strict=True)
    base = Path('/tmp').resolve(strict=True)
    for source in (root, sibling):
        require((source / '.git').exists() and not base.is_relative_to(source),
                f'unsafe source or temporary directory: {source}')
    with tempfile.TemporaryDirectory(dir=base, prefix='gtt-fault-') as temp:
        scratch = Path(temp)
        env = environment(scratch)
        revisions = {}
        for name, source in [('bmux', sibling), ('gtt', root)]:
            dest = scratch / name
            # No shared objects, worktree registrations, hooks, or live symlinks
            # (bmux tracks a documentation link outside the Cargo packages).
            subprocess.run(['git', 'clone', '-q', '--no-local', '--depth=1', '--no-tags',
                            '-c', 'core.symlinks=false', str(source), str(dest)],
                           cwd=scratch, env=env, check=True)
            revisions[name] = subprocess.check_output(['git', 'rev-parse', 'HEAD'],
                                                      cwd=dest, env=env, text=True).strip()
        require((dest / 'verify').is_file() and (scratch / 'bmux/packages/tui/Cargo.toml').is_file(),
                'need committed ./verify and sibling bmux workspace')
        yield dest, env, revisions


def mutation(text, case):
    require(text.count(case.before) == 1 and case.before != case.after,
            f'fault anchor missing or ambiguous: {case.path}')
    return text.replace(case.before, case.after)


def cargo_results(code, output, names):
    rows = re.findall(r'^test (\S+) \.\.\. (ok|FAILED)$', output, re.M)
    results = dict(rows)
    require(len(rows) == len(names) and set(results) == set(names), 'missing/duplicate cargo results')
    failures = sum(v == 'FAILED' for v in results.values())
    status = 'FAILED' if failures else 'ok'
    summary = f'test result: {status}. {len(names)-failures} passed; {failures} failed; 0 ignored;'
    require(code == (101 if failures else 0) and output.count('test result: ') == 1
            and any(line.startswith(summary) for line in output.splitlines()),
            'invalid cargo exit or libtest summary')
    return results


def changed_results(code, report, path, names):
    require(report.get('validated') is True and report['mode'] == 'changed'
            and report['paths'] == [path] and set(report['matrix']) == {'default'},
            'invalid changed evidence or wrong impact path')
    rows = report['matrix']['default']['tests']
    # A failed batch also marks its passing neighbours failed. Only the actual
    # libtest verdict identifies which test caught a fault.
    results = {n: row['verdict'] for n, row in rows.items() if row['status'] != 'excluded'}
    require(set(results) == set(names) and set(results.values()) <= {'ok', 'FAILED'},
            'missing/unexpected changed verdicts')
    failed = 'FAILED' in results.values()
    require(code == int(failed) and report['status'] == ('failed' if failed else 'passed'),
            'inconsistent changed exit or report')
    return results


def compare(repo, env, case, fault):
    names = [case.witness, case.negative]
    expected = dict(zip(names, ['FAILED' if fault else 'ok', 'ok']))
    cargo = ['cargo', 'test', '--locked', '--release', '--', '--exact', '--color=never', *names]
    changed = ['./verify', 'changed', '--exact', names[0], '--exact', names[1]]
    latest = repo / LATEST
    latest.unlink(missing_ok=True)
    runs = [subprocess.run(cmd, cwd=repo, env=env, text=True, stdout=subprocess.PIPE,
                           stderr=subprocess.STDOUT) for cmd in (cargo, changed)]
    try:
        original = cargo_results(runs[0].returncode, runs[0].stdout, names)
        selected = changed_results(runs[1].returncode, json.loads(latest.read_text()), case.path, names)
    except (ValueError, KeyError, OSError, TypeError):
        for run in runs:
            print(run.args, run.returncode, run.stdout[-1800:], file=sys.stderr)
        raise
    print(json.dumps(dict(path=case.path, fault=fault, cargo=original, changed=selected,
                          expected=expected)), flush=True)
    require(original == selected == expected, 'unexpected detection or negative control failure')


def experiment(cases):
    with copies(ROOT) as (repo, env, revisions):
        print(json.dumps(revisions), flush=True)
        for key in cases:
            case = CASES[key]
            path = repo / case.path
            require(path.resolve() == path and path.is_relative_to(repo) and path.stat().st_nlink == 1,
                    f'unsafe mutation path: {path}')
            clean = path.read_text()
            broken = mutation(clean, case)
            path.write_text(clean + '\n// Impact-selection control.\n')
            compare(repo, env, case, False)
            path.write_text(broken)
            compare(repo, env, case, True)
            path.write_text(clean)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--run', action='store_true', help='execute in disposable clones')
    parser.add_argument('cases', nargs='*', help='default: ' + ' '.join(CASES))
    args = parser.parse_args(argv)
    if set(args.cases) - CASES.keys():
        parser.error('unknown case')
    if not args.run:
        parser.print_help()
        return 0
    try:
        experiment(args.cases or CASES)
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError) as error:
        print(f'fault experiment failed: {error}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
