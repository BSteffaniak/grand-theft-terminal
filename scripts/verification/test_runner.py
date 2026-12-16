"""python3 -B -m unittest discover -s scripts/verification"""
from contextlib import chdir, redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import evidence
import libtest
import policy
import runner


class RunnerTests(unittest.TestCase):
    def setUp(self):
        self.directory = self.enterContext(tempfile.TemporaryDirectory())
        self.enterContext(chdir(self.directory))

    def test_list_requires_exact_inventory(self):
        self.assertEqual(libtest.parse_list('a: test\n\n1 test, 0 benchmarks\n'), {'a'})
        for text in ('', 'a: test\n', 'a: test\n2 tests, 0 benchmarks',
                     'a: test\na: test\n2 tests, 0 benchmarks', 'a: bench\n0 tests, 1 benchmark'):
            with self.assertRaises(RuntimeError):
                libtest.parse_list(text)
        with patch('subprocess.check_output', side_effect=['a: test\n1 test, 0 benchmarks',
                                                           'b: test\n1 test, 0 benchmarks']):
            with self.assertRaises(RuntimeError):
                libtest.inventory('bin')

    def test_git_index_untracked_deletions_and_rename(self):
        git = evidence.git
        git('init', '-q')
        for name in ('deleted', 'changed', 'moved'):
            Path(name).write_text(name)
        git('add', '.')
        git('-c', 'user.name=verify', '-c', 'user.email=test@example.org',
            '-c', 'core.hooksPath=/dev/null', 'commit', '-qm', 'base')
        git('mv', 'moved', 'new name')
        Path('untracked\nfile').touch()
        Path('deleted').unlink()
        Path('changed').write_text('different')
        self.assertEqual(evidence.changed('HEAD'), ['changed', 'deleted', 'moved', 'new name', 'untracked\nfile'])
        before = evidence.tree(Path('.'))
        Path('changed').write_text('another version')
        self.assertNotEqual(before, evidence.tree(Path('.')))
        with self.assertRaises(subprocess.CalledProcessError):
            evidence.changed('invalid-base')

    def test_release_rejects_shortcuts(self):
        for flags in (['--resume'], ['--feature', 'native'], ['--ignored'], ['--exact', 'a'], ['-j', '0']):
            with redirect_stderr(StringIO()), self.assertRaises(SystemExit):
                runner.arguments(['release', *flags])

    def test_release_includes_every_feature_and_ignored(self):
        binary = Path('fake')
        binary.touch()
        with patch.object(runner, 'build', return_value=binary) as build, \
             patch.object(runner, 'inventory', return_value={'a': False, 'b': True}), redirect_stdout(StringIO()):
            matrix = runner.discover(runner.arguments(['release']), [])
        self.assertEqual({c.args[0] for c in build.call_args_list}, {'default', 'native', 'headless'})
        for suite in matrix.values():
            self.assertEqual(policy.batches(suite['tests'], 2), ([['a']], [['b']]))

    def test_partition_has_no_gaps_or_overlaps(self):
        names = {f'tests::case{i}': False for i in range(100)}
        names.update({'net::loopback': False, 'journey::day': True})
        args = runner.arguments(['integration'])
        rows, _ = policy.plan(args, names, [])
        rows['tests::case99']['estimate_seconds'] = 20
        ordinary, exclusive = policy.batches(rows, 4)
        self.assertEqual(ordinary[0], ['tests::case99'])
        self.assertEqual(exclusive, [['net::loopback']])
        self.assertEqual(rows['journey::day']['status'], 'excluded')
        self.assertLess(len(ordinary), 100)
        self.assertCountEqual(sum(ordinary + exclusive, []), names.keys() - {'journey::day'})
        args.ignored = True
        rows, _ = policy.plan(args, names, [])
        self.assertEqual(policy.batches(rows, 4), ([], [['journey::day']]))
        args.exact = ['tests::case0']
        with self.assertRaises(ValueError):
            policy.plan(args, names, [])

    def test_smoke_cannot_shrink(self):
        args = runner.arguments(['quick'])
        with self.assertRaises(ValueError):
            policy.plan(args, {policy.SMOKE[0]: False}, [])

    def test_child_exit_counts_identity_and_timing(self):
        summary = 'test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s'
        good = 'running 2 tests\ntest a ... ok\ntest b ... ok\n' + summary
        for output, code, expected in [(good, 0, True), (good, 1, False),
                                       (good.replace('b ...', 'a ...'), 0, False),
                                       (good.replace('b ...', 'c ...'), 0, False),
                                       (good.replace('test b ... ok', ''), 0, False),
                                       (good.replace('2 passed', '0 passed'), 0, False)]:
            child = Path('fake').resolve()
            child.write_text(f'#!{sys.executable}\nprint({output!r})\nraise SystemExit({code})\n')
            child.chmod(0o700)
            result = libtest.run_batch(child, ['a', 'b'], False, Path('log'))
            self.assertEqual(result['passed'], expected)
            if expected:
                self.assertTrue(all(result['results'][n][1] >= 0 for n in ('a', 'b')))

    def test_resume_requires_exact_key_log_and_pass(self):
        log = Path('log')
        log.write_text('ok')
        old = dict(status='passed', seconds=0.2, log=str(log), log_sha256=evidence.checksum(log))
        previous = dict(fingerprint='same', tests={'name': old})

        def resume(key='same', exclusive=False):
            rows = {'name': dict(status='pending', exclusive=exclusive)}
            runner.reuse(rows, previous, key)
            return rows['name']['status']

        self.assertEqual(resume(), 'reused')
        self.assertEqual(resume('different'), 'pending')
        self.assertEqual(resume(exclusive=True), 'pending')
        old['status'] = 'failed'
        self.assertEqual(resume(), 'pending')
        old['status'] = 'passed'
        log.write_text('truncated')
        self.assertEqual(resume(), 'pending')
        log.unlink()
        self.assertEqual(resume(), 'pending')
