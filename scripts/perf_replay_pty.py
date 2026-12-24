#!/usr/bin/env python3
"""Offline transport diagnostic, not a gameplay or renderer speed measurement.

    python3 scripts/perf_replay_pty.py captures/01-A/run.json --hz 60

Only numeric diagnostics and labels go to stdout, never captured bytes. Replay
all bytes, including setup and restoration. Release each synchronized update
on an absolute grid, not at the original receipt time; send intervening bytes
immediately. Late writes catch up without skipping or reordering frames.

Times are monotonic ns from replay start. first_byte_ns and completion_ns are
master read receipts, not wire times; drain_ns is their difference (zero for
one read). Coalesced completions share a timestamp. Scheduling, Python and
reader overhead remain in this experiment even though the game is absent.
"""
import argparse
from bisect import bisect_left, bisect_right
import errno
import json
import os
from pathlib import Path
import select
import stat
import sys
import termios
import threading
from time import monotonic_ns
import tty

if __package__:
    from . import perf_pty
else:
    import perf_pty

NS = perf_pty.NS
MAX_FRAMES = 65536
MAX_READS = 1_000_000
CHUNK = 65536


def bounded_file(path, limit):
    # Don't open a device as a capture or block on a FIFO.
    if not stat.S_ISREG(path.stat().st_mode):
        raise ValueError('expected regular capture file')
    with path.open('rb') as stream:
        size = os.fstat(stream.fileno()).st_size
        if not 0 < size <= limit:
            raise ValueError('empty or oversized capture file')
        data = stream.read(size + 1)
        if len(data) != size:
            raise ValueError('capture changed during read')
        return data


def load(path):
    folder = path.parent if path.name == 'run.json' else path
    run = json.loads(bounded_file(folder / 'run.json', 64 * 1024 * 1024))
    if not isinstance(run, dict) or 'error' in run or run.get('exit_code', 0) != 0:
        raise ValueError('invalid or failed capture')
    data = bounded_file(folder / 'pty.bin', perf_pty.MAX_CAPTURE_BYTES)
    reads, frames = run.get('reads'), run.get('frames')
    for rows, width, limit in ((reads, 2, MAX_READS), (frames, 3, MAX_FRAMES)):
        if not isinstance(rows, list) or not 0 < len(rows) <= limit or any(
                not isinstance(row, list) or len(row) != width or
                any(type(n) is not int for n in row) for row in rows):
            raise ValueError('invalid or excessive capture rows')
    offset = stamp = 0
    for end, ns in reads:
        if end <= offset or ns < stamp:
            raise ValueError('unordered capture reads')
        offset, stamp = end, ns
    if offset != len(data) or run.get('total_pty_bytes') != len(data):
        raise ValueError('incorrect capture byte count')
    for actual, recorded in zip(perf_pty.frames(data, reads), frames, strict=True):
        if actual != tuple(recorded):
            raise ValueError('capture marker or timestamp mismatch')
    return data, frames


def schedule(frames, size, hz):
    """Yield exclusive write limits, release offsets and optional frame indices."""
    end = due = 0
    for i, (start, stop, _) in enumerate(frames):
        if start > end:
            yield start, due, None
        due = i * NS // hz
        yield stop, due, i
        end = stop
    if end < size:
        yield size, due, None


def receipts(frames, reads):
    # Byte parity makes the verified offsets applicable to the new stream.
    def offset(row):
        return row[0]

    previous = None
    for start, end, _ in frames:
        first = bisect_right(reads, start, key=offset)
        last = bisect_left(reads, end, key=offset)
        begin, done = reads[first][1], reads[last][1]
        yield dict(start=start, end=end, first_byte_ns=begin, completion_ns=done,
                   drain_ns=done - begin, reads=last - first + 1,
                   gap_ns=None if previous is None else done - previous,
                   first_byte_gap_ns=None if previous is None else begin - previous)
        previous = done


def remaining(deadline):
    left = deadline - monotonic_ns()
    if left <= 0:
        raise TimeoutError('private PTY replay timed out')
    return left / NS


def drain(master, data, origin, deadline, stop):
    reads = []
    pos = 0
    while pos < len(data) and not stop.is_set():
        if not select.select([master], [], [], min(.05, remaining(deadline)))[0]:
            continue
        try:
            chunk = os.read(master, CHUNK)
            stamp = monotonic_ns() - origin
        except BlockingIOError:
            continue
        except OSError as exc:
            if exc.errno != errno.EIO:
                raise
            chunk = b''  # Linux slave close; BSD may instead return EOF.
        if not chunk:
            raise RuntimeError('private PTY closed before complete receipt')
        if not data.startswith(chunk, pos):
            raise RuntimeError('private PTY byte mismatch')
        pos += len(chunk)
        reads.append((pos, stamp))
        if len(reads) > MAX_READS:
            raise RuntimeError('too many replay reads')
    return reads


def replay(path, hz=30, timeout=120):
    if hz not in perf_pty.RATES or not 0 < timeout <= 600:
        raise ValueError('invalid replay rate or timeout')
    data, frames = load(path)
    view = memoryview(data)
    writes, reads, errors = [], [], []
    stop = threading.Event()

    def reader():
        try:
            reads.extend(drain(master, data, origin, deadline, stop))
        except BaseException as exc:
            errors.append(exc)
            stop.set()

    master, slave = os.openpty()
    try:
        tty.setraw(slave, termios.TCSANOW)
        os.set_blocking(master, False)
        os.set_blocking(slave, False)
        thread = threading.Thread(target=reader)
        origin = monotonic_ns()
        deadline = origin + int(timeout * NS)
        thread.start()
        try:
            pos = 0
            for end, due, index in schedule(frames, len(data), hz):
                while monotonic_ns() < origin + due:
                    delay = max(0, origin + due - monotonic_ns()) / NS
                    if stop.wait(min(delay, remaining(deadline))):
                        raise errors[0]
                start = monotonic_ns() - origin
                while pos < end:
                    if stop.is_set():
                        raise errors[0]
                    if not select.select([], [slave], [], min(.05, remaining(deadline)))[1]:
                        continue
                    try:
                        n = os.write(slave, view[pos:min(end, pos + CHUNK)])
                    except BlockingIOError:
                        continue
                    if not n:
                        raise RuntimeError('private PTY write made no progress')
                    pos += n
                if index is not None:
                    done = monotonic_ns() - origin
                    writes.append(dict(due_ns=due, write_start_ns=start, write_done_ns=done,
                                       lateness_ns=start - due, write_ns=done - start))
            # Keep the slave open until the last byte is drained: closing it
            # immediately after write can discard buffered output on BSD.
            thread.join(remaining(deadline))
            if thread.is_alive():
                raise TimeoutError('private PTY drain timed out')
            if errors:
                raise errors[0]
        finally:
            stop.set()
            thread.join()  # nonblocking reads, cancellation checked every 50 ms
    finally:
        try:
            os.close(slave)
        finally:
            os.close(master)
    if not reads or reads[-1][0] != pos or pos != len(data):
        raise RuntimeError('incomplete private PTY replay')
    return dict(diagnostic='private-pty-only', hz=hz, total_pty_bytes=pos,
                received_bytes=reads[-1][0], read_count=len(reads),
                frames=[w | r for w, r in zip(writes, receipts(frames, reads), strict=True)])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('capture', type=Path)
    parser.add_argument('--hz', type=int, choices=perf_pty.RATES, default=30)
    parser.add_argument('--timeout', type=float, default=120, help='replay seconds (max 600)')
    args = parser.parse_args()
    try:
        result = replay(args.capture, args.hz, args.timeout)
    except (OSError, RuntimeError, ValueError, OverflowError) as exc:
        parser.error(str(exc))
    json.dump(result, sys.stdout)
    print()


if __name__ == '__main__':
    main()
