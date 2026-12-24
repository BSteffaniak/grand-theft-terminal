#!/usr/bin/env python3
"""Attribute measured receipt gaps in one same-rate group of perf_pty captures.

    python3 scripts/perf_attribution.py captures/*-A/run.json
    python3 scripts/perf_attribution.py --tsv captures/*-A

Reads run.json, stderr and pty.bin; writes only stdout. Times are microseconds
unless named otherwise. Wall stages clip overlap at prior completion; slot
includes pacing. d_* are signed contributions above one presentation period;
signed30 retains perf_jitter's separate 30 Hz reference. Receipt is gap drift
between clocks, not latency. Leaders and local caps are diagnostics, not causal
claims, replay predictions or acceptance criteria. Legacy paint is render to
output-start wall time clipped at prior completion (including handoff), not
callback CPU. Optional paint_wall_us and paint_cpu_us are unclipped callback
measurements on the ending frame; absent observations are not zeros.
"""
import argparse
from bisect import bisect_right
from collections import Counter
import csv
import json
from pathlib import Path
from statistics import median
import sys

if __package__:
    from . import perf_jitter, perf_pty, perf_trace
else:
    import perf_jitter, perf_pty, perf_trace


def verify(path, run):
    metadata = {}
    rows = perf_trace.parse((path / 'stderr').read_text().splitlines(), metadata=metadata)
    if rows != perf_jitter.parse_rows(run) or any(
            metadata.get(key) != run.get(key) for key in ('gtt_producer', 'gtt_terrain', 'gtt_far')):
        raise ValueError('stderr disagrees with run.json trace')
    data = (path / 'pty.bin').read_bytes()
    if not run['reads'] or run['reads'][-1][0] != len(data) or run['total_pty_bytes'] != len(data):
        raise ValueError('incorrect PTY byte count')
    if [list(f) for f in perf_pty.frames(data, run['reads'])] != run['frames']:
        raise ValueError('raw PTY markers disagree with run.json')
    frames = [r for r in rows if r.get('success')]
    # Never align a suffix by tick or size: repeats can be identical.
    if [r.get('presentation') for r in frames] != list(range(len(run['frames']))):
        raise ValueError('need complete zero-based presentation ordinals')
    reads = perf_trace.pty_events(run, frames, False)
    stats = perf_jitter.analyze(rows, run, events=True)
    if stats['frame_bytes'] != run['metrics']['frame_bytes']:
        raise ValueError('incorrect measured frame bytes')
    first, last = stats['first_presentation'], stats['last_presentation']
    measured = frames[first:last + 1]
    window = [r for r in perf_trace.simulations(rows)
              if measured[0]['tick'] <= r['tick'] <= measured[-1]['tick']]
    return measured, window, reads, stats['events']


def stages(a, b, event, period):
    gaps = event['gaps_us']
    c = event['in_done_gap_us']
    residual = gaps['receipt'] - gaps['done']
    wall = dict(pre=c['before_sample'], input=c['sample'], authority=c['tick'] + c['snapshot'],
                slot=c['queue'], paint=c['render'], output=c['output'] + c['finish'], receipt=residual)
    due = a['render_us'] + period
    start = max(a['done_us'], due)

    def late(key):
        return max(0, b[key] - start)

    # A prepared preview can start painting during prior output. Charge
    # only visible paint and end the slot no earlier than prior completion.
    delta = dict(overrun=start - due, pre=late('sample_us'),
                 input=late('tick_start_us') - late('sample_us'),
                 authority=late('publish_us') - late('tick_start_us'),
                 slot=max(a['done_us'], b['render_us']) - max(start, b['publish_us']),
                 paint=wall['paint'] - (a['output_start_us'] - a['render_us']),
                 output=wall['output'] - (a['done_us'] - a['output_start_us']), receipt=residual)
    # Stage clocks truncate to us; the completion gap uses ns.
    if any(abs(total - gaps['receipt']) >= 1.001 for total in
           (sum(wall.values()), period + sum(delta.values()))):
        raise ValueError('gap decomposition does not reconcile')
    return dict(pty=gaps['receipt'], done=gaps['done'], ready=b['publish_us'] - due,
                wall=max(wall, key=wall.get), leader=max(delta, key=delta.get),
                **wall, **{'d_' + k: v for k, v in delta.items()})


def count(times, start, end):
    return bisect_right(times, end) - bisect_right(times, start)


def load(path):
    if path.name == 'run.json':
        path = path.parent
    run = json.loads((path / 'run.json').read_text())
    hz = run['present_hz']
    if hz is None and run.get('scenario') == 'idle':
        hz = 30
    if type(hz) is not int or hz <= 0 or run['seconds'] <= 0:
        raise ValueError('invalid presentation rate or duration')
    frames, window, reads, events = verify(path, run)
    samples = [x['sample_us'] for x in window]
    pubs = [x['publish_us'] for x in window if 'publish_us' in x]
    sends = [x for x in run['events'] if x['action'] != '\x03']
    times = [x['planned_ns'] for x in sends]
    if times != sorted(times):
        raise ValueError('unordered planned sends')
    resize = run.get('resize_started_ns')
    result = []
    for a, b, event in zip(frames[:-1], frames[1:], events, strict=True):
        k = b['presentation']
        prev, stamp = run['frames'][k-1][2], run['frames'][k][2]
        pending = sends[bisect_right(times, prev):bisect_right(times, stamp)]
        before, end = a['done_us'], b['done_us']
        result.append(dict(
            run=path.name, ordinal=k, tick=b['tick'], step=b['tick'] - a['tick'],
            after_ms=(stamp - run['origin_ns']) / 1e6, **stages(a, b, event, 1e6 / hz),
            write=b['write_total_us'] + b['flush_total_us'], bytes=b['bytes'],
            readgap=reads[k]['max_read_gap_ns'] / 1000, pubs=count(pubs, before, end),
            paintpubs=count(pubs, b['render_us'], b['output_start_us']),
            samp=count(samples, before, end), tick_us=b['tick_end_us'] - b['tick_start_us'],
            age=end - b['sample_us'], prev_preview=a['interpolation_delay_us'] > 0,
            resize=resize is not None and prev < resize <= stamp,
            late_send=max((x['wake_late_ns'] / 1000 for x in pending), default=0),
            signed30=event['dominant'].get('receipt', '-'),
            **{key: b[key] for key in ('paint_wall_us', 'paint_cpu_us') if key in b}))
    return hz, result


def percentile(rows, key, p):
    return sorted(x[key] for x in rows)[(len(rows) * p - 1) // 100]


def local_cap(gaps, threshold, key, limit):
    saved = [max(0, x[key] - limit) for x in gaps]
    excess = [x['pty'] - threshold for x in gaps]
    return dict(cap_us=limit, remaining=sum(e > s for e, s in zip(excess, saved)),
                recoverable_us=sum(min(e, s) for e, s in zip(excess, saved)))


def tail(rows, threshold, period):
    gaps = [x for x in rows if x['pty'] > threshold]
    fields = 'paint output write readgap pre tick_us d_slot receipt late_send'.split()
    return dict(pty=len(gaps), done=sum(x['done'] > threshold for x in rows),
                both=sum(x['done'] > threshold for x in gaps),
                leaders={k: Counter(x[k] for x in gaps) for k in ('wall', 'leader', 'signed30')},
                over_10ms={k: sum(x[k] > 10000 for x in gaps) for k in fields},
                skips=sum(x['step'] > 1 for x in gaps), repeats=sum(x['step'] == 0 for x in gaps),
                resizes=sum(x['resize'] for x in gaps), excess_us=sum(x['pty'] - threshold for x in gaps),
                local_caps={k: local_cap(gaps, threshold, k, period) for k in ('paint', 'service', 'output')},
                paint_leaders_with_pubs=sum(x['leader'] == 'paint' and x['paintpubs'] > 0 for x in gaps),
                slot_leaders_ready=sum(x['leader'] == 'slot' and x['ready'] <= 0 for x in gaps))


def starvation(rows, threshold=33000):
    gaps = [x for x in rows if x['pty'] > threshold]
    output = [x for x in gaps if x['wall'] == 'output']
    pre = [x for x in gaps if x['wall'] == 'pre']
    # Prior gap evidence is unavailable for the first gap of each run.
    pairs = [(a, b) for a, b in zip(rows, rows[1:]) if a['run'] == b['run']
             and b['pty'] > threshold and b['wall'] == 'pre']
    intervals = [a['age'] + b['pre'] for a, b in pairs]
    duration = sum(x['output'] for x in output)
    return dict(
        output=dict(count=len(output), write_share=sum(x['write'] for x in output) / duration if duration else None,
                    read_stalls=sum(x['readgap'] > 10000 for x in output),
                    repeats=sum(x['step'] == 0 for x in output),
                    median_bytes=median(x['bytes'] for x in output) if output else None,
                    all_median_bytes=median(x['bytes'] for x in rows),
                    large_16kib=sum(x['bytes'] >= 16384 for x in output),
                    all_large_16kib=sum(x['bytes'] >= 16384 for x in rows),
                    local_write_p95=local_cap(gaps, threshold, 'write', percentile(rows, 'write', 95))),
        pre=dict(count=len(pre), median_pre_us=median(x['pre'] for x in pre) if pre else None,
                 by_previous_pose={pose: Counter(x['step'] for x in pre if x['prev_preview'] == flag)
                                   for pose, flag in [('preview', True), ('endpoint', False)]},
                 pairs=len(pairs), prior_interrupted=sum(a['prev_preview'] and a['step'] > 0 for a, _ in pairs),
                 median_sample_gap_us=median(intervals) if intervals else None,
                 sample_over_40ms=sum(t > 40000 for t in intervals),
                 prior_output_over_10ms=sum(a['output'] > 10000 for a, _ in pairs)))


def report(hz, rows):
    period = 1e6 / hz
    rows = [dict(x, service=x['paint'] + x['output']) for x in rows]
    distributions = {}
    for key in 'paint output service input authority receipt d_slot late_send'.split():
        distributions[key] = {f'p{p}': percentile(rows, key, p) for p in (50, 95, 99, 100)}
        distributions[key]['over_period'] = sum(x[key] > period for x in rows)
    distributions['in_gap_render_to_output_wall'] = distributions['paint']
    for key in ('paint_wall_us', 'paint_cpu_us'):
        observed = [x for x in rows if key in x]
        distributions[key.removesuffix('_us')] = (
            dict(samples=len(observed), **{f'p{p}': percentile(observed, key, p) for p in (50, 95, 99, 100)})
            if observed else None)
    return dict(window='measured', present_hz=hz, runs=Counter(x['run'] for x in rows), gaps=len(rows),
                distributions_us=distributions, over_30hz=tail(rows, 1e6 / 30, period),
                over_33ms=tail(rows, 33000, period),
                over_100ms=tail(rows, 100000, period), events_over_100ms=[x for x in rows if x['pty'] > 100000],
                starvation_over_30hz=starvation(rows, 1e6 / 30),
                starvation_over_33ms=starvation(rows))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('paths', nargs='+', type=Path)
    parser.add_argument('--tsv', action='store_true', help='emit every measured gap instead of JSON summary')
    args = parser.parse_args()
    rows = []
    names = set()
    rate = None
    for path in args.paths:
        try:
            hz, group = load(path)
        except (OSError, ValueError, RuntimeError, KeyError, IndexError, TypeError, AttributeError, StopIteration) as exc:
            parser.error(f'{path}: invalid capture: {exc}')
        if rate not in (None, hz) or group[0]['run'] in names:
            parser.error('use one presentation rate and distinct run directory names per group')
        rate = hz
        names.add(group[0]['run'])
        rows.extend(group)
    if args.tsv:
        fields = dict.fromkeys(key for row in rows for key in row)
        writer = csv.DictWriter(sys.stdout, fieldnames=list(fields), delimiter='\t')
        writer.writeheader()
        writer.writerows(rows)
    else:
        print(json.dumps(report(rate, rows), indent=2))


if __name__ == '__main__':
    main()
