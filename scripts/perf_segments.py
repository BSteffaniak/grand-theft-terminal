#!/usr/bin/env python3
"""Split old and new perf_pty run.json recordings by scripted input sends.

    python3 scripts/perf_segments.py target/results/*/run.json

Segments are [start, stop) on the marker receipt clock. V (including rv)
and resize use sent_ns, not planned time. These are not observed camera
changes, game input times or physical display timestamps. A gap spanning
one or more boundaries appears once in crossings, not in either segment.
Trace ages and completion gaps, when available, use the same matched draws.
Live-drive requires fresh motion proof from the recorded trace, not saved metrics.
"""
import argparse
import bisect
import json
from pathlib import Path

if __package__:
    from . import perf_jitter, perf_pty, perf_trace
    from .perf_cadence import MS, NS, cadence
else:
    import perf_jitter, perf_pty, perf_trace
    from perf_cadence import MS, NS, cadence


def intervals(stamps):
    gaps = [b-a for a, b in zip(stamps, stamps[1:])]
    ordered = sorted(gaps)
    return dict(gaps=len(gaps), coalesced=gaps.count(0), over_33ms=sum(g > 33*MS for g in gaps),
                over_100ms=sum(g > 100*MS for g in gaps), **cadence(gaps),
                **{f'p{p}_ms': ordered[(p*len(gaps)-1)//100]/MS if gaps else None
                   for p in (50, 95, 99, 100)})


def boundaries(run):
    start = run['origin_ns']
    events = run['events']
    stop = events[-1]['planned_ns']
    seconds, remainder = divmod(stop-start, NS)
    if remainder or seconds < 2 or seconds != run.get('seconds', seconds):
        raise ValueError('invalid measured duration')
    scenario = run.get('scenario', 'idle' if len(events) == 1 else 'mixed')
    if scenario not in ('idle', 'mixed', 'live-drive'):
        raise ValueError('unknown workload')
    route = run.get('drive_route', 'steering')
    if route not in ('steering', 'coast-v1'):
        raise ValueError('unknown driving route')
    schedule = perf_pty.trace(seconds, scenario == 'idle', scenario == 'live-drive',
                              legacy_steering=route == 'steering')
    cuts = [('start', start)]
    previous = start
    presses = 0
    for event, (ms, action) in zip(events, schedule, strict=True):
        planned = start + ms*MS
        sent = event['sent_ns']
        if (event['action'] != action or event['planned_ns'] != planned or sent < previous
                or not 0 <= sent-planned < 100*MS):
            raise ValueError('invalid input schedule or missed deadline')
        previous = sent
        if action == 'resize':
            cuts.append(('resize', sent))
        elif 'v' in action:
            presses += 1
            cuts.append((f'v{presses}', sent))
    return scenario, cuts + [('stop', stop)]


def analyze(run):
    if run.get('exit_code') != 0 or 'error' in run or 'watchdog_ns' in run:
        raise ValueError('unsuccessful PTY run')
    scenario, cuts = boundaries(run)
    start, stop = cuts[0][1], cuts[-1][1]
    measured = [(b-a, t) for a, b, t in run['frames'] if start <= t < stop]
    times = [t for _, t in measured]
    gaps = [b-a for a, b in zip(times, times[1:])]
    if (not gaps or min(gaps) < 0 or gaps != run['gaps_ns'] or len(times) != run['metrics']['frames']
            or any(n <= 0 for n, _ in measured)
            or sum(n for n, _ in measured) != run['metrics']['frame_bytes']):
        raise ValueError('invalid measured receipts')
    # Keep the harness's coverage checks per size, not per V segment:
    # a stall may legitimately leave an entire scripted segment empty.
    phases = [t for label, t in cuts if label in ('start', 'resize', 'stop')]
    for lo, hi in zip(phases, phases[1:]):
        stamps = times[bisect.bisect_left(times, lo):bisect.bisect_left(times, hi)]
        if len(set(stamps)) < 3 or stamps[0]-lo > NS or hi-stamps[-1] > NS:
            raise ValueError('insufficient frame coverage')
    draws = None
    if 'gtt_trace' in run:
        draws, _, _ = perf_jitter.deliveries(perf_jitter.parse_rows(run), run)
    proof = {}
    if scenario == 'live-drive':
        if draws is None or 'seconds' not in run:
            raise ValueError('live-drive requires a trace and duration')
        try:
            proof['drive_proof'] = perf_pty.motion_metrics(run, draws)
        except RuntimeError as exc:
            raise ValueError(str(exc)) from exc
    segments, crossings = [], []
    for (label, lo), (next_label, hi) in zip(cuts, cuts[1:]):
        i, j = bisect.bisect_left(times, lo), bisect.bisect_left(times, hi)
        wire = sum(n for n, _ in measured[i:j])
        segment = dict(after=label, before=next_label, start_ns=lo, stop_ns=hi,
                       frames=j-i, fps=(j-i)*NS/(hi-lo), frame_bytes=wire,
                       bytes_per_s=wire*NS/(hi-lo), receipt=intervals(times[i:j]))
        if draws is not None:
            group = draws[i:j]
            segment['done'] = intervals([perf_trace.completion_ns(r) for r in group])
            for key, field in [('input_age_us', 'sample_us'), ('snapshot_age_us', 'publish_us')]:
                segment[key] = perf_jitter.distribution((r['done_us']-r[field])*perf_jitter.US for r in group)
            if group and 'presentation' in group[0]:
                segment['interpolated_frames'] = sum(r['interpolation_delay_us'] > 0 for r in group)
        segments.append(segment)
        if i and i < len(times):
            if not crossings or crossings[-1]['gap_index'] != i-1:
                crossing = dict(gap_index=i-1, receipt_gap_ns=gaps[i-1], events=[])
                if draws is not None:
                    crossing['done_gap_ns'] = (perf_trace.completion_ns(draws[i])
                                               - perf_trace.completion_ns(draws[i-1]))
                crossings.append(crossing)
            crossings[-1]['events'].append(label)
    return dict(scenario=scenario, basis='scripted sends, Chase verified' if proof else
                'scripted sends, not observed camera',
                segments=segments, crossings=crossings, **proof)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('paths', type=Path, nargs='+')
    reports = {}
    for path in parser.parse_args().paths:
        try:
            reports[str(path)] = analyze(json.loads(path.read_text()))
        except (OSError, ValueError, KeyError, IndexError, TypeError, AttributeError, StopIteration) as exc:
            parser.error(f'{path}: invalid capture: {exc}')
    print(json.dumps(reports, indent=2))


if __name__ == '__main__':
    main()
