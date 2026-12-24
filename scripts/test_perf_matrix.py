"""Synthetic single-binary captures only; never launch a game or PTY."""
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

if __package__:
    from . import perf_matrix as matrix, perf_pty as pty
else:
    import perf_matrix as matrix, perf_pty as pty


def capture(cmd, **kwargs):
    binary = Path(cmd[2])
    out = Path(cmd[cmd.index('--out')+1])
    idle = '--idle' in cmd
    scenario = 'idle' if idle else 'mixed'
    (out / '01-A').mkdir(parents=True)
    pty.save(out / 'manifest.json', dict(
        binaries={'A': dict(path=str(binary), sha256=pty.digest(binary))},
        harness_sha256=pty.digest(Path(cmd[1])), idle=idle, scenario=scenario,
        seconds=2, repeat=1, env=dict(pty.ENV, GTT_PRESENT_HZ='30'),
        independent_reader=True, memory_capture=True, reader_timing=True))
    events = [dict(action=a, planned_ns=t*pty.MS, sent_ns=t*pty.MS) for t, a in pty.trace(2, idle)]
    times = [0, 33333333, 66666667, 166666667, 1000000000, 1100000000, 1200000000]
    gaps = [b-a for a, b in zip(times, times[1:])]
    i = int(out.name.split('-')[1])-1
    cpu = ([1, 2, 50, 51] if binary.name == 'A' else [2, 3, 4, 52])[i]
    metrics = dict(frames=7, fps=3.5, frame_bytes=70, bytes_per_s=35, over_100ms=1,
                   cpu_pct=cpu, **pty.cadence(gaps))
    pty.save(out / '01-A/run.json', dict(scenario=scenario, seconds=2, present_hz=30, exit_code=0,
             origin_ns=0, events=events, metrics=metrics, cpu_pct=cpu, gaps_ns=gaps,
             frames=[[10*i, 10*i+10, t] for i, t in enumerate(times)]))
    return subprocess.CompletedProcess(cmd, 0)


class MatrixTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.out = Path(tmp.name) / 'matrix'
        self.paths = [Path(tmp.name) / arm for arm in 'ABCD']
        for path in self.paths:
            path.write_text(path.name)
            path.chmod(0o700)
        self.enterContext(patch.object(matrix.os, 'getloadavg', return_value=(1, 2, 3)))
        self.enterContext(patch.object(matrix.sys, 'stdout'))
        self.enterContext(patch.object(matrix.sys, 'stderr'))
        self.launch = self.enterContext(patch.object(subprocess, 'run', side_effect=capture))

    def test_orders_and_paired_report(self):
        matrix.collect(self.out, self.paths, 2, 4)
        calls = [call.args[0] for call in self.launch.call_args_list]
        self.assertEqual(''.join(Path(c[2]).name for c in calls), 'ABDCBCADCDBADACB'*2)
        for i, cmd in enumerate(calls):
            self.assertEqual('--idle' in cmd, i < 16)
            self.assertEqual(cmd[5:14], ['--seconds', '2', '--repeat', '1', '--present-hz', '30',
                                        '--independent-reader', '--memory-capture', '--reader-timing'])
        result = matrix.report(self.out)
        self.assertEqual(len(result['samples']), 32)
        (self.out / 'extra').mkdir()
        with self.assertRaisesRegex(ValueError, 'unexpected'):
            matrix.report(self.out)
        for summary in result['summary'].values():
            self.assertEqual(summary['paired_medians']['B_minus_A']['cpu_pct'], 1)
            totals = summary['totals']['A']
            self.assertEqual(totals['intervals'], 24)
            self.assertEqual(totals['over_30hz'], 20)
            self.assertEqual(totals['over_100ms'], 4)
            self.assertAlmostEqual(totals['over_30hz_pct'], 100 * 20 / 24)
            row = summary['medians']['A']
            self.assertEqual(row['over_30hz'], 5)
            self.assertEqual(row['over_30hz_pct'], 500/6)
            self.assertEqual(row['over_100ms'], 1)
            self.assertAlmostEqual(row['p99_excess_30hz_us'], (833333333 - pty.NS/30)/1000)
            self.assertAlmostEqual(row['excess_30hz_ms'], 1000.0000003333333)
        with self.assertRaises(FileExistsError):
            matrix.collect(self.out, self.paths, 2, 4)

    def test_failure_and_missing_or_duplicate_attempt(self):
        self.launch.side_effect = [subprocess.CompletedProcess([], rc) for rc in [9]+[0]*31]
        with patch.object(matrix.sys, 'argv', ['perf_matrix.py', *map(str, self.paths), '--out', str(self.out)]):
            with self.assertRaises(SystemExit):
                matrix.main()
        self.assertFalse((self.out / 'report.json').exists())
        journal = self.out / 'attempts.jsonl'
        rows = [json.loads(line) for line in journal.read_text().splitlines()]
        self.assertEqual(len(rows), 32)
        self.assertEqual(rows[0]['argv'][6], '32')
        self.assertEqual(rows[0]['rc'], 9)
        self.assertEqual(rows[0]['load_before'], [1, 2, 3])
        with self.assertRaisesRegex(ValueError, 'idle-001-A'):
            matrix.report(self.out)
        for bad in (rows[1:], [rows[1], *rows[1:]]):
            journal.write_text('\n'.join(map(json.dumps, bad)))
            with self.assertRaisesRegex(ValueError, 'attempts'):
                matrix.report(self.out)

    def test_invalid_plan_and_capture(self):
        for seconds, rounds in [(1, 4), (2, 0), (2, 3), (2, 4.0)]:
            with self.assertRaises(ValueError):
                matrix.plan(seconds, rounds)
        matrix.collect(self.out, self.paths, 2, 4)
        path = self.out / 'idle-001-A/01-A/run.json'
        original = path.read_text()
        for key, value in [('seconds', 3), ('exit_code', 1), ('frames', 8), ('over_30hz', 6)]:
            run = json.loads(original)
            (run if key in ('seconds', 'exit_code') else run['metrics'])[key] = value
            pty.save(path, run)
            with self.assertRaises(ValueError):
                matrix.report(self.out)
        path.write_text(original)
        manifest = self.out / 'idle-001-A/manifest.json'
        child = json.loads(manifest.read_text())
        child['binaries']['A']['sha256'] = 'changed'
        pty.save(manifest, child)
        with self.assertRaisesRegex(ValueError, 'binaries'):
            matrix.report(self.out)
