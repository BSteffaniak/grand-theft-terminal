"""No Rust builds, real clones or game writes in this suite."""

from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

if __package__:
    from . import verify_mutations as probes
else:
    import verify_mutations as probes


CASE = probes.CASES['crew']
NAMES = [CASE.witness, CASE.negative]


def cargo(failed):
    result = 'FAILED' if failed else 'ok'
    return (f'running 2 tests\ntest {NAMES[0]} ... {result}\ntest {NAMES[1]} ... ok\n'
            f'test result: {result}. {2-int(failed)} passed; {int(failed)} failed; 0 ignored;\n')


def report(failed):
    status = 'failed' if failed else 'passed'
    rows = {name: dict(status=status, verdict='ok') for name in NAMES}
    if failed:
        rows[NAMES[0]]['verdict'] = 'FAILED'
    rows['unrelated'] = dict(status='excluded')
    return dict(validated=True, mode='changed', paths=[CASE.path], status=status,
                matrix={'default': dict(tests=rows)})


class Controls(unittest.TestCase):
    def test_disabled_without_run(self):
        with patch.object(probes, 'experiment') as run, redirect_stdout(io.StringIO()):
            self.assertEqual(probes.main([]), 0)
            run.assert_not_called()
            self.assertEqual(probes.main(['--run', 'crew']), 0)
            run.assert_called_once_with(['crew'])

    def test_unique_real_game_anchors(self):
        for case in probes.CASES.values():
            source = (probes.ROOT / case.path).read_text()
            self.assertNotEqual(probes.mutation(source, case), source)
            self.assertNotEqual(case.witness, case.negative)
            for stale in ('', source * 2):
                with self.assertRaises(ValueError):
                    probes.mutation(stale, case)

    def test_build_error_empty_wrong_duplicate_and_partial_are_not_detection(self):
        good = cargo(True)
        for code, text in [(101, 'error: could not compile'), (0, 'running 0 tests'),
                           (101, good.replace(NAMES[0], 'other')), (101, good + good),
                           (101, good.split('test result:')[0]), (0, good), (-9, good)]:
            with self.assertRaises(ValueError):
                probes.cargo_results(code, text, NAMES)

    def test_failed_batch_requires_individual_results(self):
        for failed in (False, True):
            expected = {NAMES[0]: 'FAILED' if failed else 'ok', NAMES[1]: 'ok'}
            self.assertEqual(probes.cargo_results(101 if failed else 0, cargo(failed), NAMES), expected)
            self.assertEqual(probes.changed_results(int(failed), report(failed), CASE.path, NAMES), expected)
        missing = report(True)
        missing['matrix']['default']['tests'][NAMES[0]]['verdict'] = 'missing'
        for bad in [missing, dict(report(True), paths=[]), dict(report(True), validated=False),
                    dict(report(True), matrix={'default': dict(tests={})}), report(False)]:
            with self.assertRaises(ValueError):
                probes.changed_results(1, bad, CASE.path, NAMES)

    def test_fault_survival_and_unrelated_failure_rejected(self):
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(io.StringIO()):
            repo = Path(tmp)
            (repo / probes.LATEST).parent.mkdir(parents=True)
            for failed in (False, True):
                def fake(cmd, **kwargs):
                    if cmd[0] == 'cargo':
                        return subprocess.CompletedProcess(cmd, 101 if failed else 0, cargo(failed))
                    self.assertEqual(cmd, ['./verify', 'changed', '--exact', NAMES[0], '--exact', NAMES[1]])
                    evidence = report(failed)
                    if failed:
                        evidence['matrix']['default']['tests'][NAMES[1]]['verdict'] = 'FAILED'
                    (repo / probes.LATEST).write_text(json.dumps(evidence))
                    return subprocess.CompletedProcess(cmd, int(failed), '')

                with patch.object(subprocess, 'run', fake), self.assertRaises(ValueError):
                    probes.compare(repo, {}, CASE, True)

    def test_private_siblings_and_cleanup_on_failure(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve() / 'source'
            sibling = root.parent / 'bmux'
            for source in (root, sibling):
                (source / '.git').mkdir(parents=True)
            source_file = root / CASE.path
            source_file.parent.mkdir()
            source_file.write_text(CASE.before)

            def clone(cmd, cwd, env, check):
                self.assertEqual(cmd[:2], ['git', 'clone'])
                self.assertIn('--no-local', cmd)
                self.assertIn('core.symlinks=false', cmd)
                self.assertNotIn('GIT_DIR', env)
                dest = Path(cmd[-1])
                self.assertEqual(dest.parent, cwd)
                self.assertFalse(dest.is_relative_to(root.parent))
                self.assertTrue(Path(env['CARGO_TARGET_DIR']).is_relative_to(cwd / 'gtt'))
                if dest.name == 'bmux':
                    manifest = dest / 'packages/tui/Cargo.toml'
                    manifest.parent.mkdir(parents=True)
                    manifest.touch()
                else:
                    (dest / 'src').mkdir(parents=True)
                    (dest / 'verify').touch()
                    (dest / CASE.path).write_text(CASE.before)

            seen = []

            def observe(repo, env, case, fault):
                seen.append(repo)
                self.assertTrue((repo / '../bmux/packages/tui/Cargo.toml').is_file())
                value = (repo / case.path).read_text()
                if fault:
                    self.assertEqual(value, case.after)
                    raise RuntimeError('simulated interruption')
                self.assertIn(case.before, value)
                self.assertNotEqual(value, case.before)

            with (patch.object(probes, 'ROOT', root), patch.dict(os.environ, GIT_DIR=str(root)),
                  patch.object(subprocess, 'run', clone), patch.object(subprocess, 'check_output', return_value='abc'),
                  patch.object(probes, 'compare', observe), redirect_stdout(io.StringIO()),
                  self.assertRaisesRegex(RuntimeError, 'interruption')):
                probes.experiment(['crew'])
            self.assertEqual(len(seen), 2)
            self.assertFalse(seen[0].parent.exists())
            self.assertEqual(source_file.read_text(), CASE.before)
            self.assertEqual(list(sibling.iterdir()), [sibling / '.git'])


if __name__ == '__main__':
    unittest.main()
