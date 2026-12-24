#!/usr/bin/env python3
"""Compare existing GTT binaries on a draining POSIX PTY (Python 3.11+).

    python3 scripts/perf_pty.py /path/to/base /path/to/candidate --out /tmp/ab
    python3 scripts/perf_pty.py --ensure-drive-backup car.gtt
    python3 scripts/perf_pty.py ./gtt --live-drive --drive-backup car.gtt --out /tmp/live

--ensure-drive-backup is a standalone preflight: verify the pinned SHA-256,
using the locked release export test only if absent. Timing never builds.
Default mixed coverage sends V twice, potentially reaching Photo. --live-drive
keeps rolling through both sizes with throttle/coast cycles and no camera switches.
These are scripted inputs. --live-drive requires the test-exported stationary
car fixture, restored outside the timed child once per fresh home. It enables
trace and requires matching seat-one car and Chase observations throughout
the measured window plus at least one metre of excursion and 0.5 m per two-second bin.
Require at least 125 mm forward (+Z) across multiple receipts in every
500 ms receipt window, including the first and last windows. An intermediate
pose must be at least 25 mm from both endpoints along that axis.
Positions are presented poses, not a reconstruction of every physics step.
Use perf_segments.py on existing run.json files to split by sent V and resize.

BMUX wraps each draw in DEC 2026 synchronized output immediately before
flushing. Timestamp receipt of the closing marker, NOT writes, simulation
steps, emulator rendering or physical display. Reader scheduling and PTY
buffering contribute to gaps; coalesced completions share a timestamp.
CPU, peak RSS and --perf host_* fields cover the entire child, including
warmup. Host delivery and snapshot ages include repeated draws even when a
legacy trace logs only the first per tick. They are not measured-window ages.
Run JSON stores monotonic ns relative to launch: reads [end_offset, ns],
frames [start_offset, exclusive_end, ns]. Frame bytes include both markers.
Nearest-rank percentiles and strict >33/>100 ms counts use consecutive
completions inside the measured window, including the resize transition.
All runs score actual receipts against 30/60/120 Hz, regardless of requested
--present-hz. A miss is one gap strictly over the period; excess_30hz_ms sums only
positive overruns. Pre/post exclude the single resize gap from the last
completion before resize sent_ns to the first at or after it. This is
timing attribution, not proof the resize caused a delay.

--independent-reader keeps draining while the scheduler writes or resizes.
Both modes record event wake_ns (first observed due), syscall_start_ns and
syscall_end_ns (write or set size), then sent_ns (includes resize verification).
The >=100 ms deadline still covers planned_ns through sent_ns. wake_late_ns
and syscall_ns give wake minus planned and call duration respectively. read_timing
pairs [select_ready_ns, read_start_ns] with each reads entry; its stamp is
read completion. These are wall-clock call boundaries, not kernel CPU time.

--memory-capture buffers raw PTY bytes in the reader process and writes
pty.bin after child timing, including on capture errors. Reaching 128 MiB
fails the run; disk streaming is the default. Match manifest.memory_capture
across binaries (absent means false). Changing the capture sink is a reader
experiment, not a game speedup. Neither mode removes PTY backpressure.

--reader-timing adds reader_timing rows [select_entry_ns, raw_write_end_ns,
select_wait_ns] for the first 65536 reads. Entry is for the successful poll;
wait includes all select calls since the previous receipt. reader_gaps splits
measured gaps strictly over 100 ms by zero-based gaps_ns index, through the
last covered receipt. first_byte_ns is the interval from the previous frame's
receipt to the read containing this frame's first byte (zero if shared);
drain_ns covers the remaining time until the closing marker. These divide the
same gap as the reader phases, not additional time. post_read_ns runs from read completion through buffered
write return (not disk durability); other_ns includes scheduling, event handling
and retries outside select. No timing breakdown implies no attribution.
"""
import argparse
import bisect
from contextlib import contextmanager
import errno
import faulthandler
import hashlib
import io
import json
import math
import os
from pathlib import Path
import platform
import re
import select
import signal
import statistics
import subprocess
import sys
import tempfile
import termios
import threading
import time

if __package__:
    from .perf_cadence import MS, NS, RATES, cadence
else:
    from perf_cadence import MS, NS, RATES, cadence

END = b'\x1b[?2026l'
MARKER = re.compile(rb'\x1b\[\?2026([hl])')
INITIAL = (40, 120)  # rows, columns
RESIZED = (54, 180)
ENV = dict(TERM='xterm-256color', COLORTERM='truecolor', LANG='en_US.UTF-8', TZ='UTC')
# Pin the test-only export; never restore a personal save or silently change
# the workload across revisions. Regenerate deliberately on fixture changes.
DRIVE_SHA256 = '4cf840731cf4af3dffee78ef166c42d7bd18fa373eb22e8161daf50ec4b9f445'
ARGS = ['play', '--world', 'world']
STARTUP_S = 60
EXIT_S = 10
REAP_S = 2
MAX_READER_ROWS = 65536
MAX_CAPTURE_BYTES = 128 * 1024 * 1024


def trace(seconds, idle=False, live_drive=False, *, legacy_steering=False):
    if idle:
        yield seconds * 1000, '\x03'
        return
    # Plain key taps refresh GTT's six-tick fallback hold. Mirror the same
    # sequence at each size. Schedule against wall time, never frame count.
    half = seconds * 500
    for phase in range(2):
        if phase:
            yield half, 'resize'
        for ms in range(0, half, 100):
            if live_drive and not legacy_steering:
                # W+S cancels the forward axis. Coast between pulses: full
                # throttle or sustained turns strand the car against scenery.
                keys = 'w' if ms % 1000 < 400 else 'ws'
            elif live_drive:
                keys = ('w', 'wd', 'w', 'wa')[4 * ms // half]
            else:
                keys = ('w', 'wd', 'r', 'sa')[4 * ms // half]
                if ms == (half // 200) * 100:
                    keys += 'v'
            yield phase * half + ms, keys
    yield seconds * 1000, '\x03'


def send_event(master, result, start, action, planned, wake):
    event = dict(action=action, planned_ns=planned, wake_ns=wake, wake_late_ns=wake - planned)
    result['events'].append(event)
    if action == 'resize':
        result['resize_started_ns'] = wake
        call, arg = termios.tcsetwinsize, RESIZED
    else:
        call, arg = os.write, action.encode('ascii')
    event['syscall_start_ns'] = time.monotonic_ns() - start
    try:
        written = call(master, arg)
    finally:
        event['syscall_end_ns'] = time.monotonic_ns() - start
        event['syscall_ns'] = event['syscall_end_ns'] - event['syscall_start_ns']
    if action == 'resize':
        event['verify_start_ns'] = time.monotonic_ns() - start
        try:
            size = termios.tcgetwinsize(master)
        finally:
            event['verify_end_ns'] = time.monotonic_ns() - start
        if size != RESIZED:
            raise RuntimeError('PTY resize failed')
    elif written != len(arg):
        raise RuntimeError('short PTY input write')
    event['sent_ns'] = time.monotonic_ns() - start
    if event['sent_ns'] - planned >= 100 * MS:
        raise RuntimeError('input deadline missed by >=100 ms')


def drain(master, raw, result, start, schedule, ready=None, cancel=None, *, remaining=None):
    reads, events = result['reads'], result['events']
    timing = result['read_timing'] = []
    detail = result.get('reader_timing')
    wait_ns = 0
    sources = [master] if cancel is None else [master, cancel]
    # Never consume a byte we cannot retain, even on the final read.
    read_size = 65536 if remaining is None else min(65536, remaining)
    tail = b''
    origin = None
    deadline = STARTUP_S * NS
    while True:
        now = time.monotonic_ns() - start
        if now >= deadline:
            raise RuntimeError('timeout waiting for ' + ('first frame' if origin is None else 'exit'))
        wake = deadline
        if ready is None and origin is not None and len(events) < len(schedule):
            ms, action = schedule[len(events)]
            wake = origin + ms * MS
            if now >= wake:
                send_event(master, result, start, action, wake, now)
                continue
        if detail is not None:
            entered = time.monotonic_ns() - start
        readable = select.select(sources, [], [], (wake - now) / NS)[0]
        selected = time.monotonic_ns() - start
        if detail is not None:
            wait_ns += selected - entered
        if cancel in readable:
            return
        if not readable:
            continue
        try:
            read_start = time.monotonic_ns() - start
            chunk = os.read(master, read_size)
        except BlockingIOError:
            continue
        except OSError as exc:
            if exc.errno != errno.EIO:  # Linux PTY hangup
                raise
            break
        stamp = time.monotonic_ns() - start
        if not chunk:
            break
        raw.write(chunk)
        if detail is not None:
            written = time.monotonic_ns() - start
            if len(detail) < MAX_READER_ROWS:
                detail.append((entered, written, wait_ns))
                wait_ns = 0
            else:
                result['reader_timing_truncated'] = True
                detail = None
        reads.append((raw.tell(), stamp))  # exclusive byte offsets
        timing.append((selected, read_start))
        if remaining is not None:
            remaining -= len(chunk)
            if remaining <= 0:
                raise RuntimeError(f'--memory-capture reached {raw.tell()} byte limit')
            read_size = min(read_size, remaining)
        if origin is None:
            tail += chunk
            if END in tail:
                origin = result['origin_ns'] = stamp + NS  # one second warmup
                deadline = origin + schedule[-1][0] * MS + EXIT_S * NS
                if ready is not None:
                    ready.set()
            tail = tail[1 - len(END):]


def capture(master, raw, result, start, schedule, independent_reader=False, *, limit=None):
    os.set_blocking(master, False)
    if not independent_reader:
        drain(master, raw, result, start, schedule, remaining=limit)
    else:
        # Only the reader owns raw and reads. Notify the scheduler on first
        # frame AND on exit, including EOF/errors before the first marker.
        ready, finished = threading.Event(), threading.Event()
        errors = []
        cancel, wake_reader = os.pipe()

        def reader():
            try:
                drain(master, raw, result, start, schedule, ready, cancel, remaining=limit)
            except BaseException as exc:
                errors.append(exc)
            finally:
                finished.set()
                ready.set()

        thread = threading.Thread(target=reader, name='pty-reader')
        try:
            thread.start()
            ready.wait()
            if 'origin_ns' in result:
                origin = result['origin_ns']
                deadline = origin + schedule[-1][0] * MS + EXIT_S * NS
                for ms, action in schedule:
                    planned = origin + ms * MS
                    now = time.monotonic_ns() - start
                    while now < planned and not finished.wait((planned - now) / NS):
                        now = time.monotonic_ns() - start
                    if finished.is_set():
                        break
                    if now >= deadline:
                        raise RuntimeError('timeout waiting for exit')
                    send_event(master, result, start, action, planned, now)
            finished.wait()
            if errors:
                raise errors[0]
        finally:
            # A failed input or KeyboardInterrupt must wake select immediately,
            # not wait for the child's exit deadline or race master fd reuse.
            os.close(wake_reader)
            if thread.ident is not None:
                thread.join()
            os.close(cancel)
    if len(result['events']) != len(schedule):
        raise RuntimeError('early PTY hangup')


def watchdog(pid, stopped, result, start, duration_ns):
    # A stalled PTY syscall (notably resize) can't check capture's deadline.
    # The parent joins us before wait4, so the PID cannot be reused here.
    while not stopped.wait(1):
        origin = result.get('origin_ns')
        limit = STARTUP_S * NS if origin is None else origin + duration_ns + EXIT_S * NS
        if time.monotonic_ns() - start >= limit:
            result['watchdog_ns'] = time.monotonic_ns() - start
            os.kill(pid, signal.SIGKILL)
            return


def reap(pid, failed):
    # The caller has already killed a failed capture and closed the PTY.
    for attempt in range(1 if failed else 2):
        if attempt:
            os.kill(pid, signal.SIGKILL)
        limit = time.monotonic() + REAP_S
        while True:
            done, status, usage = os.wait4(pid, os.WNOHANG)
            if done:
                return status, usage
            if time.monotonic() >= limit:
                break
            time.sleep(.01)
    raise RuntimeError('timeout reaping child after SIGKILL')


def parse_perf(stderr, *, trace_enabled=False):
    reports = {}
    for host in ('terminal-sim', 'terminal-display'):
        prefix = f'GTT_PERF {host} count/mean/max'.encode()
        fields = rb'(?: [a-z0-9_]+=[0-9]+(?:/[0-9]+/[0-9]+)?)*'
        line = stderr.readline(4096)
        if not re.fullmatch(prefix + fields + rb' bytes=[0-9]+ dropped=[0-9]+ skipped=[0-9]+\n', line):
            raise RuntimeError(f'missing or invalid {host} telemetry; inspect stderr')
        report = reports[host] = {}
        for field in line.decode().split()[3:]:
            key, value = field.split('=')
            if key in report:
                raise RuntimeError(f'duplicate telemetry field {key}')
            if '/' in value:
                report[key] = dict(zip(('count', 'mean', 'max'), map(int, value.split('/')), strict=True))
            else:
                report[key] = int(value)
    if not trace_enabled and stderr.read(1):
        raise RuntimeError('unexpected stderr after telemetry')
    return reports


def parse_trace(stderr, *, metadata=None):
    if __package__:
        from . import perf_trace
    else:
        import perf_trace

    def lines():
        for line in stderr:
            # perf_trace normally ignores unrelated diagnostics; PTY runs must not.
            if not line.startswith((b'GTT_TRACE terminal ', b'GTT_TRACE terrain ', b'GTT_TRACE producer ',
                                    b'GTT_TRACE far ', b'GTT_TRACE far_summary ')) or not line.endswith(b'\n'):
                raise RuntimeError('unexpected stderr in terminal trace')
            yield line.decode('ascii')

    try:
        return perf_trace.parse(lines(), metadata=metadata)
    except ValueError as exc:
        raise RuntimeError(str(exc)) from exc


@contextmanager
def raw_capture(path, memory_capture):
    if not memory_capture:
        with path.open('wb') as raw:
            yield raw
        return
    with io.BytesIO() as raw:
        try:
            yield raw
        finally:
            # Outside child timing, even on capture errors. Avoid a second copy.
            with raw.getbuffer() as data:
                path.write_bytes(data)


def run(binary, home, folder, result, schedule, env, independent_reader=False, *, memory_capture=False):
    env = dict(env, HOME=home, TMPDIR=home, XDG_CONFIG_HOME=home + '/config',
               XDG_DATA_HOME=home + '/data', XDG_STATE_HOME=home + '/state',
               XDG_CACHE_HOME=home + '/cache')
    with raw_capture(folder / 'pty.bin', memory_capture) as raw, (folder / 'stderr').open('wb') as err:
        master, slave = os.openpty()
        start = time.monotonic_ns()
        try:
            termios.tcsetwinsize(slave, INITIAL)
            pid = os.fork()
            if not pid:
                try:
                    os.close(master)
                    os.login_tty(slave)
                    os.dup2(err.fileno(), 2)
                    os.chdir(home)
                    os.execve(binary, [str(binary), *ARGS], env)
                except BaseException as exc:
                    os.write(2, str(exc).encode())
                    os._exit(127)
            os.close(slave)
            slave = None
            duration_ns = schedule[-1][0] * MS
            # Start watchdogs only after fork. If even killing the child can't
            # unblock a syscall, dump the stalled stack and fail the harness.
            limit = STARTUP_S + 1 + duration_ns / NS + EXIT_S + 2 * REAP_S + 5
            faulthandler.dump_traceback_later(limit, exit=True)
            stopped = threading.Event()
            guard = threading.Thread(target=watchdog, args=(pid, stopped, result, start, duration_ns))
            failed = True
            try:
                guard.start()
                try:
                    capture(master, raw, result, start, schedule, independent_reader,
                            limit=MAX_CAPTURE_BYTES if memory_capture else None)
                    failed = False
                finally:
                    stopped.set()
                    guard.join()
                    if 'watchdog_ns' in result:
                        failed = True
                        raise RuntimeError('PTY watchdog timeout')
            finally:
                # On Darwin an undrained PTY can hold up child exit even
                # after SIGKILL. Release the master *before* waiting.
                if failed:
                    os.kill(pid, signal.SIGKILL)
                os.close(master)
                master = None
                status, usage = reap(pid, failed)
                wall = (time.monotonic_ns() - start) / NS
                cpu = usage.ru_utime + usage.ru_stime
                result.update(exit_code=os.waitstatus_to_exitcode(status), wall_s=wall,
                              user_s=usage.ru_utime, system_s=usage.ru_stime,
                              cpu_pct=100 * cpu / wall,
                              peak_rss_bytes=usage.ru_maxrss * (1 if sys.platform == 'darwin' else 1024),
                              total_pty_bytes=raw.tell())
        finally:
            if master is not None:
                os.close(master)
            if slave is not None:
                os.close(slave)
            faulthandler.cancel_dump_traceback_later()
    if result['exit_code']:
        raise RuntimeError('nonzero exit; inspect run directory')
    with (folder / 'stderr').open('rb') as stderr:
        if 'GTT_PERF' in env:
            result['gtt_perf'] = parse_perf(stderr, trace_enabled='GTT_TRACE' in env)
        if 'GTT_TRACE' in env:
            result['gtt_trace'] = parse_trace(stderr, metadata=result)
        elif 'GTT_PERF' not in env and stderr.read(1):
            raise RuntimeError('stderr output; inspect run directory')


def frames(data, reads):
    # Parse the continuous stream offline. Neither a read nor an ANSI reset
    # delimits a frame; a marker can straddle any number of reads.
    begin = None
    for marker in MARKER.finditer(data):
        if marker[1] == b'h':
            if begin is not None:
                raise RuntimeError('nested synchronized update')
            begin = marker.start()
        else:
            if begin is None or marker.start() == begin + len(END):
                raise RuntimeError('orphan or empty synchronized update')
            end = marker.end()
            stamp = reads[bisect.bisect_left(reads, end, key=lambda read: read[0])][1]
            yield (begin, end, stamp)
            begin = None
    if begin is not None:
        raise RuntimeError('truncated synchronized update')


def reader_gaps(result, measured):
    reads = result['reads']
    detail = result['reader_timing']
    for index, gap in enumerate(result['gaps_ns']):
        if gap <= 100 * MS:
            continue
        # Match by end offset, not timestamp: multiple frames can share a read.
        first, last = (bisect.bisect_left(reads, frame[1], key=lambda r: r[0])
                       for frame in measured[index:index + 2])
        if last >= len(detail):
            break
        post = wait = reading = 0
        for i in range(first, last):
            post += detail[i][1] - reads[i][1]
            wait += detail[i + 1][2]
            reading += reads[i + 1][1] - result['read_timing'][i + 1][1]
        # Read offsets are exclusive. A single read may close the previous
        # frame and already contain the start of the next one.
        begin = bisect.bisect_right(reads, measured[index + 1][0], lo=first,
                                    hi=last + 1, key=lambda r: r[0])
        first_byte = reads[begin][1] - reads[first][1]
        yield dict(gap_index=index, first_byte_ns=first_byte, drain_ns=gap - first_byte,
                   post_read_ns=post, select_wait_ns=wait,
                   read_ns=reading, other_ns=gap - post - wait - reading)


def analyze(data, result, seconds, idle=False):
    parsed = result['frames'] = list(frames(data, result['reads']))
    if not parsed or b'\x1b[?1049h' not in data[:parsed[0][0]] or b'\x1b[?1049l' not in data[parsed[-1][1]:]:
        raise RuntimeError('missing terminal entry, frames or restoration')
    for a, b, _ in parsed:
        if not data.startswith(b'\x1b[?25l', a + len(END)) or not data.endswith(b'\x1b[0m', a, b - len(END)):
            raise RuntimeError(f'unexpected BMUX frame envelope at byte {a}')
    start = result['origin_ns']
    stop = start + seconds * NS
    phases = [(start, stop, INITIAL)]
    if not idle:
        resize = next(e['sent_ns'] for e in result['events'] if e['action'] == 'resize')
        phases = [(start, resize, INITIAL), (resize, stop, RESIZED)]
    measured = [(a, b, t) for a, b, t in parsed if start <= t < stop]
    for lo, hi, size in phases:
        times = [t for _, _, t in measured if lo <= t < hi]
        if len(set(times)) < 3 or times[0] - lo > NS or hi - times[-1] > NS:
            raise RuntimeError(f'insufficient frame coverage at {size}')
        # The initial full repaint may be in warmup.
        rows = size[0]
        repaint_start = 0 if size == INITIAL else lo
        last_row = f'\x1b[{rows};1H'.encode()
        if not any(last_row in data[a:b] for a, b, t in parsed if repaint_start <= t < hi):
            raise RuntimeError(f'no repaint through row {rows}')
    times = [t for _, _, t in measured]
    gaps = result['gaps_ns'] = [b - a for a, b in zip(times, times[1:])]
    if 'reader_timing' in result:
        result['reader_gaps'] = list(reader_gaps(result, measured))
    ordered = sorted(gaps)
    metrics = {f'p{p}_ms': ordered[math.ceil(len(gaps) * p / 100) - 1] / MS
               for p in (50, 95, 99)}
    for budget in (33, 100):
        missed = sum(g > budget * MS for g in gaps)
        metrics[f'over_{budget}ms'] = missed
        metrics[f'over_{budget}ms_pct'] = 100 * missed / len(gaps)
    metrics.update(cadence(gaps))
    if not idle:
        # Coverage checks ensure each side has at least two internal gaps.
        crossing = bisect.bisect_left(times, resize) - 1
        metrics['resize_gap_ms'] = gaps[crossing] / MS
        for phase, group in [('pre_resize', gaps[:crossing]), ('resize', [gaps[crossing]]),
                             ('post_resize', gaps[crossing + 1:])]:
            metrics.update({f'{phase}_{key}': value for key, value in cadence(group).items()})
    wire = sum(b - a for a, b, _ in measured)
    metrics.update(frames=len(times), fps=len(times) / seconds, max_ms=max(gaps) / MS,
                   coalesced=gaps.count(0), frame_bytes=wire, bytes_per_frame=wire / len(times),
                   bytes_per_s=wire / seconds, cpu_pct=result['cpu_pct'],
                   cpu_s=result['user_s'] + result['system_s'], peak_rss_bytes=result['peak_rss_bytes'])
    display = result.get('gtt_perf', {}).get('terminal-display', {})
    for key in ('delivery_us', 'snapshot_age_us'):
        if key in display:
            for stat, value in display[key].items():
                metrics[f'host_{key}_{stat}'] = value
    rows = result.get('gtt_trace', [])
    if any('presentation' in r for r in rows):
        if __package__:
            from . import perf_trace
        else:
            import perf_trace
        draws = [r for r in rows if r.get('success')]
        try:
            perf_trace.pty_events(result, draws, rows[0]['tick'] != 0)
        except ValueError as exc:
            raise RuntimeError(str(exc)) from exc
        # Never report a partial tail as a measured-window statistic.
        delays = sorted(r['interpolation_delay_us'] for r in draws
                        if start <= parsed[r['presentation']][2] < stop)
        if len(delays) == len(measured):
            metrics['interpolated_frames'] = sum(d > 0 for d in delays)
            for p in (50, 95, 99, 100):
                metrics[f'p{p}_interpolation_delay_us'] = delays[(len(delays)*p - 1)//100]
    return metrics


def save(path, value):
    path.write_text(json.dumps(value, indent=2) + '\n')


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def drive_proof(result):
    if __package__:
        from . import perf_jitter
    else:
        import perf_jitter

    # Use the exact same full-capture validation, ordinal match and measured
    # receipt window as jitter attribution, including warmup and tail checks.
    try:
        draws, _, _ = perf_jitter.deliveries(result['gtt_trace'], result)
    except (KeyError, ValueError, StopIteration) as exc:
        raise RuntimeError(f'cannot match drive trace: {exc}') from exc
    return motion_metrics(result, draws)


def motion_metrics(result, draws):
    """Only call with measured, ordinal-matched deliveries (also used by replay)."""
    if result.get('drive_backup_sha256') != DRIVE_SHA256:
        raise RuntimeError('missing or incorrect drive fixture digest')
    if any(r.get('car') != 2 or r.get('chase') is not True for r in draws):
        raise RuntimeError('missing fixture vehicle or Chase view on a measured draw')
    points = [(r['x_mm'], r['z_mm']) for r in draws]
    steps = [math.dist(a, b) for a, b in zip(points, points[1:])]
    excursion = max(math.dist(points[0], p) for p in points)
    if excursion < 1000:
        raise RuntimeError('less than one metre of observed vehicle motion')
    # Use receipt time, never the game's clock. Keep the original path gate.
    if type(result.get('seconds')) is not int or result['seconds'] < 2:
        raise RuntimeError('invalid drive duration')
    duration = result['seconds'] * NS
    elapsed = [result['frames'][r['presentation']][2] - result['origin_ns'] for r in draws]
    bins = max(1, result['seconds']//2)
    paths = [0.] * bins
    for stamp, step in zip(elapsed[1:], steps, strict=True):
        paths[stamp*bins//duration] += step
    if min(paths) < 500:
        raise RuntimeError('insufficient sustained vehicle motion')

    # The fixture faces +Z. Path length alone rewards bouncing off a wall,
    # and a single step across a bin boundary can hide a stationary tail.
    # Count only the last pose per receipt time; never borrow a crossing gap.
    poses = dict(zip(elapsed, (z for _, z in points), strict=True))
    times, forward = list(poses), list(poses.values())
    progress = []
    last_start = duration - 500*MS
    # Membership of [start, start+500ms) changes only one ns after
    # either edge meets a receipt. Include windows spanning receipt stalls.
    starts = {0, last_start}
    for stamp in times:
        if stamp < last_start:
            starts.add(stamp + 1)
        if stamp >= 500*MS:
            starts.add(stamp - 500*MS + 1)
    for start in sorted(starts):
        i = bisect.bisect_left(times, start)
        j = bisect.bisect_left(times, start + 500*MS)
        if (j-i < 3 or forward[j-1] - forward[i] < 125 or not any(
                forward[i] + 25 <= z <= forward[j-1] - 25 for z in forward[i+1:j-1])):
            raise RuntimeError(f'insufficient sustained forward motion at {start/MS:g} ms')
        progress.append(forward[j-1] - forward[i])
    return dict(vehicle_min_bin_m=min(paths)/1000, vehicle_chase_frames=len(draws),
                vehicle_min_half_second_m=min(progress)/1000,
                vehicle_moving_gaps=sum(d > 0 for d in steps),
                vehicle_path_m=sum(steps)/1000, vehicle_excursion_m=excursion/1000,
                vehicle_displacement_m=math.dist(points[0], points[-1])/1000)


def verify_drive(path):
    if path.is_symlink() or not path.is_file() or digest(path) != DRIVE_SHA256:
        raise RuntimeError(f'{path}: expected regular drive fixture with SHA-256 {DRIVE_SHA256}')


def ensure_drive_backup(path):
    if not os.path.lexists(path):
        path.parent.mkdir(parents=True, exist_ok=True)
        # The exporter uses create_new. Publish verified bytes without replacing
        # an existing save, even if another process creates it during export.
        with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
            export = Path(tmp).resolve() / 'drive.gtt'
            subprocess.run(['cargo', 'test', '--release', '--locked', '--bin', 'gtt',
                            'store::tests::export_drive_start', '--', '--ignored', '--exact'],
                           cwd=Path(__file__).resolve().parents[1], check=True,
                           env=dict(os.environ, GTT_DRIVE_OUT=str(export)))
            verify_drive(export)
            os.link(export, path)
    verify_drive(path)


def restore_drive(binary, home, backup, expected):
    if digest(backup) != expected:
        raise RuntimeError('driving backup changed')
    try:
        subprocess.run([binary, 'restore', backup, '--world', 'world'], cwd=home,
                       env=dict(ENV, HOME=home, TMPDIR=home), stdin=subprocess.DEVNULL,
                       timeout=STARTUP_S, check=True)
    except subprocess.SubprocessError as exc:
        raise RuntimeError(f'driving backup restore failed: {exc}') from exc
    if not (Path(home) / 'world/world.sqlite3').is_file() or digest(backup) != expected:
        raise RuntimeError('missing restored world or changed driving backup')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    if len(sys.argv) > 1 and sys.argv[1].split('=', 1)[0] == '--ensure-drive-backup':
        parser.add_argument('--ensure-drive-backup', required=True, type=Path)
        path = parser.parse_args().ensure_drive_backup
        try:
            ensure_drive_backup(path)
        except (OSError, RuntimeError, subprocess.SubprocessError) as exc:
            parser.error(str(exc))
        print(f'{DRIVE_SHA256}  {path}')
        return 0
    parser.add_argument('base', type=Path)
    parser.add_argument('candidate', type=Path, nargs='?', help='omit for a single-binary baseline')
    parser.add_argument('--out', type=Path, required=True, help='new results directory')
    parser.add_argument('--repeat', type=int, default=3, help='runs per binary, alternating AB/BA')
    parser.add_argument('--seconds', type=int, default=8, help='measured seconds per run (minimum 2)')
    parser.add_argument('--perf', '--gtt-perf', action='store_true',
                        help='set GTT_PERF=1 and require both terminal reports (run.json: gtt_perf)')
    parser.add_argument('--independent-reader', action='store_true',
                        help='drain the PTY on a dedicated thread during input and resize')
    parser.add_argument('--memory-capture', action='store_true',
                        help='buffer PTY bytes until child exit, then save pty.bin even on failure; '
                             'fail at 128 MiB (default: stream to disk)')
    parser.add_argument('--reader-timing', action='store_true',
                        help='record select and raw write boundaries and break down >100 ms gaps')
    scenarios = parser.add_mutually_exclusive_group()
    scenarios.add_argument('--idle', action='store_true',
                           help='stay at 40x120, send only Ctrl-C at the end and omit resize metrics')
    scenarios.add_argument('--live-drive', action='store_true',
                           help='continuous driving with throttle/coast and resize, no scripted V')
    parser.add_argument('--drive-backup', type=Path, help='restore a vehicle start for --live-drive')
    parser.add_argument('--trace', '--gtt-trace', action='store_true',
                        help='set GTT_TRACE=1 and require terminal trace records (run.json: gtt_trace, optional whole-run gtt_terrain and gtt_producer)')
    parser.add_argument('--trace-far', action='store_true',
                        help='enable terminal trace and bounded horizon ticket detail (run.json: gtt_far)')
    parser.add_argument('--present-hz', type=int, choices=RATES,
                        help='request GTT_PRESENT_HZ for both binaries (not proof of delivery rate)')
    parser.add_argument('--prepare', action='store_true', help='set GTT_PREPARE=1 for both binaries')
    args = parser.parse_args()
    env = dict(ENV, GTT_PERF='1') if args.perf else ENV
    if args.prepare:
        env = dict(env, GTT_PREPARE='1')
    if args.present_hz:
        env = dict(env, GTT_PRESENT_HZ=str(args.present_hz))
    if args.trace_far:
        env = dict(env, GTT_TRACE_FAR='1')
    if args.trace or args.live_drive or args.trace_far:
        env = dict(env, GTT_TRACE='1')
    if args.repeat < 1 or args.seconds < 2 or args.out.exists():
        parser.error('need positive repeats, >=2 seconds and a new output path')
    if args.live_drive and not args.drive_backup:
        parser.error('--live-drive requires --drive-backup from store::tests::export_drive_start')
    if args.drive_backup and not args.live_drive:
        parser.error('--drive-backup requires --live-drive')
    backup = None
    if args.drive_backup:
        try:
            verify_drive(args.drive_backup)
        except (OSError, RuntimeError) as exc:
            parser.error(f'{exc}; run --ensure-drive-backup PATH separately if missing')
        backup = args.drive_backup.resolve()
    scenario = 'idle' if args.idle else 'live-drive' if args.live_drive else 'mixed'
    workload = dict(scenario=scenario, drive_backup_sha256=DRIVE_SHA256 if backup else None)
    if args.live_drive:
        workload['drive_route'] = 'coast-v1'
    binaries = {}
    for label, binary in [('A', args.base), ('B', args.candidate)]:
        if binary is not None:
            if not binary.is_file() or not os.access(binary, os.X_OK):
                parser.error(f'not executable: {binary}')
            binaries[label] = dict(path=str(binary.resolve()), sha256=digest(binary))
    args.out.mkdir(mode=0o700, parents=True)
    schedule = list(trace(args.seconds, args.idle, args.live_drive))
    save(args.out / 'manifest.json', dict(binaries=binaries, argv=ARGS, env=env,
         platform=platform.platform(), python=sys.version, harness_sha256=digest(Path(__file__)),
         **({'reader_timing': True} if args.reader_timing else {}),
         repeat=args.repeat, seconds=args.seconds, idle=args.idle, **workload,
         sizes_rows_cols=[INITIAL] if args.idle else [INITIAL, RESIZED],
         memory_capture=args.memory_capture,
         independent_reader=args.independent_reader, schedule_ms=schedule, warmup_s=1, started_unix=time.time()))
    runs = {label: [] for label in binaries}
    for i in range(args.repeat):
        for label in (reversed(binaries) if i % 2 else binaries):
            folder = args.out / f'{i + 1:02d}-{label}'
            folder.mkdir()
            result = dict(reads=[], events=[], seconds=args.seconds, present_hz=args.present_hz, **workload)
            if args.reader_timing:
                result['reader_timing'] = []
            binary = Path(binaries[label]['path'])
            try:
                if digest(binary) != binaries[label]['sha256']:
                    raise RuntimeError('binary changed')
                with tempfile.TemporaryDirectory(prefix='gtt-pty-') as home:
                    if backup:
                        restore_drive(binary, home, backup, workload['drive_backup_sha256'])
                    run(binary, home, folder, result, schedule, env, args.independent_reader,
                        memory_capture=args.memory_capture)
                if digest(binary) != binaries[label]['sha256']:
                    raise RuntimeError('binary changed during run')
                metrics = analyze((folder / 'pty.bin').read_bytes(), result, args.seconds, args.idle)
                result['metrics'] = metrics
                if args.live_drive:
                    metrics.update(drive_proof(result))
                runs[label].append(metrics)
                print(folder.name, json.dumps(metrics), flush=True)
            except (OSError, RuntimeError) as exc:
                result['error'] = str(exc)
                print(f'{folder}: FAILED: {exc}', file=sys.stderr)
                return 1
            finally:
                save(folder / 'run.json', result)
    # Optional trace fields can differ across binary versions and tail coverage.
    summary = {label: {k: statistics.median(r[k] for r in group) for k in group[0]
                       if all(k in r for r in group)} for label, group in runs.items()}
    if 'B' in summary:
        summary['B_minus_A'] = {k: summary['B'][k] - v for k, v in summary['A'].items() if k in summary['B']}
    save(args.out / 'medians.json', summary)
    print('Run medians:', json.dumps(summary, indent=2))
    return 0


if __name__ == '__main__':
    sys.exit(main())
