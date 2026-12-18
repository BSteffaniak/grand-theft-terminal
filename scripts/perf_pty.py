#!/usr/bin/env python3
"""Compare existing GTT binaries on a draining POSIX PTY (Python 3.11+).

    python3 scripts/perf_pty.py /path/to/base /path/to/candidate --out /tmp/ab

BMUX wraps each draw in DEC 2026 synchronized output immediately before
flushing. Timestamp receipt of the closing marker, NOT writes, simulation
steps, emulator rendering or physical display. Reader scheduling and PTY
buffering contribute to gaps; coalesced completions share a timestamp.
CPU and peak RSS cover the entire child, including startup and saving.
Run JSON stores monotonic ns relative to launch: reads [end_offset, ns],
frames [start_offset, exclusive_end, ns]. Frame bytes include both markers.
Nearest-rank percentiles and strict >33/>100 ms counts use consecutive
completions inside the measured window, including the resize transition.
A 30 Hz miss is one gap strictly over 1/30 s; excess_30hz_ms sums only
positive overruns. Pre/post exclude the single resize gap from the last
completion before resize sent_ns to the first at or after it. This is
timing attribution, not proof the resize caused a delay.
"""
import argparse
import bisect
import errno
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import select
import signal
import statistics
import sys
import tempfile
import termios
import time

NS = 1_000_000_000
MS = 1_000_000
END = b'\x1b[?2026l'
MARKER = re.compile(rb'\x1b\[\?2026([hl])')
INITIAL = (40, 120)  # rows, columns
RESIZED = (54, 180)
ENV = dict(TERM='xterm-256color', COLORTERM='truecolor', LANG='en_US.UTF-8', TZ='UTC')
ARGS = ['play', '--world', 'world']


def trace(seconds):
    # Plain key taps refresh GTT's six-tick fallback hold. Mirror the same
    # sequence at each size. Schedule against wall time, never frame count.
    half = seconds * 500
    for phase in range(2):
        if phase:
            yield half, 'resize'
        for ms in range(0, half, 100):
            keys = ('w', 'wd', 'r', 'sa')[4 * ms // half]
            if ms == (half // 200) * 100:
                keys += 'v'
            yield phase * half + ms, keys
    yield seconds * 1000, '\x03'


def capture(master, raw, result, start, schedule):
    reads, events = result['reads'], result['events']
    os.set_blocking(master, False)
    tail = b''
    origin = None
    deadline = 60 * NS
    while True:
        now = time.monotonic_ns() - start
        if now >= deadline:
            raise RuntimeError('timeout waiting for ' + ('first frame' if origin is None else 'exit'))
        wake = deadline
        if origin is not None and len(events) < len(schedule):
            ms, action = schedule[len(events)]
            wake = origin + ms * MS
            if now >= wake:
                if action == 'resize':
                    termios.tcsetwinsize(master, RESIZED)
                    if termios.tcgetwinsize(master) != RESIZED:
                        raise RuntimeError('PTY resize failed')
                else:
                    data = action.encode('ascii')
                    if os.write(master, data) != len(data):
                        raise RuntimeError('short PTY input write')
                sent = time.monotonic_ns() - start
                events.append(dict(action=action, planned_ns=wake, sent_ns=sent))
                if sent - wake >= 100 * MS:
                    raise RuntimeError('input deadline missed by >=100 ms')
                continue
        if not select.select([master], [], [], (wake - now) / NS)[0]:
            continue
        try:
            chunk = os.read(master, 65536)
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
        reads.append((raw.tell(), stamp))  # exclusive byte offsets
        if origin is None:
            tail += chunk
            if END in tail:
                origin = result['origin_ns'] = stamp + NS  # one second warmup
                deadline = origin + schedule[-1][0] * MS + 10 * NS
            tail = tail[1 - len(END):]
    if len(events) != len(schedule):
        raise RuntimeError('early PTY hangup')


def run(binary, home, folder, result, schedule):
    env = dict(ENV, HOME=home, TMPDIR=home, XDG_CONFIG_HOME=home + '/config',
               XDG_DATA_HOME=home + '/data', XDG_STATE_HOME=home + '/state',
               XDG_CACHE_HOME=home + '/cache')
    with (folder / 'pty.bin').open('wb') as raw, (folder / 'stderr').open('wb') as err:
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
            try:
                capture(master, raw, result, start, schedule)
            finally:
                # Closing stdout does not guarantee process exit.
                limit = time.monotonic() + 2
                while True:
                    done, status, usage = os.wait4(pid, os.WNOHANG)
                    if done:
                        break
                    if time.monotonic() >= limit:
                        os.kill(pid, signal.SIGKILL)
                        _, status, usage = os.wait4(pid, 0)
                        break
                    time.sleep(.01)
                wall = (time.monotonic_ns() - start) / NS
                cpu = usage.ru_utime + usage.ru_stime
                result.update(exit_code=os.waitstatus_to_exitcode(status), wall_s=wall,
                              user_s=usage.ru_utime, system_s=usage.ru_stime,
                              cpu_pct=100 * cpu / wall,
                              peak_rss_bytes=usage.ru_maxrss * (1 if sys.platform == 'darwin' else 1024),
                              total_pty_bytes=raw.tell())
        finally:
            os.close(master)
            if slave is not None:
                os.close(slave)
    if result['exit_code'] or (folder / 'stderr').stat().st_size:
        raise RuntimeError('nonzero exit or stderr output; inspect run directory')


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


def cadence(gaps):
    # Keep overruns in scaled integer units until the final conversion.
    excess = [30 * gap - NS for gap in gaps if 30 * gap > NS]
    return dict(over_30hz=len(excess), over_30hz_pct=100 * len(excess) / len(gaps),
                excess_30hz_ms=sum(excess) / (30 * MS))


def analyze(data, result, seconds):
    parsed = result['frames'] = list(frames(data, result['reads']))
    if not parsed or b'\x1b[?1049h' not in data[:parsed[0][0]] or b'\x1b[?1049l' not in data[parsed[-1][1]:]:
        raise RuntimeError('missing terminal entry, frames or restoration')
    for a, b, _ in parsed:
        if not data.startswith(b'\x1b[?25l', a + len(END)) or not data.endswith(b'\x1b[0m', a, b - len(END)):
            raise RuntimeError(f'unexpected BMUX frame envelope at byte {a}')
    start = result['origin_ns']
    stop = start + seconds * NS
    resize = next(e['sent_ns'] for e in result['events'] if e['action'] == 'resize')
    measured = [(a, b, t) for a, b, t in parsed if start <= t < stop]
    for lo, hi, size in [(start, resize, INITIAL), (resize, stop, RESIZED)]:
        times = [t for _, _, t in measured if lo <= t < hi]
        if len(set(times)) < 3 or times[0] - lo > NS or hi - times[-1] > NS:
            raise RuntimeError(f'insufficient frame coverage at {size}')
    # Full BMUX repaints explicitly position the cursor at each row.
    for lo, hi, rows in [(0, resize, INITIAL[0]), (resize, stop, RESIZED[0])]:
        last_row = f'\x1b[{rows};1H'.encode()
        if not any(last_row in data[a:b] for a, b, t in parsed if lo <= t < hi):
            raise RuntimeError(f'no repaint through row {rows}')
    times = [t for _, _, t in measured]
    gaps = result['gaps_ns'] = [b - a for a, b in zip(times, times[1:])]
    ordered = sorted(gaps)
    metrics = {f'p{p}_ms': ordered[math.ceil(len(gaps) * p / 100) - 1] / MS
               for p in (50, 95, 99)}
    for budget in (33, 100):
        missed = sum(g > budget * MS for g in gaps)
        metrics[f'over_{budget}ms'] = missed
        metrics[f'over_{budget}ms_pct'] = 100 * missed / len(gaps)
    # Coverage checks ensure each side has at least two internal gaps.
    crossing = bisect.bisect_left(times, resize) - 1
    metrics.update(cadence(gaps), resize_gap_ms=gaps[crossing] / MS)
    for phase, group in [('pre_resize', gaps[:crossing]), ('resize', [gaps[crossing]]),
                         ('post_resize', gaps[crossing + 1:])]:
        metrics.update({f'{phase}_{key}': value for key, value in cadence(group).items()})
    wire = sum(b - a for a, b, _ in measured)
    metrics.update(frames=len(times), fps=len(times) / seconds, max_ms=max(gaps) / MS,
                   coalesced=gaps.count(0), frame_bytes=wire, bytes_per_frame=wire / len(times),
                   bytes_per_s=wire / seconds, cpu_pct=result['cpu_pct'],
                   cpu_s=result['user_s'] + result['system_s'], peak_rss_bytes=result['peak_rss_bytes'])
    return metrics


def save(path, value):
    path.write_text(json.dumps(value, indent=2) + '\n')


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('base', type=Path)
    parser.add_argument('candidate', type=Path, nargs='?', help='omit for a single-binary baseline')
    parser.add_argument('--out', type=Path, required=True, help='new results directory')
    parser.add_argument('--repeat', type=int, default=3, help='runs per binary, alternating AB/BA')
    parser.add_argument('--seconds', type=int, default=8, help='measured seconds per run (minimum 2)')
    args = parser.parse_args()
    if args.repeat < 1 or args.seconds < 2 or args.out.exists():
        parser.error('need positive repeats, >=2 seconds and a new output path')
    binaries = {}
    for label, binary in [('A', args.base), ('B', args.candidate)]:
        if binary is not None:
            if not binary.is_file() or not os.access(binary, os.X_OK):
                parser.error(f'not executable: {binary}')
            binaries[label] = dict(path=str(binary.resolve()), sha256=digest(binary))
    args.out.mkdir(mode=0o700, parents=True)
    schedule = list(trace(args.seconds))
    save(args.out / 'manifest.json', dict(binaries=binaries, argv=ARGS, env=ENV,
         platform=platform.platform(), python=sys.version, harness_sha256=digest(Path(__file__)),
         repeat=args.repeat, seconds=args.seconds, sizes_rows_cols=[INITIAL, RESIZED],
         schedule_ms=schedule, warmup_s=1, started_unix=time.time()))
    runs = {label: [] for label in binaries}
    for i in range(args.repeat):
        for label in (reversed(binaries) if i % 2 else binaries):
            folder = args.out / f'{i + 1:02d}-{label}'
            folder.mkdir()
            result = dict(reads=[], events=[])
            binary = Path(binaries[label]['path'])
            try:
                if digest(binary) != binaries[label]['sha256']:
                    raise RuntimeError('binary changed')
                with tempfile.TemporaryDirectory(prefix='gtt-pty-') as home:
                    run(binary, home, folder, result, schedule)
                if digest(binary) != binaries[label]['sha256']:
                    raise RuntimeError('binary changed during run')
                metrics = analyze((folder / 'pty.bin').read_bytes(), result, args.seconds)
                result['metrics'] = metrics
                runs[label].append(metrics)
                print(folder.name, json.dumps(metrics), flush=True)
            except (OSError, RuntimeError) as exc:
                result['error'] = str(exc)
                print(f'{folder}: FAILED: {exc}', file=sys.stderr)
                return 1
            finally:
                save(folder / 'run.json', result)
    summary = {label: {k: statistics.median(r[k] for r in group) for k in group[0]}
               for label, group in runs.items()}
    if 'B' in summary:
        summary['B_minus_A'] = {k: summary['B'][k] - v for k, v in summary['A'].items()}
    save(args.out / 'medians.json', summary)
    print('Run medians:', json.dumps(summary, indent=2))
    return 0


if __name__ == '__main__':
    sys.exit(main())
