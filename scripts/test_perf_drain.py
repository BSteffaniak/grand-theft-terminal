import unittest

if __package__:
    from . import perf_drain, perf_trace
else:
    import perf_drain, perf_trace


class DrainTests(unittest.TestCase):
    def setUp(self):
        self.run_data = dict(reads=[[5, 10], [7, 30], [11, 50], [15, 60]],
                             frames=[[0, 5, 10], [5, 12, 60], [12, 15, 60]],
                             reader_timing=[[1, 12, 4], [14, 33, 10],
                                            [39, 52, 8], [53, 70, 2]],
                             read_timing=[[5, 6], [24, 25], [44, 46], [55, 56]])

    def split(self, k):
        run = self.run_data
        frames = [dict(tick=i, presentation=i, bytes=b-a)
                  for i, (a, b, _) in enumerate(run['frames'])]
        event = perf_trace.pty_events(run, frames, False)[k]
        return perf_drain.drain(run, list(perf_drain.phases(run)), k, event)

    def test_excludes_first_wait_and_final_write_counts_retry_wait_once(self):
        row = self.split(1)
        self.assertEqual(row.pop('worst_pause'), dict(bytes_before=2, post_ns=3, loop_ns=3,
                                                     select_ns=8, dispatch_ns=2, read_ns=4))
        self.assertEqual(row, dict(first_ns=20, drain_ns=30,
                         post_ns=5, loop_ns=4, select_ns=10, dispatch_ns=3, read_ns=8,
                         max_post_ns=3, max_loop_ns=3, max_select_ns=8,
                         max_dispatch_ns=2, max_read_ns=4))

    def test_shared_single_read(self):
        self.assertFalse(any(self.split(2).values()))

    def test_reject_incomplete_or_impossible_timing(self):
        for row in ([32, 52, 12], [39, 52, 4], [39, 52, 12], [39, 49, 8]):
            self.run_data['reader_timing'][2] = row
            with self.assertRaisesRegex(ValueError, 'timestamps'):
                self.split(1)
        self.run_data['read_timing'].pop()
        with self.assertRaisesRegex(ValueError, 'complete'):
            self.split(1)
