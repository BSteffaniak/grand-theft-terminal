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
    from .test_perf_trace import PRODUCER
else:
    import perf_pty as pty
    from perf_jitter import parse_rows
    from test_perf_trace import PRODUCER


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

    def test_disposable_runs(self):
        for independent in (False, True):
            with self.subTest(independent=independent), tempfile.TemporaryDirectory() as root:
                binary = Path(root) / 'fixture'
                binary.write_text(f'#!{sys.executable}\n' + PLAYER)
                binary.chmod(0o700)
                out = Path(root) / 'results'
                args = [sys.executable, pty.__file__, binary, '--out', out, '--seconds', '2', '--repeat', '1']
                if independent:
                    args.append('--independent-reader')
                proc = subprocess.run(args, capture_output=True, timeout=20)
                self.assertEqual(proc.returncode, 0, proc.stderr)
                self.assertEqual(json.loads((out / 'manifest.json').read_text())['independent_reader'], independent)
                run = json.loads((out / '01-A/run.json').read_text())
                self.assertEqual(run['exit_code'], 0)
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
