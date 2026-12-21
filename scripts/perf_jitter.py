#!/usr/bin/env python3
"""Attribute 30 Hz terminal jitter from perf_pty run.json or GTT_TRACE stderr.

    python3 scripts/perf_jitter.py target/speed/idle-final/*/run.json
    python3 scripts/perf_jitter.py --events stderr

JSON uses the harness's exact measured receipt window; stderr uses the whole
retained trace including startup. Input age is sample to successful completion,
not keypress or physical display latency. Signed contributions telescope:
completion gap - period = missing periods + sample drift over those ticks +
changes in each sample-to-done stage duration. Negative values absorb delay.
A PTY receipt adds the difference of the two gaps, not an absolute latency.
Largest positive contribution is timing evidence, not a CPU or blocking claim.
"""
import argparse
from collections import Counter
import json
from pathlib import Path

if __package__:
    from . import perf_trace
else:
    import perf_trace


# Integer units of 1/30 ns keep boundary comparisons and attribution exact.
SECOND = 1_000_000_000
US = 30_000
STAGES = ('sample_us', 'tick_start_us', 'tick_end_us', 'publish_us',
          'render_us', 'output_start_us', 'output_end_us', 'done_us')
NAMES = ('sample', 'tick', 'snapshot', 'queue', 'render', 'output', 'finish')


def distribution(values):
    ordered = sorted(values)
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
    offset = len(stamps) - len(frames)
    if first < offset or end > len(stamps):
        raise ValueError('trace tail does not cover the measured window')
    stamps = stamps[first:end]
    if [b-a for a, b in zip(stamps, stamps[1:])] != run['gaps_ns'] or len(stamps) != run['metrics']['frames']:
        raise ValueError('measured receipt gaps disagree with run.json')
    return frames[first-offset:end-offset]


def analyze(rows, run=None, events=False):
    frames = [r for r in rows if r.get('success')]
    if any(r.get('success') is False for r in rows) or any('output_end_us' not in r for r in frames):
        raise ValueError('failed or incomplete presentation')
    if run is not None:
        frames = measured(run, rows, frames)
    if len(frames) < 2:
        raise ValueError('need two successful frames')
    window = rows[frames[0]['tick']-rows[0]['tick']:frames[-1]['tick']-rows[0]['tick']+1]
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
        pending = None if r.get('success') else r['tick']

    clocks = {'done': [], 'sample': [], 'publish': [], 'render': [], 'output_start': [], 'output_end': []}
    if run is not None:
        clocks['receipt'] = []
    dominant = {k: Counter() for k in ('done', 'receipt') if k in clocks}
    long = {key: Counter() for key in dominant}
    details = []
    for i, (a, b) in enumerate(zip(frames, frames[1:])):
        for key, gaps in clocks.items():
            gaps.append(run['gaps_ns'][i]*30 if key == 'receipt' else (b[key+'_us']-a[key+'_us'])*US)
        skipped = range(a['tick']+1, b['tick'])
        before, after = durations(a), durations(b)
        parts = dict(missing_ticks=len(skipped)*SECOND,
                     sample_drift=clocks['sample'][-1] - (len(skipped)+1)*SECOND)
        parts.update({k: (after[k]-before[k])*US for k in NAMES})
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
            details.append(dict(previous_tick=a['tick'], tick=b['tick'],
                                missing={t: missing[t] for t in skipped}, dominant=leaders,
                                gaps_us={k: v[-1]/US for k, v in clocks.items()},
                                contributions_us={k: v/US for k, v in parts.items()},
                                in_done_gap_us=clipped, frame_us=after,
                                input_age_us=b['done_us']-b['sample_us']))
    result = dict(window='measured' if run is not None else 'retained', first_tick=frames[0]['tick'],
                  last_tick=frames[-1]['tick'], frames=len(frames), missing_ticks=len(missing),
                  missing_by_reason=Counter(missing.values()), dominant_over_30hz=dominant,
                  dominant_over_100ms=long,
                  input_age_us=distribution((r['done_us']-r['sample_us'])*US for r in frames))
    clocks['all_samples'] = [(b['sample_us']-a['sample_us'])*US for a, b in zip(window, window[1:])]
    for key, gaps in clocks.items():
        result[key] = dict(gap_us=distribution(gaps), abs_jitter_us=distribution(abs(g-SECOND) for g in gaps),
                           over_30hz=sum(g > SECOND for g in gaps), over_100ms=sum(g > 100_000*US for g in gaps))
    if events:
        result['events'] = details
    return result


def load(path, events=False):
    with path.open() as stream:
        if path.suffix != '.json':
            return analyze(perf_trace.parse(stream), events=events)
        run = json.load(stream)
    # Reuse strict schema, monotonicity and contiguous tick validation for JSON too.
    for row in run['gtt_trace']:
        if not isinstance(row, dict) or any(k not in perf_trace.FIELDS[-1] or
                type(v) is not (bool if k in perf_trace.BOOL else int) for k, v in row.items()):
            raise ValueError('invalid trace fields')
    lines = ('GTT_TRACE terminal ' + ' '.join(f'{k}={json.dumps(v)}' for k, v in row.items())
             for row in run['gtt_trace'])
    return analyze(perf_trace.parse(lines), run, events)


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
