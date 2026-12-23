"""Offline scenario and legacy run.json fixtures. No game process."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

if __package__:
    from . import perf_pty as pty, perf_segments as segments, perf_trace
    from .test_perf_trace import frame
else:
    import perf_pty as pty, perf_segments as segments, perf_trace
    from test_perf_trace import frame


def legacy(stamps):
    origin = 500*pty.MS
    events = [dict(action=action, planned_ns=origin+ms*pty.MS, sent_ns=origin+(ms+10)*pty.MS)
              for ms, action in pty.trace(2)]
    times = [origin+t*pty.MS for t in [-10, *stamps, 2000]]
    return dict(origin_ns=origin, events=events, exit_code=0,
                frames=[[i*30, i*30+30, t] for i, t in enumerate(times)],
                reads=[[i*30+30, t] for i, t in enumerate(times)],
                metrics=dict(frames=len(stamps), frame_bytes=30*len(stamps)),
                gaps_ns=[(b-a)*pty.MS for a, b in zip(stamps, stamps[1:])])


class ScenarioTests(unittest.TestCase):
    def test_mixed_unchanged_and_continuous_live(self):
        for seconds in (2, 3, 8):
            old = list(pty.trace(seconds))
            live = list(pty.trace(seconds, live_drive=True))
            self.assertEqual([t for t, _ in old], [t for t, _ in live])
            self.assertEqual([k for _, k in old if 'v' in k], ['rv', 'rv'] if seconds % 2 == 0 else ['wdv', 'wdv'])
            self.assertEqual([e for e in live if e[1] in ('resize', '\x03')],
                             [(seconds*500, 'resize'), (seconds*1000, '\x03')])
            self.assertEqual({k for _, k in live}, {'w', 'ws', 'resize', '\x03'})
        self.assertEqual([k for _, k in pty.trace(2)][:10], 'w w w wd wd rv r r sa sa'.split())

    def test_legacy_measured_sends_and_matched_draws(self):
        run = legacy([0, 100, 505, 510, 510, 1000, 1010, 1500, 1510, 1543, 1577])
        run['gtt_trace'] = perf_trace.parse([frame(i, i*20000, i*20000+100+i)
                                            for i in range(len(run['frames']))])
        result = segments.analyze(run)
        parts = result['segments']
        self.assertEqual([s['after'] for s in parts], ['start', 'v1', 'resize', 'v2'])
        self.assertEqual([s['frames'] for s in parts], [3, 3, 2, 3])
        self.assertEqual(parts[0]['receipt']['over_100ms'], 1)
        self.assertEqual(parts[1]['receipt']['coalesced'], 1)
        self.assertEqual(parts[-1]['receipt']['over_30hz'], 1)
        self.assertEqual(parts[-1]['done']['over_30hz'], 0)
        self.assertEqual(parts[-1]['input_age_us']['p100'], 111)
        self.assertEqual([c['receipt_gap_ns'] for c in result['crossings']], [5000000, 10000000, 10000000])
        self.assertEqual(sum(s['receipt']['gaps'] for s in parts) + len(result['crossings']), len(run['gaps_ns']))
        run['gtt_trace'][0]['bytes'] += 1
        with self.assertRaises(ValueError):
            segments.analyze(run)

    def test_empty_segment_and_no_trace(self):
        report = segments.analyze(legacy([100, 200, 400, 1200, 1300, 1400, 1600]))
        self.assertEqual(report['crossings'][0]['events'], ['v1', 'resize'])
        self.assertEqual(report['segments'][1]['frames'], 0)
        self.assertIsNone(report['segments'][-1]['receipt']['p99_ms'])
        self.assertNotIn('done', report['segments'][0])

    def test_live_drive_and_idle_have_no_scripted_camera_boundaries(self):
        for name, legacy_route in [('live-drive', True), ('live-drive', False), ('idle', False)]:
            run = legacy([0, 200, 400, 1200, 1400, 1800])
            run['scenario'] = name
            if name == 'live-drive' and not legacy_route:
                run['drive_route'] = 'coast-v1'
            run['events'] = [dict(action=k, planned_ns=run['origin_ns']+t*pty.MS,
                                  sent_ns=run['origin_ns']+t*pty.MS+1)
                             for t, k in pty.trace(2, name == 'idle', name == 'live-drive',
                                                   legacy_steering=legacy_route)]
            if name == 'live-drive':
                with self.assertRaisesRegex(ValueError, 'requires a trace'):
                    segments.analyze(run)
            _, cuts = segments.boundaries(run)
            labels = [label for label, _ in cuts[:-1]]
            self.assertEqual(labels, ['start', 'resize'] if name == 'live-drive' else ['start'])

    def test_motion_recomputed_across_resize(self):
        run = legacy(range(0, 2000, 50))
        run.update(seconds=2, scenario='live-drive', drive_route='coast-v1',
                   drive_backup_sha256=pty.DRIVE_SHA256)
        run['events'] = [dict(action=k, planned_ns=run['origin_ns']+t*pty.MS,
                              sent_ns=run['origin_ns']+t*pty.MS+1)
                         for t, k in pty.trace(2, live_drive=True)]
        run['gtt_trace'] = perf_trace.parse([
            frame(i, i*50000, i*50000+100) +
            f' presentation={i} interpolation_delay_us=0 done_ns={i*50000000+100000}'
            f' car=2 x_mm=2000 z_mm={132000+(i-1)*100} chase=true'
            for i in range(len(run['frames']))])
        rows = run['gtt_trace']
        rows[0]['chase'] = rows[-1]['chase'] = False  # warmup and stop excluded
        proof = pty.drive_proof(run)
        self.assertEqual(proof['vehicle_chase_frames'], 40)
        self.assertEqual(proof['vehicle_moving_gaps'], 39)
        self.assertEqual(proof['vehicle_path_m'], 3.9)
        self.assertEqual(proof['vehicle_min_half_second_m'], .9)
        run['metrics'].update(proof)
        report = segments.analyze(run)
        self.assertEqual(report['drive_proof'], proof)
        self.assertEqual([s['after'] for s in report['segments']], ['start', 'resize'])
        # A batch of moving poses with a single receipt cannot fill a stall.
        stalled = legacy([0]*10 + list(range(500, 2000, 50)))
        stalled.update({k: run[k] for k in ('seconds', 'scenario', 'drive_route', 'events',
                                            'drive_backup_sha256', 'gtt_trace')})
        with self.assertRaisesRegex(ValueError, 'sustained'):
            segments.analyze(stalled)
        for change in [dict(chase=False), dict(car=3), dict(bytes=31)]:
            bad = [*rows]
            bad[21] = dict(rows[21], **change)
            with self.subTest(change=change), self.assertRaises(ValueError):
                segments.analyze(dict(run, gtt_trace=bad))
        with self.assertRaises(ValueError):
            segments.analyze(dict(run, drive_backup_sha256='other'))
        for position in [lambda i: 0, lambda i: min(i, 28)*100, lambda i: (i%2)*1200,
                         lambda i: (i//5)*1000, lambda i: max(i-12, 0)*100,
                         lambda i: min(i, 15)*100 + max(i-25, 0)*100]:
            bad = dict(run, gtt_trace=[dict(row, z_mm=132000+position(i)) for i, row in enumerate(rows)])
            with self.assertRaises(RuntimeError):
                pty.drive_proof(bad)
            with self.assertRaises(ValueError):
                segments.analyze(bad)  # stored passing metrics must not qualify it

    def test_fixture_preflight(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(pty.subprocess, 'run') as cargo:
            backup = Path(tmp) / 'absent' / 'drive.gtt'
            def export(command, *, env, cwd, check):
                self.assertEqual(command, ['cargo', 'test', '--release', '--locked', '--bin', 'gtt',
                                           'store::tests::export_drive_start', '--', '--ignored', '--exact'])
                self.assertTrue(check)
                path = Path(env['GTT_DRIVE_OUT'])
                self.assertTrue(path.is_absolute())
                self.assertNotEqual(path, backup)
                path.write_bytes(b'fixture')
            cargo.side_effect = export
            with self.assertRaises(RuntimeError):
                pty.ensure_drive_backup(backup)
            self.assertFalse(backup.exists())
            expected = pty.hashlib.sha256(b'fixture').hexdigest()
            with patch.object(pty, 'DRIVE_SHA256', expected):
                with patch.object(pty.sys, 'argv', ['perf_pty.py', '--ensure-drive-backup', str(backup)]), \
                        patch('builtins.print') as output:
                    self.assertEqual(pty.main(), 0)
                    output.assert_called_once_with(f'{expected}  {backup}')
                self.assertEqual(backup.read_bytes(), b'fixture')
                cargo.reset_mock()
                pty.ensure_drive_backup(backup)
                backup.write_bytes(b'user save')
                with self.assertRaises(RuntimeError):
                    pty.ensure_drive_backup(backup)
                self.assertEqual(backup.read_bytes(), b'user save')
                cargo.assert_not_called()

    def test_reject_failed_corrupt_and_late_runs(self):
        for key, value in [('exit_code', 1), ('error', 'failed'), ('gaps_ns', [0]), ('scenario', 'live-drive')]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                segments.analyze(dict(legacy([0, 1]), **{key: value}))
        run = legacy([0, 1])
        run['events'][-1]['sent_ns'] = run['events'][-1]['planned_ns'] + 100*pty.MS
        with self.assertRaises(ValueError):
            segments.analyze(run)

    def test_backup_restore_must_produce_world(self):
        with tempfile.TemporaryDirectory() as home, patch.object(pty.subprocess, 'run') as restore:
            backup = Path(home) / 'car.gtt'
            backup.write_bytes(b'fixture')
            expected = pty.digest(backup)
            with self.assertRaises(RuntimeError):
                pty.restore_drive('fixture', home, backup, expected)
            (Path(home) / 'world').mkdir()
            (Path(home) / 'world/world.sqlite3').touch()
            pty.restore_drive('fixture', home, backup, expected)
            self.assertEqual(restore.call_args.args[0], ['fixture', 'restore', backup, '--world', 'world'])
            backup.write_bytes(b'changed')
            with self.assertRaises(RuntimeError):
                pty.restore_drive('fixture', home, backup, expected)


if __name__ == '__main__':
    unittest.main()
