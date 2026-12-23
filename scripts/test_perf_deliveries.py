"""Synthetic deliveries: no builds, terminal, or benchmark directories."""
import json
from pathlib import Path
import tempfile
import unittest

if __package__:
    from . import perf_jitter, perf_pty, perf_trace
    from .test_perf_trace import frame, sample
else:
    import perf_jitter, perf_pty, perf_trace
    from test_perf_trace import frame, sample


def capture(stamps, hz):
    return dict(exit_code=0, present_hz=hz, origin_ns=stamps[0],
                metrics=dict(frames=len(stamps), frame_bytes=len(stamps)*30),
                gaps_ns=[b-a for a, b in zip(stamps, stamps[1:])],
                frames=[[30*i, 30*i+30, t] for i, t in enumerate(stamps)],
                reads=[[30*i+30, t] for i, t in enumerate(stamps)])


class DeliveryTests(unittest.TestCase):
    def test_paint_round_trips_through_pty_and_json(self):
        line = (frame(0, 0, 100) + ' prepared_us=80 presentation=0 interpolation_delay_us=0'
                ' done_ns=100000 car=2 x_mm=-3 z_mm=4 chase=true paint_wall_us=70'
                ' near_misses=1 far_misses=2 terrain_miss_us=20 paint_cpu_us=50\n')
        rows = perf_pty.parse_trace([line.encode('ascii')])
        run = json.loads(json.dumps(dict(gtt_trace=rows)))
        self.assertEqual(perf_jitter.parse_rows(run), rows)
        self.assertEqual(rows[0]['paint_cpu_us'], 50)

    def test_fractional_budgets(self):
        for hz in (30, 60, 120):
            floor = 1_000_000_000 // hz
            metrics = perf_pty.cadence([0, floor, floor+1, 100_000_000])
            self.assertEqual(metrics[f'over_{hz}hz'], 2)
            self.assertEqual(metrics[f'over_{hz}hz_pct'], 50)
            self.assertAlmostEqual(metrics[f'excess_{hz}hz_ms'], (floor+1)/1e6 + 100 - 2000/hz)
            self.assertAlmostEqual(metrics[f'p50_abs_jitter_{hz}hz_us'], 2/3000)

    def test_order_not_tick_and_coalesced_reads(self):
        rows = perf_trace.parse([frame(7, 0, 100), frame(7, 0, 200, 110),
                                 frame(7, 0, 40000, 300), frame(7, 0, 50000, 40100)])
        run = capture([0, 40000000, 40000000, 150000000], 120)
        del run['reads'][1]
        result = perf_trace.analyze(rows, run)
        self.assertEqual((result['ticks'], result['successful'], result['pty_over_30hz']), (1, 4, 2))
        self.assertEqual([e['pty']['gap_ns'] for e in result['events']], run['gaps_ns'])
        self.assertTrue(all(e['intervening_ticks'] == 0 for e in result['events']))
        jitter = perf_jitter.analyze(rows, run, events=True)
        self.assertEqual(jitter['repeated_frames'], 3)
        self.assertEqual(jitter['missing_ticks'], 0)
        self.assertIsNone(jitter['all_samples']['gap_us'])
        self.assertEqual(jitter['input_age_us']['p50'], 200)
        self.assertEqual(jitter['snapshot_age_us']['p50'], 196)
        self.assertEqual(jitter['receipt']['coalesced'], 1)
        self.assertEqual(jitter['receipt']['span_fps'], 20)
        self.assertEqual(jitter['receipt']['span_bytes_per_s'], 600)
        self.assertEqual(jitter['done']['over_120hz'], 2)
        self.assertEqual(jitter['done']['over_60hz'], 1)
        for event in jitter['events']:
            self.assertAlmostEqual(sum(event['contributions_us'].values()), event['gaps_us']['receipt']-1e6/30)

    def test_window_starts_inside_tick(self):
        rows = perf_trace.parse([frame(0, 0, 100), frame(0, 0, 16767, 16000), sample(1, 33000),
                                 frame(2, 66000, 66100), frame(2, 66000, 82766, 82000)])
        run = capture([10, 20, 50000020, 1000000020], 60)
        run.update(origin_ns=20, seconds=1, gaps_ns=[50000000], gtt_trace=rows,
                   metrics=dict(frames=2, frame_bytes=60, fps=2, bytes_per_s=60))
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'run.json'
            path.write_text(json.dumps(run))
            result = perf_jitter.load(path, events=True)
        self.assertEqual(result['events'][0]['missing'], {1: 'unpublished'})
        self.assertEqual(result['input_age_us']['p100'], 16767)
        self.assertEqual(result['all_samples']['gap_us']['p50'], 33000)
        self.assertEqual(result['frame_bytes'], 60)
        self.assertEqual(result['bytes_per_s'], 60)
        self.assertAlmostEqual(result['receipt']['excess_60hz_ms'], 50 - 1000/60)
        run['frames'][0][0] += 1  # corrupt warmup
        with self.assertRaises(ValueError):
            perf_jitter.analyze(rows, run)

    def test_host_age_is_not_trimmed_or_joined_by_tick(self):
        payload = b'\x1b[?2026h\x1b[?25l\x1b[40;1Htest\x1b[0m\x1b[?2026l'
        entry = b'\x1b[?1049h'
        data = entry + payload*4 + b'\x1b[?1049l'
        reads = [(len(entry)+len(payload)*i, stamp) for i, stamp in enumerate((0, 1, 10000001, 100000001), 1)]
        display = dict(delivery_us=dict(count=4, mean=20, max=42), snapshot_age_us=dict(count=4, mean=15, max=31))
        run = dict(reads=reads, origin_ns=1, cpu_pct=0, user_s=0, system_s=0, peak_rss_bytes=0,
                   gtt_perf={'terminal-display': display})
        run['gtt_trace'] = [dict(tick=1, presentation=i, interpolation_delay_us=delay,
                                 bytes=len(payload), success=True)
                            for i, delay in enumerate((25000, 16666, 8333, 0))]
        metrics = perf_pty.analyze(data, run, 1, idle=True)
        self.assertEqual(metrics['interpolated_frames'], 2)
        self.assertEqual(metrics['p100_interpolation_delay_us'], 16666)
        self.assertEqual(metrics['host_delivery_us_count'], 4)
        self.assertEqual(metrics['host_snapshot_age_us_mean'], 15)
        self.assertEqual(metrics['fps'], 3)
        self.assertEqual(metrics['over_120hz'], 2)
        self.assertEqual(metrics['over_60hz'], 1)

    def test_exact_tail_ordinals_and_sub_microsecond_budget(self):
        lines = [frame(7, 0, 100) + ' presentation=1 interpolation_delay_us=25000 done_ns=100000',
                 frame(7, 0, 8433, 110) + ' presentation=2 interpolation_delay_us=8333 done_ns=8433334',
                 frame(7, 0, 16766, 8500) + ' presentation=3 interpolation_delay_us=0 done_ns=16766667']
        rows = perf_trace.parse(lines)
        run = capture([0, 100, 200, 300], 120)
        run.update(origin_ns=100, gaps_ns=[100, 100], metrics=dict(frames=3, frame_bytes=90))
        report = perf_jitter.analyze(rows, run, events=True)
        self.assertEqual(report['done']['over_120hz'], 1)
        self.assertEqual(report['interpolated_frames'], 2)
        self.assertEqual(report['interpolation_delay_us']['p50'], 8333)
        self.assertEqual(report['events'][0]['presentation'], 2)
        self.assertEqual(report['frame_bytes'], 90)
        with self.assertRaisesRegex(ValueError, 'frame count'):
            perf_trace.analyze(rows, capture([0, 100, 200], 120))
        for bad in [lines[1].replace('presentation=2', 'presentation=3'),
                    lines[1].replace('us=8333', 'us=25000'), lines[1].replace('8433334', '8434000'),
                    frame(7, 0, 8433, 110)]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                perf_trace.parse([lines[0], bad])

    def test_motion_is_observed_on_matched_draws_only(self):
        stamps = [0, 100, 200, 300, 2000000100]
        run = capture(stamps, 60)
        run.update(seconds=2, origin_ns=100, gaps_ns=[100, 100], metrics=dict(frames=3, frame_bytes=90),
                   drive_backup_sha256=perf_pty.DRIVE_SHA256)
        lines = [frame(i, i*1000, i*1000+100) +
                 f' presentation={i} interpolation_delay_us=0 done_ns={i*1000000+100000}'
                 f' car=2 x_mm={x} z_mm=132000 chase=true'
                 for i, x in enumerate([-50000, -500, 500, -500, 50000])]
        run['gtt_trace'] = perf_trace.parse(lines)
        # Two metres of path and a metre of excursion, but no forward progress.
        with self.assertRaisesRegex(RuntimeError, 'sustained'):
            perf_pty.drive_proof(run)
        run['seconds'] = 4
        run['frames'][-1][2] = run['reads'][-1][1] = 4000000100
        with self.assertRaisesRegex(RuntimeError, 'sustained'):
            perf_pty.drive_proof(run)
        run['seconds'] = 2
        for change in [dict(car=3), dict(chase=False), dict(x_mm=-500), dict(bytes=31)]:
            run['gtt_trace'] = perf_trace.parse(lines)
            run['gtt_trace'][2].update(change)
            with self.subTest(change=change), self.assertRaises(RuntimeError):
                perf_pty.drive_proof(run)
        run['gtt_trace'] = perf_trace.parse([line.split(' car=')[0] for line in lines])
        with self.assertRaises(RuntimeError):
            perf_pty.drive_proof(run)
        for bad in ['x_mm=1.1', 'x_mm=2147483648', 'x_mm=--12', '']:
            with self.assertRaises(ValueError):
                perf_trace.parse([lines[0].replace('x_mm=-50000', bad)])

    def test_ambiguous_or_inconsistent_repeats(self):
        first = frame(8, 0, 100)
        again = frame(8, 0, 200, 120)
        for bad in [first, sample(8, 0), frame(8, 0, 200, 90), frame(8, 1, 200, 120),
                    again.replace('pending=false', 'pending=true')]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                perf_trace.parse([first, bad])
        # A collapsed trace of nonzero ticks is NOT a safe suffix match.
        run = capture([0, 1, 2], 60)
        for lines in [[first, again], [first, frame(9, 300, 400)]]:
            with self.assertRaisesRegex(ValueError, 'frame count'):
                perf_trace.analyze(perf_trace.parse(lines), run)


if __name__ == '__main__':
    unittest.main()
