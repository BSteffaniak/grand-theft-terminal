#!/usr/bin/env python3
"""Explain terminal completion gaps in one GTT_TRACE=1 stderr capture.

    python3 scripts/perf_trace.py stderr [--pty run.json] > gaps.json

Uses the measured receipt window when provided, otherwise the retained trace
including warmup. Thresholds are strict, applied to
integer timestamps. Each event ends at a successful done_us. Stages describe
that frame, not a sum: simulation and queue wait can overlap the preceding
presentation. in_gap_us clips those stages at the previous completion. Tick
work across ALL samples is reported separately. Render ends at first output;
output includes encoding between writes. Write/flush totals are wall time,
not CPU time. Progress on the simulation thread during output and long PTY
read intervals are clues to blocking/descheduling, not proof of either.

Optional perf_pty.py run.json: match synchronized frames by order and byte
count, not absolute timestamps (different clock origins). PTY gaps use marker
receipt, not display time. Reads can coalesce; only intervals between reads
of the same frame enter max_read_gap_ns. No terminal payloads are needed.
Events include gaps over 1/30 s on either clock. Separate >33 ms counts
also include gaps below that threshold; >100 ms is strict as well.
Repeated ticks must carry identical simulation/publication data and distinct,
ordered presentations. A legacy trace with one display per tick cannot restore
unlogged deliveries: do not pair an unmatched marker stream by tick or time.
Tick intervals may overlap rendering; they are not additional gap components.
Optional paint_wall_us and macOS paint_cpu_us measure just the snapshot paint
callback on its own thread, not encoding, output or worker CPU. near_misses
and far_misses count synchronous tile and horizon-side builds; terrain_miss_us
is their combined wall time within paint. Optional near_* and far_* counts
partition those misses at fallback: not_requested means no live request
(including rejected or cancelled work), pending means queued or in flight,
and ready_unconsumed means published but not taken when sampled after the
fallback decision. These are whole-display observations,
not additional stages or proof that a thread was descheduled.

Optional gtt_terrain is also whole-run, not per receipt. Near/far service
sums include warmup and evicted ticks; unfinished jobs are not drained.
Optional gtt_far retains bounded ticket observations on the terminal clock,
not extra presentations. Publication can be observed after consumption.

Optional gtt_producer totals cover the WHOLE prepared run, including startup
and evicted ticks, not the receipt window. prepare_wall_us includes paint;
discarded_* is the subset never submitted to terminal output (failed output
is an attempt). Neither counts a rejected reservation or zero-size skip.
"""
import argparse
import bisect
import json
from pathlib import Path
import sys


SAMPLE = ('tick', 'sample_us', 'tick_start_us', 'tick_end_us')
PUBLISH = ('publish_us', 'replaced_pending')
DISPLAY = ('render_us', 'done_us', 'success')
OUTPUT = ('output_start_us', 'output_end_us', 'write_total_us', 'flush_total_us', 'bytes')
PRESENT = ('presentation', 'interpolation_delay_us', 'done_ns')
SLOT = ('slot_deadline_us', 'slot_wake_us', 'slot_rebased')
PAINT = ('paint_wall_us', 'near_misses', 'far_misses', 'terrain_miss_us')
STATES = ('not_requested', 'pending', 'ready_unconsumed')
READINESS = tuple(f'{kind}_{state}' for kind in ('near', 'far') for state in STATES)
CPU = ('paint_cpu_us',)
MOTION = ('car', 'x_mm', 'z_mm', 'chase')
BOOL = {'success', 'replaced_pending', 'chase'}
FIELDS = (set(SAMPLE), set(SAMPLE + PUBLISH), set(SAMPLE + PUBLISH + DISPLAY),
          set(SAMPLE + PUBLISH + DISPLAY + OUTPUT), set(SAMPLE + PUBLISH + DISPLAY + PRESENT),
          set(SAMPLE + PUBLISH + DISPLAY + OUTPUT + PRESENT),
          set(SAMPLE + PUBLISH + DISPLAY + PRESENT + MOTION),
          set(SAMPLE + PUBLISH + DISPLAY + OUTPUT + PRESENT + MOTION))
# Keep the most inclusive schema last: perf_jitter also uses it for JSON keys.
FIELDS += tuple(fields | {'prepared_us'} for fields in FIELDS if 'presentation' in fields)
FIELDS += tuple(fields.union(extra) for fields in FIELDS if 'presentation' in fields
                for extra in (PAINT, PAINT + CPU, PAINT + READINESS, PAINT + READINESS + CPU))

FIELDS += tuple(fields.union(SLOT) for fields in FIELDS if 'presentation' in fields)

WORK = ('grids', 'prepare_wall_us') + PAINT


def valid_readiness(row):
    # Schema checks guarantee the group is either absent or complete.
    return READINESS[0] not in row or all(
        sum(row[f'{kind}_{state}'] for state in STATES) == row[f'{kind}_misses']
        for kind in ('near', 'far'))


def validate_producer(work, rows):
    error = ValueError('invalid GTT_TRACE producer totals')
    if not isinstance(work, dict) or any(type(v) is not int or v < 0 for v in work.values()):
        raise error
    keys = WORK + CPU if 'paint_cpu_us' in work else WORK
    if READINESS[0] in work:
        keys += READINESS
    if work.keys() != {prefix + k for prefix in ('', 'discarded_') for k in keys}:
        raise error
    for prefix in ('', 'discarded_'):
        part = {k: work[prefix + k] for k in keys}
        if (not valid_readiness(part) or any(part[k] > work[k] for k in keys)
                or not part['terrain_miss_us'] <= part['paint_wall_us'] <= part['prepare_wall_us']
                or (part['terrain_miss_us'] and not (part['near_misses'] or part['far_misses']))
                or (not part['grids'] and any(part.values()))):
            raise error
    attempted = {k: work[k] - work['discarded_' + k] for k in keys}
    attempts = attempted['grids']
    if not attempts and any(attempted.values()):
        raise error
    # Rust floors total and discarded durations separately. Their difference
    # can exceed floor(attempted) by one, never fall below it.
    carry = int(work['discarded_grids'] > 0)
    miss_carry = int(work['discarded_near_misses'] + work['discarded_far_misses'] > 0)
    if (attempted['paint_wall_us'] > attempted['prepare_wall_us'] + carry
            or attempted['terrain_miss_us'] > min(attempted['paint_wall_us'],
                                                  attempted['prepare_wall_us']) + miss_carry
            or (attempted['terrain_miss_us'] and not (attempted['near_misses'] or attempted['far_misses']))):
        raise error

    # Failed output is an attempt too. A retained suffix keeps launch ordinals.
    retained = [r for r in rows if 'render_us' in r]
    if not retained:
        if rows[0]['tick'] == 0 and attempts:
            raise error
        return
    if any('prepared_us' not in r for r in retained) or attempts != retained[-1]['presentation'] + 1:
        raise error

    # Preparation is a difference of floored endpoints, so each interval
    # can lose or gain a fraction of a microsecond. Paint is a lower bound.
    spans = [r['prepared_us'] - r['render_us'] for r in retained]
    minimum = sum(max(span - 1, r.get('paint_wall_us', 0)) for span, r in zip(spans, retained))
    if (attempted['prepare_wall_us'] < minimum or
            (len(retained) == attempts and attempted['prepare_wall_us'] > sum(spans) + attempts - 1 + carry)):
        raise error

    # Optional counters may be missing. Only a complete set gives an upper
    # bound: n separately floored durations can hide up to n-1 whole us.
    for key in PAINT + READINESS + CPU:
        if key not in attempted:
            continue
        values = [r[key] for r in retained if key in r]
        total = sum(values)
        if total > attempted[key]:
            raise error
        if len(values) == attempts:
            slack = 0
            if key == 'terrain_miss_us':
                builds = sum(bool(r['near_misses'] or r['far_misses']) for r in retained)
                slack = max(0, builds - 1) + miss_carry
            elif key.endswith('_us'):
                slack = attempts - 1 + carry
            if attempted[key] > total + slack:
                raise error


SERVICE = ('submitted', 'rejected', 'canceled', 'started', 'start_delay_us', 'built', 'build_us', 'published')


def validate_terrain(work):
    error = ValueError('invalid GTT_TRACE terrain totals')
    fields = {'workers'} | {f'{kind}_{name}' for kind in ('near', 'far') for name in SERVICE}
    if (not isinstance(work, dict) or work.keys() != fields
            or any(type(v) is not int or not 0 <= v < 2**64 for v in work.values())
            or work['workers'] > 4 or (not work['workers'] and any(work.values()))):
        raise error
    for kind in ('near', 'far'):
        submitted, _, canceled, started, delay, built, duration, published = (
            work[f'{kind}_{name}'] for name in SERVICE)
        if (not published <= built <= started <= submitted - canceled
                or (delay and not started) or (duration and not built)):
            raise error


FAR_LIMIT = 1024
FAR_BASE = {'ticket', 'x', 'z', 'side', 'predicted', 'admitted', 'submit_us'}
FAR_STAMPS = {'start_us', 'published_us', 'canceled_us', 'consumed_us'}
FAR_FALLBACK = {'fallback_us', 'fallback_wall_us', 'ready_unconsumed'}
FAR_BOOL = {'predicted', 'admitted', 'ready_unconsumed'}


def validate_far(log, terrain):
    error = ValueError('invalid GTT_TRACE far lifecycle')
    if (not isinstance(log, dict) or log.keys() != {'tickets', 'omitted'} or terrain is None
            or not isinstance(log['tickets'], list) or type(log['omitted']) is not int):
        raise error
    tickets = log['tickets']
    total = terrain['far_submitted'] + terrain['far_rejected']
    if len(tickets) != min(total, FAR_LIMIT) or log['omitted'] != total - len(tickets):
        raise error
    for number, row in enumerate(tickets, 1):
        if (not isinstance(row, dict) or not FAR_BASE <= row.keys() <= FAR_BASE | FAR_STAMPS | FAR_FALLBACK
                or row.keys() & FAR_FALLBACK not in (set(), FAR_FALLBACK)):
            raise error
        for key, value in row.items():
            if key in FAR_BOOL:
                if type(value) is not bool:
                    raise error
            elif type(value) is not int or not (
                    -(2**31) <= value < 2**31 if key in ('x', 'z') else 0 <= value < 2**64):
                raise error
        if (row['ticket'] != number or row['side'] > 3
                or (not row['admitted'] and row.keys() != FAR_BASE)
                or any(row[k] < row['submit_us'] for k in row.keys() & (FAR_STAMPS | {'fallback_us'}))
                or ('canceled_us' in row and ('start_us' in row or row.get('ready_unconsumed')))
                or ('consumed_us' in row and 'fallback_us' in row)):
            raise error
        if row.get('ready_unconsumed') and ('start_us' not in row or row['start_us'] > row['fallback_us']):
            raise error
        for key in ('published_us', 'consumed_us'):
            if key in row and ('start_us' not in row or row[key] < row['start_us']):
                raise error
    # The slot can be read before the worker records publication. Each such
    # observation still proves a build; count distinct tickets, not events.
    built = sum('published_us' in row or 'consumed_us' in row or row.get('ready_unconsumed', False)
                for row in tickets)
    if built > terrain['far_built']:
        raise error
    admitted = sum(row['admitted'] for row in tickets)
    if admitted > terrain['far_submitted'] or len(tickets) - admitted > terrain['far_rejected']:
        raise error
    for stamp, counter in [('start_us', 'started'), ('published_us', 'published'), ('canceled_us', 'canceled')]:
        if sum(stamp in row for row in tickets) > terrain['far_' + counter]:
            raise error


def parse(lines, *, metadata=None):
    rows = []
    terrain = None
    tickets = []
    far = None
    producer = None
    last_done = 0
    last_display = None
    for number, line in enumerate(lines, 1):
        tokens = line.split()
        if tokens[:1] != ['GTT_TRACE']:
            continue
        error = ValueError(f'invalid or out-of-order terminal trace at line {number}')
        # Optional trailers: ticket prefix + summary, terrain, prepared work.
        if tickets and far is None and tokens[1:2] not in (['far'], ['far_summary']):
            raise error
        if far is not None and terrain is None and tokens[1:2] != ['terrain']:
            raise error
        if producer is not None or (terrain is not None and tokens[1:2] != ['producer']):
            raise error
        if tokens[1:2] in (['terrain'], ['producer'], ['far_summary']):
            totals = {}
            for token in tokens[2:]:
                key, _, value = token.partition('=')
                if key in totals or not value.isascii() or not value.isdecimal():
                    raise error
                totals[key] = int(value)
            if tokens[1] == 'far_summary':
                if totals.keys() != {'omitted'}:
                    raise error
                far = dict(totals, tickets=tickets)
            elif tokens[1] == 'terrain':
                validate_terrain(totals)
                terrain = totals
            else:
                producer = totals
            continue
        ticket = tokens[1:2] == ['far']
        if ticket and len(tickets) >= FAR_LIMIT:
            raise error
        if not ticket and tokens[:2] != ['GTT_TRACE', 'terminal']:
            raise error
        row = {}
        for token in tokens[2:]:
            key, _, value = token.partition('=')
            if key in row:
                raise error
            if key == 'discarded' and value == 'true':
                row[key] = True
            elif key in (FAR_BOOL if ticket else BOOL) and value in ('true', 'false'):
                row[key] = value == 'true'
            elif key in (('x', 'z') if ticket else ('x_mm', 'z_mm')) and value.isascii() and value.removeprefix('-').isdecimal():
                row[key] = int(value)
                if not -(2**31) <= row[key] < 2**31:
                    raise error
            elif (ticket or key in FIELDS[-1] - BOOL) and value.isascii() and value.isdecimal():
                row[key] = int(value)
            else:
                raise error
        if ticket:
            tickets.append(row)
            continue
        if row.keys() not in FIELDS and row.keys() != set(SAMPLE + PUBLISH + ('discarded',)):
            raise error
        times = [row[k] for k in ('sample_us', 'tick_start_us', 'tick_end_us', 'publish_us',
                                  'render_us', 'prepared_us', 'output_start_us', 'output_end_us', 'done_us') if k in row]
        if times != sorted(times):
            raise error
        # The slot may be scheduled before publication. The mailbox waits
        # for the deadline and, when needed, the new snapshot before returning.
        if 'slot_wake_us' in row:
            earliest = max(row['slot_deadline_us'], row['publish_us'])
            if row['slot_rebased'] not in (0, 1) or not earliest <= row['slot_wake_us'] <= row['render_us']:
                raise error
        if 'paint_wall_us' in row:
            end = row.get('prepared_us', row.get('output_start_us', row['done_us']))
            if (not valid_readiness(row) or row['paint_wall_us'] > end - row['render_us']
                    or row['terrain_miss_us'] > row['paint_wall_us']
                    or (row['terrain_miss_us'] and not (row['near_misses'] or row['far_misses']))):
                raise error
        if rows:
            prev = rows[-1]
            if row['tick'] == prev['tick']:
                if (not prev.get('success') or 'render_us' not in row or row == prev
                        or any(row[k] != prev[k] for k in SAMPLE + PUBLISH)):
                    raise error
            elif (row['tick'] != prev['tick'] + 1
                  or row['sample_us'] < prev.get('publish_us', prev['tick_end_us'])):
                raise error
        if 'render_us' in row:
            # A disposable full grid may be painted during the preceding
            # write. Endpoint painting and terminal output remain serialized.
            if 'prepared_us' in row and row['interpolation_delay_us']:
                if (row.get('output_start_us', row['done_us']) < last_done or
                        (last_display and row['render_us'] < last_display.get('prepared_us', last_done))):
                    raise error
            elif row['render_us'] < last_done:
                raise error
            exact = 'presentation' in row
            if last_display is not None and (not last_display['success'] or
                                             exact != ('presentation' in last_display)):
                raise error
            if exact:
                delay = row['interpolation_delay_us']
                first_tick = rows[0]['tick'] if rows else row['tick']
                if (row['done_ns'] // 1000 != row['done_us'] or delay not in (0, 8333, 16666, 25000)
                        or (last_display is None and first_tick == 0 and row['presentation'])):
                    raise error
                if last_display is not None and (
                        row['presentation'] != last_display['presentation'] + 1
                        or row['done_ns'] < last_display['done_ns']
                        or (row['tick'] == last_display['tick'] and delay >= last_display['interpolation_delay_us'])):
                    raise error
            last_display = row
            last_done = row['done_us']
        rows.append(row)
    if not rows:
        raise ValueError('no GTT_TRACE terminal records')
    if tickets or far is not None:
        validate_far(far, terrain)
        if metadata is not None:
            metadata['gtt_far'] = far
    if producer is not None:
        validate_producer(producer, rows)
        if metadata is not None:
            metadata['gtt_producer'] = producer
    if terrain is not None and metadata is not None:
        metadata['gtt_terrain'] = terrain
    return rows


def completion_ns(row):
    return row.get('done_ns', row['done_us'] * 1000)


def simulations(rows):
    return [r for i, r in enumerate(rows) if not i or r['tick'] != rows[i-1]['tick']]


def pty_events(run, frames, truncated):
    markers, reads = run['frames'], run['reads']
    # A missing repeat can look just like a discarded prefix, even when
    # all byte counts agree. Only use legacy suffix matching at single rate.
    repeated = any(a['tick'] == b['tick'] for a, b in zip(frames, frames[1:]))
    if frames and 'presentation' in frames[0]:
        truncated = frames[0]['presentation'] > 0
        if frames[-1]['presentation'] + 1 != len(markers):
            raise ValueError('PTY frame count does not match presentation ordinals')
    elif repeated or run.get('present_hz') in (60, 120):
        truncated = False
    if len(markers) < len(frames) or (not truncated and len(markers) != len(frames)):
        raise ValueError('PTY frame count does not match trace')
    offset = stamp = 0
    for end, ns in reads:
        if end <= offset or ns < stamp:
            raise ValueError('unordered PTY reads')
        offset, stamp = end, ns
    previous = None
    last_end = 0
    events = {}
    tail = markers[len(markers) - len(frames):]
    for index, (frame, (a, b, ns)) in enumerate(zip(frames, tail, strict=True)):
        first = bisect.bisect_right(reads, a, key=lambda r: r[0])
        last = bisect.bisect_left(reads, b, key=lambda r: r[0])
        if (a < last_end or b <= a or b - a != frame.get('bytes') or last >= len(reads)
                or reads[last][1] != ns):
            raise ValueError(f'PTY frame mismatch at tick {frame["tick"]}')
        if previous is not None:
            gap = ns - previous
            events[index] = dict(gap_ns=gap, over_30hz=gap * 30 > 1_000_000_000,
                                 over_33ms=gap > 33_000_000, over_100ms=gap > 100_000_000,
                                 reads=last - first + 1,
                                 max_read_gap_ns=max((reads[i][1] - reads[i-1][1]
                                                      for i in range(first+1, last+1)), default=0))
        previous, last_end = ns, b
    return events


def analyze(rows, run=None):
    frames = [r for r in rows if r.get('success')]
    pty = pty_events(run, frames, rows[0]['tick'] != 0) if run is not None else {}
    window = 'retained'
    first = 0
    if run is not None and 'origin_ns' in run and 'gaps_ns' in run:
        # Reuse jitter's full-stream checks before selecting by receipt ordinal.
        # Import locally because jitter itself uses this module's parser.
        if __package__:
            from .perf_jitter import measured
        else:
            from perf_jitter import measured
        try:
            matched = measured(run, rows, frames)
        except StopIteration as exc:
            raise ValueError('no frames in measured window') from exc
        first = frames.index(matched[0])
        frames = matched
        pty = {i: pty[i] for i in range(first + 1, first + len(frames))}
        rows = [r for r in rows if frames[0]['tick'] <= r['tick'] <= frames[-1]['tick']]
        window = 'measured'
    failed = sum(r.get('success') is False for r in rows)
    rows = simulations(rows)
    samples = [r['sample_us'] for r in rows]
    events = []
    over_33ms = 0
    for index, (prev, r) in enumerate(zip(frames, frames[1:]), first + 1):
        start, end = prev['done_us'], r['done_us']
        gap_ns = completion_ns(r) - completion_ns(prev)
        over_33ms += gap_ns > 33_000_000
        receipt = pty.get(index)
        if gap_ns * 30 <= 1_000_000_000 and not (receipt and receipt['over_30hz']):
            continue
        stages = {'sample': (r['sample_us'], r['tick_start_us']),
                  'tick': (r['tick_start_us'], r['tick_end_us']),
                  'snapshot': (r['tick_end_us'], r['publish_us']),
                  'queue': (r['publish_us'], r['render_us']),
                  'render': (r['render_us'], r.get('output_start_us', end))}
        if 'prepared_us' in r:
            stages['render'] = (r['render_us'], r['prepared_us'])
            stages['handoff'] = (r['prepared_us'], r.get('output_start_us', end))
        if 'output_start_us' in r:
            stages['output'] = (r['output_start_us'], r['output_end_us'])
            stages['finish'] = (r['output_end_us'], end)
        clipped = {k: max(0, b - max(a, start)) for k, (a, b) in stages.items()}
        clipped['before_sample'] = max(0, r['sample_us'] - start)
        # The next sample may be visible before this frame finishes drawing.
        lo = max(0, bisect.bisect_right(samples, start) - 1)
        hi = bisect.bisect_left(samples, end)
        ticks = []
        for t in rows[lo:hi]:
            overlap = min(end, t['tick_end_us']) - max(start, t['tick_start_us'])
            if overlap > 0:
                ticks.append(dict(tick=t['tick'], overlap_us=overlap, published='publish_us' in t,
                                  replaced_pending=t.get('replaced_pending', False)))
        event = dict(previous_tick=prev['tick'], tick=r['tick'], gap_us=gap_ns / 1000,
                     over_30hz=gap_ns * 30 > 1_000_000_000, over_33ms=gap_ns > 33_000_000,
                     over_100ms=gap_ns > 100_000_000,
                     delivery_index=index, intervening_ticks=max(0, r['tick'] - prev['tick'] - 1),
                     frame_us={k: b-a for k, (a, b) in stages.items()}, in_gap_us=clipped,
                     ticks=ticks, **{k: r[k] for k in OUTPUT + PRESENT + PAINT + READINESS + CPU if k in r})
        if 'output' in stages:
            a, b = stages['output']
            event['render_to_output_wall_us'] = a - r['render_us']
            event['samples_during_output'] = bisect.bisect_left(samples, b) - bisect.bisect_left(samples, a)
        if receipt:
            event['pty'] = receipt
        events.append(event)
    result = dict(window=window, ticks=len(rows), successful=len(frames), failed=failed,
                  over_33ms=over_33ms,
                  gaps=max(0, len(frames)-1), over_30hz=sum(e['over_30hz'] for e in events),
                  over_100ms=sum(e['over_100ms'] for e in events), events=events)
    if run is not None:
        result['pty_over_33ms'] = sum(e['over_33ms'] for e in pty.values())
        result['pty_over_30hz'] = sum(e['over_30hz'] for e in pty.values())
        result['pty_over_100ms'] = sum(e['over_100ms'] for e in pty.values())
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('stderr', type=Path)
    parser.add_argument('--pty', type=Path, help='matching perf_pty run.json')
    args = parser.parse_args()
    try:
        metadata = {}
        with args.stderr.open(encoding='utf-8') as lines:
            rows = parse(lines, metadata=metadata)
        run = json.loads(args.pty.read_text()) if args.pty else None
        json.dump(analyze(rows, run) | metadata, sys.stdout, indent=2)
        print()
    except (OSError, ValueError, TypeError, KeyError, IndexError) as exc:
        parser.error(str(exc))


if __name__ == '__main__':
    main()
