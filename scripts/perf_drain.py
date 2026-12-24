"""Offline: python3 scripts/perf_drain.py captures/*/01-*/run.json

One JSON line per measured gap. Split first-to-last receipt of the ending
frame only; first_ns includes everything before its first receipt in the gap.
select and read include scheduling delays, not just kernel service. Outside
those calls, post covers capture writes, loop includes retries, dispatch is
select return to read start. Writer durations overlap these observations;
there is no shared epoch or evidence of when bytes became readable.
"""
import argparse
from bisect import bisect_left
import json
from pathlib import Path

if __package__:
    from . import perf_attribution
else:
    import perf_attribution


def phases(run):
    reads, detail, timing = run['reads'], run['reader_timing'], run['read_timing']
    if run.get('reader_timing_truncated') or not len(reads) == len(detail) == len(timing):
        raise ValueError('need complete reader timing')
    previous = written = 0
    for (_, stamp), (entry, end, wait), (selected, start) in zip(reads, detail, timing):
        # wait includes earlier polls, entry describes only the successful one.
        if not (written <= entry <= selected <= start <= stamp <= end and
                selected - entry <= wait <= selected - written):
            raise ValueError('inconsistent reader timestamps')
        yield dict(post=written - previous, loop=selected - written - wait,
                   select=wait, dispatch=start - selected, read=stamp - start)
        previous, written = stamp, end


def drain(run, intervals, ordinal, event):
    reads = run['reads']
    _, end, stamp = run['frames'][ordinal]
    last = bisect_left(reads, end, key=lambda row: row[0])
    first = last + 1 - event['reads']  # verified by perf_trace.pty_events
    spans = intervals[first + 1:last + 1]
    duration = stamp - reads[first][1]
    result = dict(first_ns=event['gap_ns'] - duration, drain_ns=duration)
    for key in intervals[last]:
        values = [span[key] for span in spans]
        result[key + '_ns'] = sum(values)
        result['max_' + key + '_ns'] = max(values, default=0)
    if spans:
        # Keep the phases of the same pause; individual maxima may be unrelated.
        i = max(range(first + 1, last + 1), key=lambda n: reads[n][1] - reads[n-1][1])
        result['worst_pause'] = dict(bytes_before=reads[i-1][0] - run['frames'][ordinal][0],
                                     **{k + '_ns': v for k, v in intervals[i].items()})
    return result


def analyze(path):
    manifest = json.loads((path.parent.parent / 'manifest.json').read_text())
    if manifest.get('independent_reader') is not True:
        raise ValueError('need an independent reader')
    run = json.loads(path.read_text())
    frames, _, events, _ = perf_attribution.verify(path.parent, run)
    intervals = list(phases(run))
    for frame in frames[1:]:
        k = frame['presentation']
        yield dict(path=str(path), ordinal=k, bytes=frame['bytes'],
                   output_us=frame['output_end_us'] - frame['output_start_us'],
                   write_us=frame['write_total_us'], flush_us=frame['flush_total_us'],
                   **events[k], **drain(run, intervals, k, events[k]))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('runs', type=Path, nargs='+')
    for path in parser.parse_args().runs:
        for row in analyze(path):
            print(json.dumps(row))
