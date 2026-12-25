"""Synthetic private PTY unit tests only. No game or benchmark captures."""
import errno
import json
import os
from pathlib import Path
import tempfile
import threading
import unittest
from unittest.mock import patch

if __package__:
    from . import perf_replay_pty as replay
else:
    import perf_replay_pty as replay


FRAME = b'\x1b[?2026h\x00\r\n\xffsecret\x1b[?2026l'


class ReplayTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)
        self.path = self.folder / 'run.json'
        self.raw = self.folder / 'pty.bin'
        self.capture(b'pre' + FRAME + b'gap' + FRAME + b'post')

    def capture(self, data):
        self.raw.write_bytes(data)
        reads = [[4, 1], [len(data), 2]]
        self.run = dict(reads=reads, total_pty_bytes=len(data),
                        frames=[list(f) for f in replay.perf_pty.frames(data, reads)])
        self.path.write_text(json.dumps(self.run))

    def test_truncated_before_open(self):
        with patch.object(os, 'openpty') as opened:
            self.raw.write_bytes(self.raw.read_bytes()[:-1])
            with self.assertRaisesRegex(ValueError, 'byte count'):
                replay.replay(self.path)
            # Even consistent byte counts cannot hide an unfinished update.
            data = FRAME + FRAME[:-1]
            self.raw.write_bytes(data)
            self.run.update(total_pty_bytes=len(data), reads=[[len(data), 2]],
                            frames=[[0, len(FRAME), 2]])
            self.path.write_text(json.dumps(self.run))
            with self.assertRaisesRegex(RuntimeError, 'truncated'):
                replay.replay(self.folder)
            opened.assert_not_called()

    def test_invalid_metadata(self):
        for change in (dict(error='failed'), dict(frames=[]), dict(reads=[[5, 1], [5, 2]]),
                       dict(frames=[[3, 3 + len(FRAME), 1], self.run['frames'][1]]),
                       dict(frames=self.run['frames'][1:])):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.path.write_text(json.dumps(self.run | change))
                replay.load(self.path)

    def test_split_and_coalesced(self):
        frames = self.run['frames']
        reads = [(3, 1), (frames[0][1] - 1, 4), (self.raw.stat().st_size, 9)]
        a, b = replay.receipts(frames, reads)
        self.assertEqual((a['first_byte_ns'], a['completion_ns'], a['drain_ns']), (4, 9, 5))
        self.assertEqual((b['gap_ns'], b['drain_ns'], b['first_byte_gap_ns']), (0, 0, 0))

    def test_grid_preserves_order_without_accumulating_roundoff(self):
        data = FRAME * 4
        self.capture(data)
        plan = list(replay.schedule(self.run['frames'], len(data), 30))
        self.assertEqual(plan, [((i + 1) * len(FRAME), due, i)
                                for i, due in enumerate([0, 33333333, 66666666, 100000000])])

    def test_raw_round_trip_short_writes_and_cleanup(self):
        data = b'pre' + FRAME + b'gap' + FRAME.replace(b'secret', b'x' * 131072) + b'post'
        self.capture(data)
        opened = []
        sent = bytearray()
        openpty, write = os.openpty, os.write

        def private():
            opened.extend(openpty())
            return opened

        def short(fd, chunk):
            self.assertEqual(fd, opened[1])
            n = write(fd, chunk[:1024])
            sent.extend(chunk[:n])
            return n

        with patch.object(os, 'openpty', private), patch.object(os, 'write', short):
            report = replay.replay(self.folder, hz=120, timeout=5)
        self.assertEqual(sent, data)
        self.assertEqual(report['received_bytes'], len(data))
        self.assertNotIn('secret', json.dumps(report))
        a, b = report['frames']
        self.assertGreaterEqual(b['write_start_ns'], b['due_ns'])
        self.assertEqual(b['gap_ns'], b['first_byte_gap_ns'] + b['drain_ns'])
        self.assert_closed(opened)

    def test_chunk_bounds_before_open(self):
        with patch.object(os, 'openpty') as opened:
            for cap in (0, -1, True, 1.5, replay.CHUNK + 1):
                with self.subTest(cap=cap), self.assertRaisesRegex(ValueError, 'write chunk'):
                    replay.replay(self.path, write_chunk=cap)
            opened.assert_not_called()

    def test_chunk_preserves_stream_and_frame_grid(self):
        write = os.write
        for cap in (None, replay.CHUNK, 2):
            sent = bytearray()

            def record(fd, chunk):
                self.assertLessEqual(len(chunk), cap or replay.CHUNK)
                n = write(fd, chunk)
                sent.extend(chunk[:n])
                return n

            with self.subTest(cap=cap), patch.object(os, 'write', record):
                report = replay.replay(self.path, hz=120, write_chunk=cap)
                self.assertEqual(sent, self.raw.read_bytes())
                self.assertNotIn('secret', json.dumps(report))
                self.assertEqual(report.get('write_chunk'), cap)
                for i, frame in enumerate(report['frames']):
                    self.assertEqual(frame['due_ns'], i * replay.NS // 120)
                    self.assertGreaterEqual(frame['lateness_ns'], 0)
                    if cap is None:
                        self.assertNotIn('write_chunk', report)
                        self.assertNotIn('syscall_ns', frame)
                    else:
                        self.assertGreaterEqual(frame['write_calls'] * cap, len(FRAME))

    def test_writer_accounting_includes_retries(self):
        self.capture(FRAME)
        select, write = replay.select.select, os.write
        now = attempts = waits = 0

        def ready(readers, writers, errors, timeout):
            nonlocal now, waits
            if writers:
                waits += 1
                now += 5
                if waits == 1:
                    return [], [], []
            return select(readers, writers, errors, timeout)

        def retry(fd, chunk):
            nonlocal now, attempts
            attempts += 1
            now += (3, 17, 4)[attempts - 1]
            if attempts == 1:
                raise BlockingIOError()
            return write(fd, chunk[:1] if attempts == 2 else chunk)

        with patch.object(replay, 'monotonic_ns', lambda: now), \
                patch.object(replay.select, 'select', ready), patch.object(os, 'write', retry):
            frame, = replay.replay(self.path, write_chunk=replay.CHUNK)['frames']
        self.assertEqual((frame['select_calls'], frame['select_ns'], frame['max_select_ns']), (4, 20, 5))
        self.assertEqual((frame['write_calls'], frame['syscall_ns'], frame['max_syscall_ns']), (3, 24, 17))
        self.assertEqual((frame['would_block'], frame['short_writes']), (1, 1))
        self.assertEqual((frame['write_ns'], frame['outside_ns']), (44, 0))

    def assert_closed(self, opened):
        for fd in opened:
            with self.assertRaises(OSError) as error:
                os.fstat(fd)
            self.assertEqual(error.exception.errno, errno.EBADF)

    def test_timeout_cleanup(self):
        pair = os.openpty()
        with patch.object(os, 'openpty', return_value=pair), self.assertRaises(TimeoutError):
            replay.replay(self.path, timeout=1e-12)
        self.assert_closed(pair)

    def test_reader_failure_propagates_and_closes_pair(self):
        pair = os.openpty()
        with patch.object(os, 'openpty', return_value=pair), \
                patch.object(replay, 'drain', side_effect=RuntimeError('early close')), \
                self.assertRaisesRegex(RuntimeError, 'early close'):
            replay.replay(self.path)
        self.assert_closed(pair)

    def test_reader_close_and_corruption(self):
        for result in (b'', OSError(errno.EIO, 'closed'), b'bad'):
            with self.subTest(result=result), patch.object(replay.select, 'select', return_value=([1], [], [])), \
                    patch.object(os, 'read', side_effect=[result]), self.assertRaises(RuntimeError):
                now = replay.monotonic_ns()
                replay.drain(1, FRAME, now, now + replay.NS, threading.Event())
