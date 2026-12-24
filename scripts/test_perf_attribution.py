"""Set QUAL00_EVIDENCE to the reference TSV directory to check all 16 sibling captures."""
import csv
import json
import os
from pathlib import Path
import tempfile
import unittest

if __package__:
    from . import perf_attribution as attribution
    from .test_perf_trace import PRODUCER, TERRAIN, frame
else:
    import perf_attribution as attribution
    from test_perf_trace import PRODUCER, TERRAIN, frame


class AttributionTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.path = Path(temp.name)
        self.lines = [frame(i, t, t + 100) + f' presentation={i} done_ns={(t+100)*1000+i}'
                      f' interpolation_delay_us={delay}'
                      for i, (t, delay) in enumerate([(0, 0), (1000, 16666), (34000, 0), (134000, 0)])]
        self.data = (b'\x1b[?2026h' + b'x' * 14 + b'\x1b[?2026l') * 4
        stamps = [0, 1000000, 34000000, 134000001]
        self.run = dict(present_hz=60, seconds=1, exit_code=0, origin_ns=stamps[1],
                        frames=[[30*i, 30*i+30, t] for i, t in enumerate(stamps)],
                        reads=[[30*i+30, t] for i, t in enumerate(stamps)], total_pty_bytes=len(self.data),
                        events=[dict(action='resize', planned_ns=stamps[2], wake_late_ns=500)],
                        resize_started_ns=stamps[2], gaps_ns=[33000000, 100000001],
                        metrics=dict(frames=3, frame_bytes=90))

    def load(self):
        self.run.setdefault('gtt_trace', attribution.perf_trace.parse(self.lines))
        (self.path / 'stderr').write_text('\n'.join(self.lines))
        (self.path / 'pty.bin').write_bytes(self.data)
        path = self.path / 'run.json'
        path.write_text(json.dumps(self.run))
        return attribution.load(path)

    def test_worker_service_does_not_shift_receipts(self):
        self.lines.append(TERRAIN)
        self.run['gtt_trace'] = attribution.perf_trace.parse(self.lines, metadata=self.run)
        _, events = self.load()
        self.assertEqual([r['ordinal'] for r in events], [2, 3])
        self.run['gtt_terrain']['near_build_us'] += 1
        with self.assertRaisesRegex(ValueError, 'stderr disagrees'):
            self.load()

    def test_whole_run_producer_verified_separately(self):
        self.lines = [line + f' prepared_us={start+60}' for line, start in
                      zip(self.lines, (0, 1000, 34000, 134000), strict=True)]
        self.lines.append(PRODUCER.replace('grids=2', 'grids=5').replace('prepare_wall_us=80', 'prepare_wall_us=260'))
        self.run['gtt_trace'] = attribution.perf_trace.parse(self.lines, metadata=self.run)
        _, events = self.load()
        self.assertEqual([r['ordinal'] for r in events], [2, 3])
        self.run['gtt_producer']['paint_wall_us'] += 1
        with self.assertRaisesRegex(ValueError, 'stderr disagrees'):
            self.load()

    def test_window_clocks_and_strict_thresholds(self):
        hz, rows = self.load()
        a, b = rows
        self.assertEqual((a['ordinal'], a['resize'], a['late_send'], a['prev_preview']), (2, True, .5, True))
        self.assertEqual((b['ordinal'], b['resize'], b['late_send']), (3, False, 0))
        self.assertAlmostEqual(a['receipt'], -.001)
        for x in rows:
            signed = sum(v for k, v in x.items() if k.startswith('d_'))
            # Completion timestamps advance one ns beyond the integer-us stages.
            self.assertAlmostEqual(1e6 / hz + signed, x['pty'] - .001)
        result = attribution.report(hz, rows)
        self.assertEqual(result['over_33ms']['pty'], 1)
        self.assertEqual(result['over_100ms']['pty'], 1)
        self.assertEqual(result['over_100ms']['done'], 1)
        pre = result['starvation_over_33ms']['pre']
        self.assertEqual((pre['prior_interrupted'], pre['median_sample_gap_us']), (1, 100000))
        self.assertIsNone(result['starvation_over_33ms']['output']['write_share'])
        b['run'] = 'other'
        self.assertEqual(attribution.starvation(rows)['pre']['pairs'], 0)

    def test_idle_default_and_fractional_period(self):
        self.run.update(scenario='idle', present_hz=None)
        self.run['frames'][2][2] = self.run['reads'][2][1] = 34333333
        self.run['frames'][3][2] = self.run['reads'][3][1] = 67666667
        self.run['gaps_ns'] = [33333333, 33333334]
        hz, rows = self.load()
        self.assertEqual(hz, 30)
        result = attribution.report(hz, rows)
        self.assertEqual((result['over_30hz']['pty'], result['over_33ms']['pty']), (1, 2))
        self.assertEqual(result['starvation_over_30hz']['pre']['count'], 1)
        self.assertEqual(result['starvation_over_33ms']['pre']['count'], 2)
        self.assertAlmostEqual(result['over_30hz']['excess_us'], 2 / 3000)
        self.assertIsNone(result['distributions_us']['paint_cpu'])
        self.assertIsNone(result['distributions_us']['paint_wall'])
        for bad in (0, False, -1, '30'):
            self.run['present_hz'] = bad
            with self.assertRaisesRegex(ValueError, 'presentation rate'):
                self.load()

    def test_callback_observations_are_not_wall_stages(self):
        paint = ' paint_wall_us=50 near_misses=0 far_misses=0 terrain_miss_us=0'
        self.lines[2] += paint
        self.lines[3] += paint + ' paint_cpu_us=0'
        hz, rows = self.load()
        dist = attribution.report(hz, rows)['distributions_us']
        self.assertEqual(dist['in_gap_render_to_output_wall'], dist['paint'])
        self.assertEqual(dist['paint']['p50'], 85)
        self.assertEqual((dist['paint_wall']['samples'], dist['paint_wall']['p50']), (2, 50))
        self.assertEqual((dist['paint_cpu']['samples'], dist['paint_cpu']['p50']), (1, 0))

    def test_repeat_and_overlapping_preview(self):
        self.lines[2] = (frame(1, 1000, 1200, 1090) + ' prepared_us=1150 presentation=2'
                         ' done_ns=1200002 interpolation_delay_us=8333')
        self.lines[3] = self.lines[3].replace('tick=3', 'tick=2')
        self.lines[1] += ' prepared_us=1080'
        _, (repeat, _) = self.load()
        self.assertEqual((repeat['step'], repeat['paint'], repeat['slot']), (0, 90, 0))
        self.assertEqual(repeat['samp'], 0)

    def test_output_and_local_cap(self):
        _, rows = self.load()
        rows[1].update(wall='output', output=40000, write=30000, readgap=11000, bytes=16384, step=0)
        out = attribution.starvation(rows)['output']
        self.assertEqual((out['write_share'], out['read_stalls'], out['large_16kib'], out['repeats']),
                         (.75, 1, 1, 1))
        self.assertEqual(attribution.local_cap(rows[1:], 33000, 'write', 10000)['recoverable_us'], 20000)

    def test_reject_prefix_loss_even_with_equal_sizes(self):
        self.lines.pop(0)
        with self.assertRaisesRegex(ValueError, 'ordinals'):
            self.load()

    def test_no_legacy_alignment(self):
        self.lines = [line.split(' presentation=')[0] for line in self.lines]
        with self.assertRaisesRegex(ValueError, 'ordinals'):
            self.load()

    def test_check_per_frame_bytes_even_outside_window(self):
        self.lines[0] = self.lines[0].replace('bytes=30', 'bytes=29')
        with self.assertRaisesRegex(ValueError, 'PTY frame mismatch'):
            self.load()

    def test_measured_byte_total(self):
        self.run['metrics']['frame_bytes'] -= 1
        with self.assertRaisesRegex(ValueError, 'bytes'):
            self.load()

    def test_raw_capture_mismatch(self):
        self.data = b'x' * 30 + self.data[30:]
        with self.assertRaisesRegex(ValueError, 'markers'):
            self.load()
        self.data += b'x'
        with self.assertRaisesRegex(ValueError, 'byte count'):
            self.load()

    def test_stderr_mismatch(self):
        self.load()
        self.run['gtt_trace'][0]['write_total_us'] -= 1
        with self.assertRaisesRegex(ValueError, 'stderr'):
            self.load()


@unittest.skipUnless(os.getenv('QUAL00_EVIDENCE'), 'optional read-only reference comparison')
class ReferenceTests(unittest.TestCase):
    def test_all_gaps(self):
        root = Path(os.environ['QUAL00_EVIDENCE'])
        for hz in (60, 120):
            for label in 'AB':
                with self.subTest(hz=hz, label=label):
                    paths = sorted((root.parent / f'qual00-{hz}').glob(f'*-{label}'))
                    self.assertEqual(len(paths), 4)
                    rows = []
                    for path in paths:
                        rate, gaps = attribution.load(path)
                        self.assertEqual(rate, hz)
                        rows.extend(gaps)
                    with (root / f'{hz}{label}.tsv').open() as stream:
                        expected = csv.DictReader(stream, delimiter='\t')
                        for actual, reference in zip(rows, expected, strict=True):
                            self.assertEqual(actual.keys(), reference.keys())
                            for key, value in actual.items():
                                self.assertEqual(str(value), reference[key], (actual['run'], actual['ordinal'], key))
                    result = attribution.report(hz, rows)
                    self.assertEqual(result['gaps'], len(rows))
                    json.dumps(result, allow_nan=False)


if __name__ == '__main__':
    unittest.main()
