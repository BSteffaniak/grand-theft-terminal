"""python3 -B -m unittest discover -s scripts/verification"""
from contextlib import chdir, redirect_stderr, redirect_stdout
from io import StringIO
import json
import os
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

    def test_changed_native_and_explicit_override(self):
        binary = Path('fake')
        binary.touch()
        names = {'native::keys::layout': False, 'client::native_ui::tests::focus': False}
        with patch.object(runner, 'build', return_value=binary), \
             patch.object(runner, 'inventory', return_value=names), redirect_stdout(StringIO()):
            for path in ('src/native.rs', 'src/native_ui.rs', 'src/native_keys.rs', 'src/client/mouse.rs',
                         'src/main.rs', 'Cargo.toml', 'src/render.rs'):
                matrix = runner.discover(runner.arguments(['changed']), [path])
                self.assertEqual(list(matrix), ['native'])
                self.assertTrue(all(r['status'] == 'pending' for r in matrix['native']['tests'].values()))
            args = runner.arguments(['changed', '--feature', 'default'])
            self.assertEqual(list(runner.discover(args, ['src/native.rs'])), ['default'])
        self.assertEqual(policy.changed_feature(['src/jobs.rs']), 'default')

    def test_reservations_reach_cargo_and_inventory(self):
        artifact = dict(reason='compiler-artifact', profile=dict(test=True, debug_assertions=False),
                        executable=str(libtest.STATE / 'cargo/gtt'), target=dict(name='gtt'),
                        features=['client', 'native', 'default'])
        outputs = [json.dumps(artifact), 'a: test\n1 test, 0 benchmarks', '0 tests, 0 benchmarks']
        with open('local', 'w') as local, open('shared', 'w') as shared, \
             patch('subprocess.check_output', side_effect=outputs) as call:
            locks = (local, shared)
            binary = libtest.build('native', 2, locks)
            self.assertEqual(libtest.inventory(binary, locks), {'a': False})
            self.assertIn('--all-features', call.call_args_list[0].args[0])
            for invocation in call.call_args_list:
                self.assertEqual(invocation.kwargs['pass_fds'], (local.fileno(), shared.fileno()))

    def test_release_exclusive_and_complete(self):
        isolated = ['store::save', 'net::load', 'journey::day', 'postcards::sheet',
                    'render::tests::frame_cost', 'client::atlas::tests::capture_survey', 'ignored']
        names = {n: n == 'ignored' for n in isolated + ['ordinary']}
        args = runner.arguments(['release'])
        rows, _ = policy.plan(args, names, [])
        self.assertEqual(policy.batches(rows, 4), ([['ordinary']], [[n] for n in isolated]))
        for schedule in [([['ordinary']], []), ([isolated + ['ordinary']], []),
                         ([['ordinary', 'ordinary']], [[n] for n in isolated])]:
            with patch.object(runner, 'batches', return_value=schedule), self.assertRaises(RuntimeError):
                runner.execute('default', {'tests': rows}, 2, Path('.'), (None, None), None)
        with patch.object(policy, 'candidates', return_value=(isolated, [])), self.assertRaises(ValueError):
            policy.plan(args, names, [])

    def test_external_evidence_is_not_human_acceptance(self):
        names = ['journey::release::release_review', 'postcards::replay_sites',
                 'postcards::citylife::costs::crossing_cost', 'postcards::citylife::reference_sheets',
                 'postcards::citylife::comparison::comparison_sheets']
        rows = {n: {'status': 'pending'} for n in names}
        matrix = {'native': {'tests': rows}}
        with patch.dict(os.environ, {}, clear=True), redirect_stdout(StringIO()) as output:
            missing = evidence.external_evidence(matrix)
            runner.evidence_summary(dict(mode='release', external_evidence_missing=missing))
            self.assertEqual(set(missing), set(names))
            self.assertIn('GTT_CITYLIFE_REVIEW', missing[names[0]])
            self.assertIn('GTT_REPLAY_SITES', missing[names[1]])
            self.assertIn('GTT_CITYLIFE_BASELINES', missing[names[2]])
            self.assertIn('GTT_CITYLIFE_HOST', missing[names[4]])
            self.assertIn('human release acceptance remains unverified', output.getvalue())
            os.environ['GTT_REPLAY_SITES'] = '/private/input'
            self.assertEqual(evidence.external_evidence(matrix)[names[1]], [])
        Path('log').write_text('path: incomplete baseline, unverified')
        runner.record(rows, dict(log='log', names=[names[2]], passed=True, results={names[2]: ('ok', 1)}))
        self.assertIn('incomplete baseline', rows[names[2]]['evidence_warning'])

    def test_resume_only_after_final_validation(self):
        runner.STATE.mkdir(parents=True)
        binary = Path('fake')
        binary.touch()
        args = runner.arguments(['integration', '--resume'])

        def latest():
            return json.loads(runner.LATEST.read_text())

        def run(binary, names, ignored, log, locks):
            log.write_text('test tests::a ... ok')
            return dict(log=str(log), names=names, results={'tests::a': ('ok', 1)}, passed=True, exit=0)

        with patch.object(runner, 'inputs', return_value={'stamp': 1}) as inputs, \
             patch.object(runner, 'build', return_value=binary), \
             patch.object(runner, 'inventory', return_value={'tests::a': False}), \
             patch.object(runner, 'run_batch', side_effect=run) as batch, redirect_stdout(StringIO()):
            locks = (None, None)
            self.assertEqual(runner.verify(args, locks), 0)
            good = latest()
            self.assertTrue(good['validated'])
            self.assertEqual(runner.verify(args, locks), 0)
            self.assertEqual(batch.call_count, 1)
            for status, validated in [('running', True), ('interrupted', True), ('passed', False)]:
                evidence.save(runner.LATEST, dict(good, status=status, validated=validated))
                batch.reset_mock()
                self.assertEqual(runner.verify(args, locks), 0)
                batch.assert_called_once()
            args.resume = False

            def interrupt():
                checkpoint = latest()
                if 'matrix' not in checkpoint:
                    return {'stamp': 1}
                self.assertEqual(checkpoint['status'], 'running')
                self.assertFalse(checkpoint['validated'])
                self.assertNotIn('fingerprint', checkpoint['matrix']['default'])
                self.assertEqual(checkpoint['matrix']['default']['tests']['tests::a']['status'], 'passed')
                raise KeyboardInterrupt

            inputs.side_effect = interrupt
            with self.assertRaises(KeyboardInterrupt):
                runner.verify(args, locks)
            self.assertEqual(latest()['status'], 'interrupted')
            self.assertFalse(latest()['validated'])
            self.assertNotIn('fingerprint', latest()['matrix']['default'])
