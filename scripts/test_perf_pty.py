"""Disposable PTY fixtures only: no game, build, or shared benchmark paths."""
import io
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import patch

if __package__:
    from . import perf_pty as pty
    from .perf_jitter import parse_rows
    from .test_perf_trace import PRODUCER, TERRAIN
else:
    import perf_pty as pty
    from perf_jitter import parse_rows
    from test_perf_trace import PRODUCER, TERRAIN


# Output stays small. A periodic repaint lets the strict coverage checks run
# unchanged, including when the resize and a key have the same deadline.
PLAYER = r'''
import os, select, termios, tty
tty.setraw(0)
os.write(1, b'\x1b[?1049h')
while True:
    rows, _ = termios.tcgetwinsize(0)
    os.write(1, f'\x1b[?2026h\x1b[?25l\x1b[{rows};1Htest\x1b[0m\x1b[?2026l'.encode())
    if select.select([0], [], [], .05)[0] and b'\x03' in os.read(0, 128):
        break
os.write(1, b'\x1b[?1049l')
'''


class PtyTests(unittest.TestCase):
    def test_p99_excess_ranks_all_gaps_without_rounding_the_period(self):
        self.assertIsNone(pty.cadence([])['p99_excess_60hz_us'])
        # One outlier out of 100 still counts toward total excess, not p99.
        scores = pty.cadence([0] * 99 + [50 * pty.MS])
        self.assertEqual(scores['p99_excess_60hz_us'], 0)
        self.assertEqual(scores['over_60hz'], 1)
        self.assertGreater(scores['excess_60hz_ms'], 0)
        scores = pty.cadence([16_666_666] * 98 + [16_666_667, 50 * pty.MS])
        self.assertAlmostEqual(scores['p99_excess_60hz_us'], 1 / 3000)
        self.assertEqual(scores['p99_excess_30hz_us'], 0)
        self.assertAlmostEqual(scores['p99_excess_120hz_us'], 16_666.667 - 1e6 / 120)
    def test_idle(self):
        self.assertEqual(list(pty.trace(2, idle=True)), [(2000, '\x03')])
        self.assertIn((1000, 'resize'), list(pty.trace(2)))
        entry = b'\x1b[?1049h'
        frame = b'\x1b[?2026h\x1b[?25l\x1b[40;1Htest\x1b[0m\x1b[?2026l'
        data = entry + frame * 4 + b'\x1b[?1049l'
        reads = [(len(entry) + i * len(frame), t * pty.MS)
                 for i, t in enumerate((0, 33, 133, 1100), 1)]
        result = dict(reads=reads, origin_ns=0, events=[dict(action='\x03')],
                      cpu_pct=0, user_s=0, system_s=0, peak_rss_bytes=0)
        metrics = pty.analyze(data, result, 2, idle=True)
        self.assertNotIn('reader_gaps', result)  # legacy capture without either timing array
        result['read_timing'] = [(t, t) for _, t in reads]
        self.assertEqual(pty.analyze(data, result, 2, idle=True), metrics)
        self.assertNotIn('reader_gaps', result)
        result['reader_timing'] = [(0, 0, 0), (0, 33 * pty.MS, 33 * pty.MS),
                                   (33 * pty.MS, 333 * pty.MS, 100 * pty.MS),
                                   (400 * pty.MS, 1200 * pty.MS, 700 * pty.MS)]
        self.assertEqual(pty.analyze(data, result, 2, idle=True), metrics)
        self.assertEqual(result['reader_gaps'], [dict(gap_index=2, first_byte_ns=967 * pty.MS,
                         drain_ns=0, post_read_ns=200 * pty.MS,
                         select_wait_ns=700 * pty.MS, read_ns=0, other_ns=67 * pty.MS)])
        result['reader_timing'].pop()
        self.assertEqual(pty.analyze(data, result, 2, idle=True), metrics)
        self.assertEqual(result['reader_gaps'], [])
        self.assertEqual(metrics['over_33ms'], 2)
        self.assertEqual(metrics['over_100ms'], 1)
        self.assertEqual(metrics['over_30hz'], 2)
        self.assertFalse(any('resize' in key for key in metrics))
        with self.assertRaisesRegex(RuntimeError, 'no repaint'):
            pty.analyze(data.replace(b'40;', b'39;'), result, 2, idle=True)
        with self.assertRaisesRegex(RuntimeError, 'insufficient frame coverage'):
            pty.analyze(data, result, 3, idle=True)

    def test_trace_stderr(self):
        line = b'GTT_TRACE terminal tick=1 sample_us=0 tick_start_us=1 tick_end_us=2\n'
        reports = b''.join(b'GTT_PERF terminal-' + host + b' count/mean/max bytes=0 dropped=0 skipped=0\n'
                           for host in (b'sim', b'display'))
        stderr = io.BytesIO(reports + line)
        self.assertEqual(len(pty.parse_perf(stderr, trace_enabled=True)), 2)
        self.assertEqual(pty.parse_trace(stderr)[0]['tick'], 1)
        for bad in (b'', line[:-1], line + b'warning\n', line * 2):
            with self.assertRaises(RuntimeError):
                pty.parse_trace(io.BytesIO(bad))
        with self.assertRaises(RuntimeError):
            pty.parse_perf(io.BytesIO(reports + line))

    def test_far_lifecycle_round_trip_and_incomplete_trailers(self):
        tick = 'GTT_TRACE terminal tick=50 sample_us=0 tick_start_us=1 tick_end_us=2'
        ticket = ('GTT_TRACE far ticket=1 x=-2 z=6 side=3 predicted=true admitted=true submit_us=0 '
                  'canceled_us=7 fallback_us=4 fallback_wall_us=2 ready_unconsumed=false')
        summary = 'GTT_TRACE far_summary omitted=0'

        def read(*lines, metadata=None):
            return pty.parse_trace(io.BytesIO(('\n'.join((tick, *lines)) + '\n').encode()), metadata=metadata)

        run = {}
        run['gtt_trace'] = read(ticket, summary, TERRAIN, PRODUCER, metadata=run)
        self.assertEqual(parse_rows(run), read())
        self.assertEqual(run['gtt_far']['tickets'][0]['x'], -2)
        run['gtt_far']['tickets'][0]['side'] = True
        with self.assertRaises(ValueError):
            parse_rows(run)
        for lines in ((ticket,), (ticket, TERRAIN), (ticket, summary), (summary, TERRAIN),
                      (ticket, ticket, summary, TERRAIN), (ticket, summary, TERRAIN, ticket),
                      (ticket, summary.replace('=0', '=1'), TERRAIN)):
            with self.assertRaises(RuntimeError):
                read(*lines)
        for bad in ('side=4', 'ticket=2', 'admitted=false', 'submit_us=6', 'x=2147483648',
                    'ready_unconsumed=true', 'side=true'):
            key = bad.split('=')[0] + '='
            with self.subTest(bad=bad), self.assertRaises(RuntimeError):
                read(' '.join(bad if s.startswith(key) else s for s in ticket.split()), summary, TERRAIN)
        published = TERRAIN.replace('far_canceled=1', 'far_canceled=0').replace('far_started=0', 'far_started=1').replace(
            'far_built=0', 'far_built=1').replace('far_published=0', 'far_published=1')
        late = ticket.replace('canceled_us=7', 'start_us=2 published_us=8')
        self.assertEqual(read(late, summary, published), read())
        with self.assertRaises(RuntimeError):
            read(late.replace('start_us=2', 'start_us=9'), summary, published)

    def test_far_shutdown_allows_counter_lead_but_requires_build_evidence(self):
        tick = 'GTT_TRACE terminal tick=50 sample_us=0 tick_start_us=1 tick_end_us=2'
        prefix = 'GTT_TRACE far ticket=1 x=0 z=6 side=3 predicted=true admitted=true submit_us=0'
        summary = 'GTT_TRACE far_summary omitted=0'
        built = TERRAIN.replace('far_canceled=1', 'far_canceled=0').replace(
            'far_started=0', 'far_started=1').replace('far_built=0', 'far_built=1')
        ready = ' fallback_us=4 fallback_wall_us=2 ready_unconsumed=true'

        def read(events, totals=built):
            text = '\n'.join((tick, prefix + events, summary, totals)) + '\n'
            return pty.parse_trace(io.BytesIO(text.encode()))

        # Counters can advance after the corresponding ticket was sampled.
        read('', TERRAIN)
        read('', built.replace('far_built=1', 'far_built=0'))
        read(' start_us=2', built.replace('far_published=0', 'far_published=1'))
        for event in (' consumed_us=4', ready):
            read(' start_us=4' + event)
            read(' start_us=2 published_us=6' + event, built.replace('far_published=0', 'far_published=1'))
            for invalid in (event, ' start_us=5' + event):
                with self.subTest(invalid=invalid), self.assertRaises(RuntimeError):
                    read(invalid)
            with self.assertRaises(RuntimeError):
                read(' start_us=2' + event, built.replace('far_built=1', 'far_built=0'))
        for stamp in (' start_us=2', ' canceled_us=2', ' start_us=2 published_us=5'):
            with self.subTest(stamp=stamp), self.assertRaises(RuntimeError):
                read(stamp, TERRAIN.replace('far_canceled=1', 'far_canceled=0') if stamp == ' start_us=2' else built)

    def test_terrain_metadata_round_trip(self):
        tick = b'GTT_TRACE terminal tick=50 sample_us=0 tick_start_us=1 tick_end_us=2\n'
        run = {}
        stderr = io.BytesIO(tick + (TERRAIN + '\n' + PRODUCER + '\n').encode())
        run['gtt_trace'] = pty.parse_trace(stderr, metadata=run)
        self.assertEqual(run['gtt_terrain']['near_published'], 3)
        self.assertEqual(parse_rows(run), pty.parse_trace(io.BytesIO(tick)))
        run['gtt_terrain']['workers'] = True
        with self.assertRaises(ValueError):
            parse_rows(run)

    def test_producer_metadata_round_trip(self):
        tick = (b'GTT_TRACE terminal tick=50 sample_us=0 tick_start_us=1 tick_end_us=2 '
                b'publish_us=3 replaced_pending=false discarded=true\n')
        summary = PRODUCER.encode() + b'\n'
        run = {}
        run['gtt_trace'] = pty.parse_trace(io.BytesIO(tick + summary), metadata=run)
        self.assertEqual(run['gtt_producer']['grids'], 2)
        self.assertEqual(parse_rows(run), pty.parse_trace(io.BytesIO(tick)))
        run['gtt_producer']['discarded_grids'] = True
        with self.assertRaises(ValueError):
            parse_rows(run)
        for bad in (summary[:-1], summary * 2, summary.replace(b'producer', b'other'), b'warning\n'):
            with self.assertRaises(RuntimeError):
                pty.parse_trace(io.BytesIO(tick + bad))

    def test_reader_gap_spans_intermediate_read(self):
        ms = pty.MS
        result = dict(reads=[(20, 0), (30, 150 * ms), (40, 300 * ms)],
                      read_timing=[(0, 0), (135 * ms, 140 * ms), (275 * ms, 280 * ms)],
                      reader_timing=[(0, 120 * ms, 0), (125 * ms, 160 * ms, 10 * ms),
                                     (165 * ms, 500 * ms, 110 * ms)],
                      gaps_ns=[0, 300 * ms])
        measured = [(0, 10, 0), (10, 20, 0), (20, 40, 300 * ms)]
        self.assertEqual(list(pty.reader_gaps(result, measured)), [dict(
            gap_index=1, first_byte_ns=150 * ms, drain_ns=150 * ms,
            post_read_ns=130 * ms, select_wait_ns=120 * ms,
            read_ns=30 * ms, other_ns=20 * ms)])

        # Previous receipt already contains a prefix of the arriving frame.
        result['reads'][0] = (21, 0)
        row, = pty.reader_gaps(result, measured)
        self.assertEqual((row['first_byte_ns'], row['drain_ns']), (0, 300 * ms))

    def test_reader_timing_retries_and_cap(self):
        result = dict(reads=[], events=[], reader_timing=[])
        ready = ([42], [], [])
        polls = [ready, ([], [], []), ready, ready, ready, ready]
        chunks = [b'a', BlockingIOError(), b'b', b'c', b'']
        with patch.object(pty, 'MAX_READER_ROWS', 2), \
                patch.object(pty.time, 'monotonic_ns', side_effect=range(100)), \
                patch.object(pty.select, 'select', side_effect=polls), \
                patch.object(pty.os, 'read', side_effect=chunks):
            pty.drain(42, io.BytesIO(), result, 0, [])
        self.assertEqual(result['reads'], [(1, 4), (2, 17), (3, 23)])
        self.assertEqual(result['reader_timing'], [(1, 5, 1), (14, 18, 3)])
        self.assertTrue(result['reader_timing_truncated'])

    def test_capture_storage_preserves_receipts(self):
        chunks = [b'\x00\xff', b'abc', b'']
        for memory in (False, True):
            with self.subTest(memory=memory), tempfile.TemporaryDirectory() as home:
                path = Path(home) / 'pty.bin'
                result = dict(reads=[], events=[], reader_timing=[])
                with pty.raw_capture(path, memory) as raw, \
                        patch.object(pty.time, 'monotonic_ns', side_effect=range(100)), \
                        patch.object(pty.select, 'select', return_value=([42], [], [])), \
                        patch.object(pty.os, 'read', side_effect=chunks):
                    pty.drain(42, raw, result, 0, [], remaining=pty.MAX_CAPTURE_BYTES if memory else None)
                    self.assertEqual(path.exists(), not memory)
                self.assertEqual(path.read_bytes(), b''.join(chunks))
                self.assertEqual(result['reads'], [(2, 4), (5, 10)])
                self.assertEqual(result['read_timing'], [(2, 3), (8, 9)])
                self.assertEqual(result['reader_timing'], [(1, 5, 1), (7, 11, 1)])

    def test_memory_capture_limit_retains_every_read(self):
        fixture = 'import os,time; os.write(1, b"abcdefgh"); time.sleep(30)'
        with tempfile.TemporaryDirectory() as home, patch.object(pty, 'MAX_CAPTURE_BYTES', 5), \
                patch.object(pty, 'ARGS', ['-c', fixture]):
            result = dict(reads=[], events=[])
            with self.assertRaisesRegex(RuntimeError, 'memory-capture reached 5 byte limit'):
                pty.run(sys.executable, home, Path(home), result, [(0, 'w')], pty.ENV, True, memory_capture=True)
            self.assertEqual(result['exit_code'], -signal.SIGKILL)
            self.assertEqual((Path(home) / 'pty.bin').read_bytes(), b'abcde')
            self.assertEqual(result['total_pty_bytes'], 5)
            self.assertEqual(result['reads'][-1][0], 5)
            self.assertEqual(len(result['reads']), len(result['read_timing']))

    def test_memory_capture_failed_run(self):
        with tempfile.TemporaryDirectory() as root:
            binary = Path(root) / 'fixture'
            binary.write_text(f'#!{sys.executable}\nimport os; os.write(1, b"early"); os._exit(7)\n')
            binary.chmod(0o700)
            out = Path(root) / 'results'
            proc = subprocess.run([sys.executable, pty.__file__, binary, '--out', out, '--memory-capture'],
                                  capture_output=True, timeout=10)
            self.assertEqual(proc.returncode, 1, proc.stderr)
            run = json.loads((out / '01-A/run.json').read_text())
            self.assertEqual(run['error'], 'early PTY hangup')
            self.assertEqual((out / '01-A/pty.bin').read_bytes(), b'early')
            self.assertEqual(run['reads'][-1][0], 5)
            self.assertFalse((out / 'medians.json').exists())

    def test_disposable_runs(self):
        for independent, memory in ((False, False), (True, False), (True, True)):
            with self.subTest(independent=independent, memory=memory), tempfile.TemporaryDirectory() as root:
                binary = Path(root) / 'fixture'
                binary.write_text(f'#!{sys.executable}\n' + PLAYER)
                binary.chmod(0o700)
                out = Path(root) / 'results'
                args = [sys.executable, pty.__file__, binary, '--out', out, '--seconds', '2', '--repeat', '1']
                if independent:
                    args.extend(['--independent-reader', '--reader-timing'])
                if memory:
                    args.append('--memory-capture')
                proc = subprocess.run(args, capture_output=True, timeout=20)
                self.assertEqual(proc.returncode, 0, proc.stderr)
                manifest = json.loads((out / 'manifest.json').read_text())
                self.assertEqual(manifest['independent_reader'], independent)
                self.assertEqual(manifest['memory_capture'], memory)
                self.assertEqual('reader_timing' in manifest, independent)
                run = json.loads((out / '01-A/run.json').read_text())
                self.assertEqual('reader_timing' in run, independent)
                self.assertEqual('reader_gaps' in run, independent)
                if independent:
                    for (_, end), (ready, _), (entered, written, wait) in zip(
                            run['reads'], run['read_timing'], run['reader_timing'], strict=True):
                        self.assertLessEqual(entered, ready)
                        self.assertGreaterEqual(wait, ready - entered)
                        self.assertLessEqual(end, written)
                self.assertEqual(run['exit_code'], 0)
                self.assertEqual((out / '01-A/pty.bin').stat().st_size, run['total_pty_bytes'])
                self.assertEqual(run['reads'][-1][0], run['total_pty_bytes'])
                for (_, end), (ready, start) in zip(run['reads'], run['read_timing'], strict=True):
                    self.assertLessEqual(ready, start)
                    self.assertLessEqual(start, end)
                for (ms, action), event in zip(pty.trace(2), run['events'], strict=True):
                    self.assertEqual(event['action'], action)
                    self.assertEqual(event['planned_ns'], run['origin_ns'] + ms * pty.MS)
                    times = [event[k] for k in ('planned_ns', 'wake_ns', 'syscall_start_ns',
                                                'syscall_end_ns', 'sent_ns')]
                    self.assertEqual(times, sorted(times))
                    self.assertLess(times[-1] - times[0], 100 * pty.MS)
                    self.assertEqual(event['wake_late_ns'], times[1] - times[0])
                    self.assertEqual(event['syscall_ns'], times[3] - times[2])
                    if action == 'resize':
                        self.assertEqual(run['resize_started_ns'], event['wake_ns'])
                        self.assertLessEqual(times[3], event['verify_start_ns'])
                        self.assertLessEqual(event['verify_start_ns'], event['verify_end_ns'])
                        self.assertLessEqual(event['verify_end_ns'], times[4])
                self.assertEqual(run['metrics']['frames'] - 1, len(run['gaps_ns']))

    def test_drain_during_resize_and_cancel_on_interrupt(self):
        master, slave = os.openpty()
        self.addCleanup(os.close, master)
        self.addCleanup(os.close, slave)
        drained = threading.Event()

        class Sink(io.BytesIO):
            def write(self, chunk):
                n = super().write(chunk)
                if self.getvalue().endswith(b'during'):
                    drained.set()
                return n

        def resize(fd, size):
            os.write(slave, b'during')
            self.assertTrue(drained.wait(2))
            raise KeyboardInterrupt

        result = dict(reads=[], events=[])
        os.write(slave, pty.END)
        with patch.object(pty.termios, 'tcsetwinsize', resize), self.assertRaises(KeyboardInterrupt):
            pty.capture(master, Sink(), result, time.monotonic_ns(), [(0, 'resize')], True)
        self.assertFalse(any(t.name == 'pty-reader' for t in threading.enumerate()))
        event, = result['events']
        self.assertLessEqual(event['syscall_start_ns'], result['reads'][-1][1])
        self.assertLessEqual(result['reads'][-1][1], event['syscall_end_ns'])

    def test_stalled_child_is_killed_and_reaped(self):
        for independent in (False, True):
            with self.subTest(independent=independent), tempfile.TemporaryDirectory() as home:
                result = dict(reads=[], events=[])
                with patch.object(pty, 'STARTUP_S', .25), patch.object(pty, 'ARGS', ['-c', 'import time; time.sleep(30)']):
                    with self.assertRaisesRegex(RuntimeError, 'timeout waiting for first frame'):
                        pty.run(sys.executable, home, Path(home), result, [(0, 'w')], pty.ENV, independent)
                self.assertEqual(result['exit_code'], -signal.SIGKILL)
                self.assertFalse(any(t.name == 'pty-reader' for t in threading.enumerate()))

    def test_stall_after_input_retains_evidence(self):
        fixture = 'import os,time,tty; tty.setraw(0); os.write(1, %r); time.sleep(30)' % pty.END
        with tempfile.TemporaryDirectory() as home, patch.object(pty, 'EXIT_S', .5), \
                patch.object(pty, 'ARGS', ['-c', fixture]):
            result = dict(reads=[], events=[])
            with self.assertRaisesRegex(RuntimeError, 'timeout waiting for exit|watchdog timeout'):
                pty.run(sys.executable, home, Path(home), result, [(0, 'w')], pty.ENV, True)
            self.assertEqual(result['exit_code'], -signal.SIGKILL)
            self.assertEqual((Path(home) / 'pty.bin').read_bytes(), pty.END)
            self.assertIn('sent_ns', result['events'][0])

    def test_reader_errors_reach_scheduler(self):
        master, slave = os.openpty()
        self.addCleanup(os.close, master)
        self.addCleanup(os.close, slave)
        with patch.object(pty.os, 'read', side_effect=OSError('read failed')):
            os.write(slave, b'x')
            with self.assertRaisesRegex(OSError, 'read failed'):
                pty.capture(master, io.BytesIO(), dict(reads=[], events=[]), time.monotonic_ns(), [(0, 'w')], True)

    def test_input_deadline_includes_wake_and_call(self):
        for delay in (0, 70, 100):
            result = dict(events=[])
            with patch.object(pty.os, 'write', return_value=1), patch.object(
                    pty.time, 'monotonic_ns', side_effect=[delay * pty.MS, 100 * pty.MS, 100 * pty.MS]):
                with self.assertRaisesRegex(RuntimeError, 'input deadline missed'):
                    pty.send_event(42, result, 0, 'w', 0, delay * pty.MS)
            event, = result['events']
            self.assertEqual(event['wake_ns'], delay * pty.MS)
            self.assertEqual(event['syscall_end_ns'] - event['syscall_start_ns'], (100-delay) * pty.MS)


if __name__ == '__main__':
    unittest.main()
