import unittest

if __package__:
    from .perf_trace import analyze, parse
else:
    from perf_trace import analyze, parse


def sample(tick, start):
    return (f'GTT_TRACE terminal tick={tick} sample_us={start} tick_start_us={start+1} '
            f'tick_end_us={start+3}')


def frame(tick, start, done, render=None):
    return (sample(tick, start) + f' publish_us={start+4} replaced_pending=false '
            f'render_us={start+5 if render is None else render} output_start_us={done-10} '
            f'output_end_us={done-1} write_total_us=7 flush_total_us=1 bytes=30 '
            f'done_us={done} success=true')


PRODUCER = ('GTT_TRACE producer grids=2 prepare_wall_us=80 paint_wall_us=70 near_misses=2 '
            'far_misses=1 terrain_miss_us=10 discarded_grids=1 discarded_prepare_wall_us=40 '
            'discarded_paint_wall_us=35 discarded_near_misses=2 discarded_far_misses=0 '
            'discarded_terrain_miss_us=8')


TERRAIN = ('GTT_TRACE terrain workers=2 near_submitted=8 near_rejected=4 near_canceled=1 '
           'near_started=6 near_start_delay_us=99 near_built=5 near_build_us=333 near_published=3 '
           'far_submitted=1 far_rejected=0 far_canceled=1 far_started=0 far_start_delay_us=0 '
           'far_built=0 far_build_us=0 far_published=0')


class TraceTests(unittest.TestCase):
    def test_optional_slot_is_complete_and_precedes_render(self):
        legacy = frame(0, 10, 100, render=30)
        exact = legacy + ' presentation=0 done_ns=100000 interpolation_delay_us=0'
        slot = ' slot_deadline_us=5 slot_wake_us=14 slot_rebased=0'
        self.assertNotIn('slot_wake_us', parse([exact])[0])
        self.assertEqual(parse([exact + slot])[0]['slot_wake_us'], 14)
        parse([exact + ' slot_deadline_us=30 slot_wake_us=30 slot_rebased=1'])
        for bad in (legacy + slot, exact + slot.rsplit(' ', 1)[0],
                    exact + slot.replace('rebased=0', 'rebased=2'),
                    exact + slot.replace('deadline_us=5', 'deadline_us=15'),
                    exact + slot.replace('wake_us=14', 'wake_us=13'),
                    exact + slot.replace('wake_us=14', 'wake_us=31')):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse([bad])
    def test_terrain_is_optional_whole_run_service_not_a_receipt(self):
        tail = sample(3050, 0)
        for trailers in ([TERRAIN], [TERRAIN, PRODUCER]):
            metadata = {}
            self.assertEqual(parse([tail, *trailers], metadata=metadata), parse([tail]))
            self.assertEqual(metadata['gtt_terrain']['near_submitted'], 8)
        for bad in (TERRAIN + ' workers=2', TERRAIN + ' tick=1', TERRAIN.replace(' workers=2', ''),
                    TERRAIN.replace('workers=2', 'workers=0'), TERRAIN.replace('workers=2', 'workers=5'),
                    TERRAIN.replace('near_started=6', 'near_started=8'), TERRAIN.replace('near_built=5', 'near_built=7'),
                    TERRAIN.replace('near_published=3', 'near_published=6'), TERRAIN.replace('far_build_us=0', 'far_build_us=1'),
                    TERRAIN.replace('far_start_delay_us=0', 'far_start_delay_us=1')):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse([tail, bad])
        for trailers in ([TERRAIN, TERRAIN], [PRODUCER, TERRAIN], [TERRAIN, sample(3051, 5)]):
            with self.assertRaises(ValueError):
                parse([tail, *trailers])

    def test_attempted_work_after_discard_subtraction(self):
        # All attempts evicted: only the trailer constrains their durations.
        tail = sample(50, 100)
        parse([tail, PRODUCER.replace('wall_us=40', 'wall_us=46')])  # 34/35 after flooring
        for discarded in (47, 79):
            with self.subTest(discarded=discarded), self.assertRaisesRegex(ValueError, 'producer'):
                parse([tail, PRODUCER.replace('wall_us=40', f'wall_us={discarded}')])
        with self.assertRaisesRegex(ValueError, 'producer'):
            parse([tail, PRODUCER.replace('far_misses=1', 'far_misses=0')])

    def test_complete_attempt_sums_allow_fractional_carries(self):
        rows = [frame(i, start, start + 100) + f' prepared_us={start+25} presentation={i}'
                f' done_ns={(start+100)*1000} interpolation_delay_us=0 paint_wall_us=17 near_misses=0'
                for i, start in enumerate((0, 100))]
        rows[0] += ' far_misses=0 terrain_miss_us=0'
        rows[1] += ' far_misses=1 terrain_miss_us=2'
        summary = PRODUCER.replace('grids=2', 'grids=3')
        # Two paints can hide one whole us, plus one from discarded work.
        parse(rows + [summary.replace('wall_us=70', 'wall_us=71')])
        for bad in (summary.replace('wall_us=70', 'wall_us=72'),
                    summary.replace('wall_us=70', 'wall_us=68'),
                    summary.replace('far_misses=1', 'far_misses=2')):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, 'producer'):
                parse(rows + [bad])

    def test_retained_attempts_fit_producer(self):
        row = (frame(0, 0, 100) + ' prepared_us=45 presentation=0 done_ns=100000 interpolation_delay_us=0'
               ' paint_wall_us=35 near_misses=0 far_misses=1 terrain_miss_us=2 paint_cpu_us=30')
        summary = PRODUCER + ' paint_cpu_us=60 discarded_paint_cpu_us=30'
        parse([row, summary])
        for old, new in [('near_misses=0', 'near_misses=1'), ('far_misses=1', 'far_misses=2'),
                         ('prepared_us=45', 'prepared_us=47'), ('paint_wall_us=35', 'paint_wall_us=36'),
                         ('terrain_miss_us=2', 'terrain_miss_us=3'), ('paint_cpu_us=30', 'paint_cpu_us=31')]:
            with self.subTest(field=old), self.assertRaisesRegex(ValueError, 'producer'):
                parse([row.replace(old, new), summary])
        # Rounded endpoints can overstate preparation; discarded fractions
        # can carry into the total even for a single retained paint.
        parse([row.replace('prepared_us=45', 'prepared_us=46').replace('wall_us=35', 'wall_us=34'), summary])
        late = row.replace('tick=0', 'tick=50').replace('presentation=0', 'presentation=1')
        short = late.replace('wall_us=35', 'wall_us=20').replace('prepared_us=45', 'prepared_us=30')
        partial = summary.replace('grids=2', 'grids=3')
        parse([short, partial])
        with self.assertRaisesRegex(ValueError, 'producer'):
            parse([short.replace('near_misses=0', 'near_misses=1'), partial])

    def test_producer_is_optional_whole_run_metadata_not_a_receipt(self):
        a = frame(0, 0, 100) + ' prepared_us=45 presentation=0 done_ns=100000 interpolation_delay_us=0'
        for cpu in ('', ' paint_cpu_us=60 discarded_paint_cpu_us=30'):
            metadata = {}
            rows = parse([a, PRODUCER + cpu], metadata=metadata)
            self.assertEqual(rows, parse([a]))
            self.assertEqual(metadata['gtt_producer']['discarded_grids'], 1)
            self.assertEqual('paint_cpu_us' in metadata['gtt_producer'], bool(cpu))
        # A dropped prefix doesn't reset the lifetime attempted count.
        late = a.replace('tick=0', 'tick=50').replace('presentation=0', 'presentation=9')
        self.assertEqual(parse([late, PRODUCER.replace('grids=2', 'grids=11')]), parse([late]))
        for bad in (PRODUCER + ' presentation=1', PRODUCER + ' grids=2', PRODUCER + ' paint_cpu_us=1',
                    PRODUCER.replace('producer', 'unknown'), PRODUCER.replace('grids=2', 'grids=3'),
                    PRODUCER.replace('grids=2', 'grids=-2'), PRODUCER.replace('wall_us=35', 'wall_us=42'),
                    PRODUCER.replace('near_misses=2', 'near_misses=1', 1), PRODUCER.rsplit(' ', 1)[0]):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse([a, bad])
        for lines in ([a, PRODUCER, PRODUCER], [PRODUCER, a], [PRODUCER]):
            with self.assertRaises(ValueError):
                parse(lines)

    def test_prepared_preview_can_overlap_paint_but_not_output(self):
        a = frame(0, 0, 100) + ' prepared_us=70 presentation=0 done_ns=100000 interpolation_delay_us=0'
        b = frame(1, 50, 140, 80) + ' prepared_us=110 presentation=1 done_ns=140000 interpolation_delay_us=25000'
        self.assertEqual(len(parse([a, b])), 2)
        for invalid in (b.replace('25000', '0'), b.replace('render_us=80', 'render_us=60'),
                        b.replace('prepared_us=110', 'prepared_us=90').replace('output_start_us=130', 'output_start_us=95')):
            with self.assertRaises(ValueError):
                parse([a, invalid])

    def test_display_paint_is_not_an_additional_gap_stage(self):
        a = frame(0, 0, 100) + ' presentation=0 done_ns=100000 interpolation_delay_us=16666'
        b = frame(0, 0, 40100, 110) + ' presentation=1 done_ns=40100000 interpolation_delay_us=0'
        cold = ' paint_wall_us=39000 near_misses=3 far_misses=1 terrain_miss_us=7000'
        warm = ' paint_wall_us=50 near_misses=0 far_misses=0 terrain_miss_us=0'
        legacy, = analyze(parse([a, b]))['events']
        self.assertNotIn('paint_wall_us', legacy)
        self.assertEqual(legacy['render_to_output_wall_us'], 39980)
        for cpu in ('', ' paint_cpu_us=25000'):
            rows = parse([a + warm + cpu.replace('25000', '40'), b + cold + cpu])
            event, = analyze(rows)['events']
            self.assertEqual(event['in_gap_us'], legacy['in_gap_us'])
            self.assertEqual(event['frame_us'], legacy['frame_us'])
            self.assertEqual(event.get('paint_cpu_us'), 25000 if cpu else None)
            self.assertEqual((event['paint_wall_us'], event['near_misses'], event['far_misses'],
                              event['terrain_miss_us']), (39000, 3, 1, 7000))

    def test_prediction_readiness_partitions_misses_without_extra_displays(self):
        a = frame(0, 0, 100) + ' presentation=0 done_ns=100000 interpolation_delay_us=0'
        b = (frame(1, 100, 160100) + ' presentation=1 done_ns=160100000 interpolation_delay_us=0'
             ' paint_wall_us=150000 near_misses=9 far_misses=4 terrain_miss_us=147918')
        states = (' near_not_requested=5 near_pending=3 near_ready_unconsumed=1'
                  ' far_not_requested=1 far_pending=3 far_ready_unconsumed=0')
        legacy, = analyze(parse([a, b]))['events']
        self.assertNotIn('near_pending', legacy)
        for cpu in ('', ' paint_cpu_us=149000'):
            event, = analyze(parse([a, b + states + cpu]))['events']
            self.assertEqual(event['presentation'], 1)
            self.assertEqual(event['in_gap_us'], legacy['in_gap_us'])
            for token in states.split():
                key, value = token.split('=')
                self.assertEqual(event[key], int(value))
        for bad in (states.rsplit(' ', 1)[0], states + ' near_pending=3',
                    states.replace('=5', '=4'), states.replace('=0', '=1'),
                    states.replace('=5', '=-5')):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse([a, b + bad])

    def test_prediction_producer_subsets_and_retained_work(self):
        row = (frame(0, 0, 100) + ' prepared_us=45 presentation=0 done_ns=100000 interpolation_delay_us=0'
               ' paint_wall_us=35 near_misses=0 far_misses=1 terrain_miss_us=2'
               ' near_not_requested=0 near_pending=0 near_ready_unconsumed=0'
               ' far_not_requested=0 far_pending=1 far_ready_unconsumed=0')
        states = (' near_not_requested=1 near_pending=1 near_ready_unconsumed=0'
                  ' far_not_requested=0 far_pending=1 far_ready_unconsumed=0')
        discarded = states.replace(' far_pending=1', ' far_pending=0').replace(' ', ' discarded_')
        summary = PRODUCER + states + discarded
        metadata = {}
        parse([row, summary], metadata=metadata)
        self.assertEqual(metadata['gtt_producer']['discarded_near_pending'], 1)
        for bad in (summary.rsplit(' ', 1)[0], summary.replace('discarded_near_pending=1', 'discarded_near_pending=0'),
                    summary.replace('far_pending=1 far_ready_unconsumed=0', 'far_pending=0 far_ready_unconsumed=1'),
                    summary.replace('near_pending=1 near_ready_unconsumed=0', 'near_pending=0 near_ready_unconsumed=1')):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, 'producer'):
                parse([row, bad])

    def test_paint_schema_and_bounds(self):
        row = frame(0, 0, 100) + ' prepared_us=60 presentation=0 done_ns=100000 interpolation_delay_us=0'
        paint = ' paint_wall_us=55 near_misses=1 far_misses=0 terrain_miss_us=25'
        self.assertEqual(parse([row + paint])[0]['paint_wall_us'], 55)
        for bad in (' paint_cpu_us=10', paint.replace('55', '56'), paint.replace('25', '56'),
                    paint.replace('=1', '=0'), paint.replace('=1', '=-1'), paint + ' near_misses=0',
                    paint.replace(' far_misses=0', ''), paint + ' paint_cpu_us=nan'):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse([row + bad])
        with self.assertRaises(ValueError):
            parse([sample(0, 0) + paint])

    def test_strict_thresholds_and_first_frame(self):
        times = [200000, 233333, 266667, 366667, 466668]
        report = analyze(parse(['GTT_PERF terminal-sim count/mean/max'] +
                               [frame(i, t-100, t) for i, t in enumerate(times)]))
        self.assertEqual((report['gaps'], report['over_30hz'], report['over_100ms']), (4, 3, 1))
        self.assertEqual((report['window'], report['over_33ms']), ('retained', 4))
        self.assertEqual([e['gap_us'] for e in report['events']], [33334, 100000, 100001])

    def test_measured_receipts_exclude_crossing_gaps_on_both_clocks(self):
        stamps = [0, 200000000, 233000000, 266333333, 299666667, 1200000000]
        rows = parse([frame(i, t//1000 - 100, t//1000) +
                      f' presentation={i} done_ns={t} interpolation_delay_us=0'
                      for i, t in enumerate(stamps[1:], 1)])
        run = dict(exit_code=0, origin_ns=stamps[1], seconds=1,
                   frames=[[30*i, 30*i+30, t] for i, t in enumerate(stamps)],
                   reads=[[30*i+30, t] for i, t in enumerate(stamps)],
                   metrics=dict(frames=4, frame_bytes=120), gaps_ns=[33000000, 33333333, 33333334])
        report = analyze(rows, run)
        self.assertEqual((report['window'], report['ticks'], report['gaps']), ('measured', 4, 3))
        for prefix in ('', 'pty_'):
            self.assertEqual(report[prefix+'over_33ms'], 2)
            self.assertEqual(report[prefix+'over_30hz'], 1)
            self.assertEqual(report[prefix+'over_100ms'], 0)
        self.assertEqual([e['presentation'] for e in report['events']], [4])
        run['metrics']['frame_bytes'] -= 1
        with self.assertRaisesRegex(ValueError, 'bytes'):
            analyze(rows, run)
        with self.assertRaisesRegex(ValueError, 'cover'):
            analyze(rows[1:], run)

    def test_parallel_work_clipped_and_failures_not_presented(self):
        rows = parse([frame(80, 0, 1000), sample(81, 100),
                      sample(82, 200) + ' publish_us=204 replaced_pending=false',
                      frame(83, 300, 110000, 1100).replace('pending=false', 'pending=true'),
                      sample(84, 109991), frame(85, 120000, 250000).replace('success=true', 'success=false')])
        report = analyze(rows)
        self.assertEqual((report['successful'], report['failed']), (2, 1))
        event, = report['events']
        self.assertEqual(event['intervening_ticks'], 2)
        self.assertEqual(event['frame_us']['queue'], 796)
        self.assertEqual(event['in_gap_us']['queue'], 100)
        self.assertEqual(sum(event['in_gap_us'].values()), event['gap_us'])
        self.assertEqual(event['samples_during_output'], 1)
        self.assertEqual(event['ticks'][0]['tick'], 84)
        self.assertEqual(event['ticks'][0]['overlap_us'], 2)
        self.assertEqual(event['write_total_us'], 7)

    def test_no_output_and_intervening_tick(self):
        rows = parse([frame(0, 0, 100), sample(1, 200), sample(2, 300) +
                      ' publish_us=304 replaced_pending=false render_us=305 done_us=40100 success=true'])
        event, = analyze(rows)['events']
        self.assertNotIn('output', event['frame_us'])
        self.assertEqual([t['published'] for t in event['ticks']], [False, True])
        self.assertEqual(event['in_gap_us']['before_sample'], 200)

    def test_pty_tail_coalesced_and_split_reads(self):
        rows = parse([frame(10, 0, 100), frame(11, 200, 300), frame(12, 400, 105000)])
        run = dict(frames=[[0, 20, 1], [20, 50, 2], [50, 80, 100000002], [80, 110, 100000002]],
                   reads=[[20, 1], [50, 2], [60, 22], [110, 100000002]])
        report = analyze(rows, run)
        a, b = report['events']
        self.assertFalse(a['over_30hz'])
        self.assertEqual(a['pty']['max_read_gap_ns'], 99999980)
        self.assertEqual(b['pty']['gap_ns'], 0)
        self.assertEqual((report['pty_over_30hz'], report['pty_over_100ms']), (1, 0))
        run['frames'][-1][0] += 1
        with self.assertRaises(ValueError):
            analyze(rows, run)

    def test_reject_incomplete_or_reordered_input(self):
        for lines in [[], [sample(0, 0) + ' render_us=10'], [sample(0, 0) + ' tick=1'],
                      [frame(0, 0, 100), frame(1, 20, 200)], [sample(0, 20), sample(1, 10)],
                      [sample(0, 0), sample(2, 10)], [frame(0, 0, 100).replace('true', '1')]]:
            with self.subTest(lines=lines), self.assertRaises(ValueError):
                parse(lines)


if __name__ == '__main__':
    unittest.main()
