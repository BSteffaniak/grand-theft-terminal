#!/usr/bin/env python3
"""Measure terminal deliveries from perf_pty run.json or GTT_TRACE stderr.

    python3 scripts/perf_jitter.py target/speed/idle-final/*/run.json
    python3 scripts/perf_jitter.py --events stderr

JSON uses the harness's exact measured receipt window; stderr uses the whole
retained trace including startup. Input age is sample to successful completion,
not keypress or physical display latency. Signed contributions telescope:
completion gap - period = missing periods + sample drift over those ticks +
changes in each sample-to-done stage duration. Negative values absorb delay.
A PTY receipt adds the difference of the two gaps, not an absolute latency.
Largest positive contribution is timing evidence, not a CPU or blocking claim.
Attribution and abs_jitter_us retain the 30 Hz reference. Done and receipt
also score every delivered gap at 30/60/120 Hz. Repeated ticks reuse the
source sample; input age includes that hold. Span rates count deliveries
after the first over first-to-last time, unlike whole-window PTY throughput.
Use run.json for matched data. Presentation is zero-based from launch;
interpolation_delay_us is the nominal pose lag behind the source tick, not
additional wall time. Endpoint and cut draws have zero delay. For paced traces,
slot timings split deadline-to-render at publication (if later than the deadline)
and mailbox return. Wake delay includes scheduling and any prior work, not just
sleep. For serial draws, also split that delay at previous completion. Skip the
first measured frame, overlapping producers and gaps with discarded work:
previous output may still be in flight or intervening work may be untimed.
Each distribution ranks its own samples; never sum percentiles.
"""
import argparse
from collections import Counter
import json
from pathlib import Path

if __package__:
    from . import perf_trace
    from .perf_cadence import cadence
else:
    import perf_trace
    from perf_cadence import cadence

# Integer units of 1/30 ns keep boundary comparisons and attribution exact.
SECOND = 1_000_000_000
US = 30_000
STAGES = ('sample_us', 'tick_start_us', 'tick_end_us', 'publish_us',
          'render_us', 'output_start_us', 'output_end_us', 'done_us')
NAMES = ('sample', 'tick', 'snapshot', 'queue', 'render', 'output', 'finish')


def distribution(values):
    ordered = sorted(values)
    if not ordered:
        return None
    return {f'p{p}': ordered[(len(ordered)*p + 99)//100 - 1] / US for p in (50, 95, 99, 100)}


def durations(row):
    return {name: row[b] - row[a] for name, a, b in zip(NAMES, STAGES[:-1], STAGES[1:])}


def measured(run, rows, frames):
    # Verify full capture before trimming. Clock origins differ, so never
    # compare game timestamps to the harness's origin_ns.
    if run.get('exit_code') != 0:
        raise ValueError('unsuccessful PTY run')
    perf_trace.pty_events(run, frames, rows[0]['tick'] != 0)
    stamps = [t for _, _, t in run['frames']]
    first = next(i for i, t in enumerate(stamps) if t >= run['origin_ns'])
    end = first + len(run['gaps_ns']) + 1
    stop = (run['origin_ns'] + run['seconds'] * SECOND if 'seconds' in run else
            next((e['planned_ns'] for e in run.get('events', []) if e['action'] == '\x03'), None))
    if stop is not None and sum(run['origin_ns'] <= t < stop for t in stamps) != end - first:
        raise ValueError('incorrect measured window length')
    offset = len(stamps) - len(frames)
    if first < offset or end > len(stamps):
        raise ValueError('trace tail does not cover the measured window')
    stamps = stamps[first:end]
    if [b-a for a, b in zip(stamps, stamps[1:])] != run['gaps_ns'] or len(stamps) != run['metrics']['frames']:
        raise ValueError('measured receipt gaps disagree with run.json')
    matched = frames[first-offset:end-offset]
    if 'frame_bytes' in run['metrics'] and sum(r['bytes'] for r in matched) != run['metrics']['frame_bytes']:
        raise ValueError('measured bytes disagree with run.json')
    return matched


def deliveries(rows, run=None):
    frames = [r for r in rows if r.get('success')]
    if any(r.get('success') is False for r in rows) or any('output_end_us' not in r for r in frames):
        raise ValueError('failed or incomplete presentation')
    if run is not None:
        frames = measured(run, rows, frames)
    if len(frames) < 2:
        raise ValueError('need two successful frames')
    window = [r for r in perf_trace.simulations(rows) if frames[0]['tick'] <= r['tick'] <= frames[-1]['tick']]
    missing = {}
    pending = None
    for r in window:
        if 'publish_us' not in r:
            missing[r['tick']] = 'unpublished'
            continue
        # replaced_pending belongs to the replacing publish, not its victim.
        if r is not window[0] and r['replaced_pending'] != (pending is not None):
            raise ValueError(f'inconsistent mailbox at tick {r["tick"]}')
        if pending is not None:
            missing[pending] = 'replaced'
        if r.get('discarded'):
            missing[r['tick']] = 'discarded'
            pending = None
        else:
            pending = None if r.get('success') else r['tick']

    return frames, window, missing


def slot_stats(frames, missing):
    groups = {}
    for row in frames:
        if 'slot_wake_us' not in row:
            continue
        delay = row['interpolation_delay_us']
        groups.setdefault(delay, []).append(row)
    serial = {}
    for prev, row in zip(frames, frames[1:]):
        if 'slot_wake_us' not in row or 'prepared_us' in row or 'prepared_us' in prev:
            continue
        if any(missing.get(t) == 'discarded' for t in range(prev['tick'] + 1, row['tick'])):
            continue
        ready = max(row['slot_deadline_us'], row['publish_us'])
        free = max(ready, prev['done_us'])
        if free > row['slot_wake_us']:
            raise ValueError('serial mailbox returned before previous completion')
        serial.setdefault(row['interpolation_delay_us'], []).append((free-ready, row['slot_wake_us']-free))
    result = {}
    for delay, rows in sorted(groups.items()):
        ready = [max(r['slot_deadline_us'], r['publish_us']) for r in rows]
        result[str(delay)] = dict(
            frames=len(rows), rebases=sum(r['slot_rebased'] for r in rows),
            publication_wait_us=distribution((t-r['slot_deadline_us'])*US for t, r in zip(ready, rows)),
            wake_delay_us=distribution((r['slot_wake_us']-t)*US for t, r in zip(ready, rows)),
            after_wake_us=distribution((r['render_us']-r['slot_wake_us'])*US for r in rows),
            start_late_us=distribution((r['render_us']-r['slot_deadline_us'])*US for r in rows))
        if pairs := serial.get(delay):
            result[str(delay)]['serial'] = dict(
                pairs=len(pairs), prior_busy=sum(busy > 0 for busy, _ in pairs),
                prior_busy_us=distribution(busy*US for busy, _ in pairs),
                residual_us=distribution(rest*US for _, rest in pairs))
    return result


def analyze(rows, run=None, events=False):
    frames, window, missing = deliveries(rows, run)
    clocks = {'done': [], 'sample': [], 'publish': [], 'render': [], 'output_start': [], 'output_end': []}
    if run is not None:
        clocks['receipt'] = []
    dominant = {k: Counter() for k in ('done', 'receipt') if k in clocks}
    long = {key: Counter() for key in dominant}
    details = []
    for i, (a, b) in enumerate(zip(frames, frames[1:])):
        for key, gaps in clocks.items():
            if key == 'done':
                gaps.append((perf_trace.completion_ns(b) - perf_trace.completion_ns(a)) * 30)
            else:
                gaps.append(run['gaps_ns'][i]*30 if key == 'receipt' else (b[key+'_us']-a[key+'_us'])*US)
        skipped = range(a['tick']+1, b['tick'])
        before, after = durations(a), durations(b)
        parts = dict(missing_ticks=len(skipped)*SECOND,
                     sample_drift=clocks['sample'][-1] - (len(skipped)+1)*SECOND)
        if a['tick'] == b['tick']:
            # There is no simulation interval or sample drift on a repeat.
            parts.update(sample_drift=0, repeat_baseline=-SECOND)
        parts.update({k: (after[k]-before[k])*US for k in NAMES})
        # Completion has ns precision; other stages retain the legacy us clock.
        parts['finish'] += clocks['done'][-1] - (b['done_us']-a['done_us'])*US
        leaders = {}
        for key, counts in dominant.items():
            gap = clocks[key][-1]
            if key == 'receipt':
                parts['receipt_residual'] = gap - clocks['done'][-1]
            assert sum(parts.values()) == gap - SECOND
            if gap > SECOND:
                leaders[key] = max(parts, key=parts.get)
                counts[leaders[key]] += 1
                if gap > 100_000*US:
                    long[key][leaders[key]] += 1
        if events:
            # Clip prior-frame overlap for a second, nonnegative view of wall time.
            clipped = {k: max(0, b[y]-max(a['done_us'], b[x]))
                       for k, x, y in zip(NAMES, STAGES[:-1], STAGES[1:])}
            clipped['before_sample'] = max(0, b['sample_us']-a['done_us'])
            details.append(dict(delivery_index=i+1, previous_tick=a['tick'], tick=b['tick'],
                                **{k: b[k] for k in perf_trace.PRESENT + perf_trace.SLOT if k in b},
                                repeated=a['tick'] == b['tick'], bytes=b['bytes'],
                                missing={t: missing[t] for t in skipped}, dominant=leaders,
                                gaps_us={k: v[-1]/US for k, v in clocks.items()},
                                contributions_us={k: v/US for k, v in parts.items()},
                                in_done_gap_us=clipped, frame_us=after,
                                snapshot_age_us=b['done_us']-b['publish_us'],
                                input_age_us=b['done_us']-b['sample_us']))
    result = dict(window='measured' if run is not None else 'retained', first_tick=frames[0]['tick'],
                  last_tick=frames[-1]['tick'], frames=len(frames), missing_ticks=len(missing),
                  missing_by_reason=Counter(missing.values()), dominant_over_30hz=dominant,
                  dominant_over_100ms=long,
                  snapshot_age_us=distribution((r['done_us']-r['publish_us'])*US for r in frames),
                  input_age_us=distribution((r['done_us']-r['sample_us'])*US for r in frames))
    if 'presentation' in frames[0]:
        result.update(first_presentation=frames[0]['presentation'], last_presentation=frames[-1]['presentation'],
                      interpolated_frames=sum(r['interpolation_delay_us'] > 0 for r in frames),
                      interpolation_delay_us=distribution(r['interpolation_delay_us']*US for r in frames))
    if slots := slot_stats(frames, missing):
        result['slots_by_interpolation_delay_us'] = slots
    wire = sum(r['bytes'] for r in frames)
    distinct = len({r['tick'] for r in frames})
    result.update(delivered_ticks=distinct, repeated_frames=len(frames)-distinct,
                  frame_bytes=wire, bytes_per_frame=wire/len(frames))
    if run is not None:
        result['present_hz'] = run.get('present_hz')
        if 'seconds' in run:
            result.update(fps=len(frames)/run['seconds'], bytes_per_s=wire/run['seconds'])
        else:
            result.update(fps=run['metrics'].get('fps'), bytes_per_s=run['metrics'].get('bytes_per_s'))
    clocks['all_samples'] = [(b['sample_us']-a['sample_us'])*US for a, b in zip(window, window[1:])]
    for key, gaps in clocks.items():
        result[key] = dict(gap_us=distribution(gaps), abs_jitter_us=distribution(abs(g-SECOND) for g in gaps),
                           over_30hz=sum(g > SECOND for g in gaps), over_100ms=sum(g > 100_000*US for g in gaps))
        if key in ('done', 'receipt'):
            ns = [gap // 30 for gap in gaps]
            span = sum(ns)
            result[key].update(cadence(ns), gaps=len(ns), coalesced=ns.count(0),
                               span_fps=len(ns)*SECOND/span if span else None,
                               span_bytes_per_s=(wire-frames[0]['bytes'])*SECOND/span if span else None)
    if events:
        result['events'] = details
    return result


def load(path, events=False):
    with path.open() as stream:
        if path.suffix != '.json':
            return analyze(perf_trace.parse(stream), events=events)
        run = json.load(stream)
    return analyze(parse_rows(run), run, events)


def parse_rows(run):
    # Reuse strict schema, monotonicity and contiguous tick validation for JSON too.
    allowed = perf_trace.FIELDS[-1] | {'discarded'}
    booleans = perf_trace.BOOL | {'discarded'}
    for row in run['gtt_trace']:
        if not isinstance(row, dict) or any(k not in allowed or
                type(v) is not (bool if k in booleans else int) for k, v in row.items()):
            raise ValueError('invalid trace fields')
    lines = ('GTT_TRACE terminal ' + ' '.join(f'{k}={json.dumps(v)}' for k, v in row.items())
             for row in run['gtt_trace'])
    rows = perf_trace.parse(lines)
    if 'gtt_terrain' in run:
        perf_trace.validate_terrain(run['gtt_terrain'])
    if 'gtt_far' in run:
        perf_trace.validate_far(run['gtt_far'], run.get('gtt_terrain'))
    if 'gtt_producer' in run:
        perf_trace.validate_producer(run['gtt_producer'], rows)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('paths', type=Path, nargs='+')
    parser.add_argument('--events', action='store_true', help='include every matched gap')
    args = parser.parse_args()
    reports = {}
    for path in args.paths:
        try:
            reports[str(path)] = load(path, args.events)
        except (OSError, ValueError, KeyError, TypeError, AttributeError, StopIteration) as exc:
            parser.error(f'{path}: invalid capture: {exc}')
    print(json.dumps(reports, indent=2))


if __name__ == '__main__':
    main()
