import unittest

if __package__:
    from .perf_jitter import analyze, perf_trace
    from .test_perf_trace import frame, sample
else:
    from perf_jitter import analyze, perf_trace
    from test_perf_trace import frame, sample


class JitterTests(unittest.TestCase):
    def test_slot_breakdown_uses_the_later_of_deadline_and_publication(self):
        rows = perf_trace.parse([
            frame(0, 10, 100, 30) + ' presentation=0 done_ns=100000 interpolation_delay_us=0'
            ' slot_deadline_us=5 slot_wake_us=20 slot_rebased=1',
            frame(1, 110, 200, 150) + ' presentation=1 done_ns=200000 interpolation_delay_us=16666'
            ' slot_deadline_us=130 slot_wake_us=140 slot_rebased=0'])
        report = analyze(rows, events=True)
        slots = report['slots_by_interpolation_delay_us']
        self.assertEqual(slots['0']['rebases'], 1)
        self.assertEqual(slots['0']['publication_wait_us']['p50'], 9)
        self.assertEqual(slots['0']['wake_delay_us']['p50'], 6)
        self.assertEqual(slots['0']['after_wake_us']['p50'], 10)
        self.assertEqual(slots['0']['start_late_us']['p50'], 25)
        self.assertEqual(slots['16666']['publication_wait_us']['p50'], 0)
        self.assertEqual(slots['16666']['wake_delay_us']['p50'], 10)
        self.assertEqual(report['events'][0]['slot_wake_us'], 140)

    def test_serial_slot_splits_previous_work_but_not_overlapping_previews(self):
        rows = perf_trace.parse([
            frame(0, 0, 100) + ' presentation=0 done_ns=100000 interpolation_delay_us=0'
            ' slot_deadline_us=1 slot_wake_us=5 slot_rebased=0',
            frame(1, 50, 200, 140) + ' presentation=1 done_ns=200000 interpolation_delay_us=16666'
            ' slot_deadline_us=80 slot_wake_us=130 slot_rebased=0'])
        key = 'slots_by_interpolation_delay_us'
        slots = analyze(rows)[key]
        self.assertNotIn('serial', slots['0'])
        serial = slots['16666']['serial']
        self.assertEqual((serial['pairs'], serial['prior_busy']), (1, 1))
        self.assertEqual(serial['prior_busy_us']['p50'], 20)
        self.assertEqual(serial['residual_us']['p50'], 30)
        rows[1]['slot_wake_us'] = 90
        with self.assertRaisesRegex(ValueError, 'previous completion'):
            analyze(rows)
        rows[1]['prepared_us'] = 150
        self.assertNotIn('serial', analyze(rows)[key]['16666'])

    def test_serial_residual_excludes_intervening_discarded_work(self):
        rows = perf_trace.parse([
            frame(0, 0, 100) + ' presentation=0 done_ns=100000 interpolation_delay_us=0'
            ' slot_deadline_us=1 slot_wake_us=5 slot_rebased=0',
            sample(1, 200)+' publish_us=204 replaced_pending=false discarded=true',
            frame(2, 300, 400, 350) + ' presentation=1 done_ns=400000 interpolation_delay_us=0'
            ' slot_deadline_us=310 slot_wake_us=340 slot_rebased=0'])
        slots = analyze(rows)['slots_by_interpolation_delay_us']['0']
        self.assertEqual(slots['frames'], 2)
        self.assertNotIn('serial', slots)

    def test_discarded_grid_was_taken_not_replaced(self):
        rows = perf_trace.parse([frame(0, 0, 100),
                                 sample(1, 200)+' publish_us=204 replaced_pending=false discarded=true',
                                 frame(2, 300, 400)])
        self.assertEqual(analyze(rows)['missing_by_reason'], {'discarded': 1})
        rows[-1]['replaced_pending'] = True
        with self.assertRaises(ValueError):
            analyze(rows)

    def test_exact_boundaries_and_age(self):
        times = [200000, 233333, 266667, 366667, 466668]
        rows = perf_trace.parse([frame(i, t-100, t) for i, t in enumerate(times)])
        result = analyze(rows)
        self.assertEqual(result['input_age_us']['p95'], 100)
        self.assertEqual(result['done']['over_30hz'], 3)
        self.assertEqual(result['done']['over_100ms'], 1)
        self.assertEqual(result['dominant_over_100ms']['done'], {'sample_drift': 1})
        self.assertAlmostEqual(result['done']['abs_jitter_us']['p50'], 2/3)

    def test_replaced_victim_and_unpublished_tick(self):
        rows = perf_trace.parse([frame(10, 0, 90000), sample(11, 33333),
                                 sample(12, 66667)+' publish_us=66671 replaced_pending=false',
                                 frame(13, 100000, 101000).replace('false', 'true')])
        result = analyze(rows, events=True)
        event, = result['events']
        self.assertEqual(event['missing'], {11: 'unpublished', 12: 'replaced'})
        self.assertEqual(result['missing_ticks'], 2)
        self.assertEqual(result['all_samples']['gap_us']['p100'], 33334)
        self.assertEqual(event['gaps_us']['done'], 11000)
        self.assertLess(event['contributions_us']['render'], 0)
        self.assertAlmostEqual(sum(event['contributions_us'].values()), 11000-1e6/30)
        rows[-1]['replaced_pending'] = False
        with self.assertRaises(ValueError):
            analyze(rows)

    def test_overlap_and_stage_attribution(self):
        for stage, key in [('sample', 'tick_start_us'), ('tick', 'tick_end_us'),
                           ('snapshot', 'publish_us'), ('queue', 'render_us'),
                           ('render', 'output_start_us'), ('output', 'output_end_us')]:
            rows = perf_trace.parse([frame(0, 0, 100), frame(1, 33333, 33433)])
            keys = list(rows[1])
            for field in keys[keys.index(key):]:
                if field.endswith('_us') and 'total' not in field:
                    rows[1][field] += 70000
            self.assertEqual(analyze(rows)['dominant_over_100ms']['done'], {stage: 1})
        rows = perf_trace.parse([frame(0, 0, 50000), frame(1, 33333, 100000, 50001)])
        event, = analyze(rows, events=True)['events']
        self.assertEqual(event['in_done_gap_us']['queue'], 1)
        self.assertEqual(sum(event['in_done_gap_us'].values()), 50000)

    def test_pty_window_and_separate_clocks(self):
        rows = perf_trace.parse([frame(i, i*33000, i*33000+100) for i in range(4)])
        stamps = [10, 20, 100000021, 200000000]
        run = dict(origin_ns=20, metrics={'frames': 2}, gaps_ns=[100000001], exit_code=0,
                   frames=[[30*i, 30*i+30, t] for i, t in enumerate(stamps)],
                   reads=[[30*i+30, t] for i, t in enumerate(stamps)])
        result = analyze(rows, run, True)
        self.assertEqual((result['first_tick'], result['last_tick']), (1, 2))
        self.assertEqual(result['done']['over_30hz'], 0)
        self.assertEqual(result['dominant_over_100ms']['receipt'], {'receipt_residual': 1})
        with self.assertRaises(ValueError):
            analyze(rows[2:], run)
        run['gaps_ns'][0] -= 1
        with self.assertRaises(ValueError):
            analyze(rows, run)

    def test_failed_and_incomplete(self):
        rows = perf_trace.parse([frame(0, 0, 100), frame(1, 33000, 33100)])
        rows[0]['success'] = False
        with self.assertRaises(ValueError):
            analyze(rows)
        rows[0]['success'] = True
        del rows[0]['output_end_us']
        with self.assertRaises(ValueError):
            analyze(rows)


if __name__ == '__main__':
    unittest.main()
