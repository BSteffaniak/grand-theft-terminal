"""Run with python3 scripts/verification/test_visuals.py (no renderer needed)."""
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest


CLI = Path(__file__).with_name('visuals.py')


def write(root, name, data):
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def image(w, h, values):
    return f'P6\n{w} {h}\n255\n'.encode() + b''.join(bytes([v])*3 for v in values)


def snapshot(root):
    return {str(p.relative_to(root)): p.read_bytes() for p in root.rglob('*') if p.is_file()}


class Visuals(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.a, self.b = self.root / 'a', self.root / 'b'
        self.a.mkdir()
        self.b.mkdir()

    def check(self, code, output='report'):
        out = self.root / output
        result = subprocess.run([sys.executable, CLI, self.a, self.b, out],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, code, result.stderr)
        if code == 2:
            self.assertNotIn('Traceback', result.stderr)
            return result.stderr
        report = json.loads((out / 'summary.json').read_bytes())
        self.assertEqual(report['counts'], json.loads(result.stdout)['counts'])
        return report

    def test_parity_preserved_deterministic(self):
        for folder in (self.b, self.a):
            write(folder, 'revision', folder.name.encode())
            write(folder, 'costs.tsv', folder.name.encode())
            write(folder, 'nested/scene.ppm', image(2, 1, [10, 32]))
            write(folder, 'scene.ppm', image(1, 1, [35]))
        original = snapshot(self.root)
        report = self.check(0)
        self.assertEqual(report['status'], 'equal')
        self.assertEqual(report['counts']['compared_views'], 2)
        self.assertEqual(report['views'][0]['baseline_luma'], 21)
        self.assertIn('control-001.ppm', snapshot(self.root / 'report'))
        self.check(0, 'repeat')
        self.assertEqual(snapshot(self.root / 'report'), snapshot(self.root / 'repeat'))
        self.check(2)  # no clobber
        self.check(2, 'a/output')
        self.assertEqual(original, {k: v for k, v in snapshot(self.root).items()
                                    if k.startswith(('a/', 'b/'))})

    def test_brightness_and_equal_mean_structure(self):
        write(self.a, 'light.ppm', image(2, 1, [10, 20]))
        write(self.b, 'light.ppm', image(2, 1, [20, 30]))
        write(self.a, 'shape.ppm', image(1, 2, [0, 255]))
        write(self.b, 'shape.ppm', image(1, 2, [255, 0]))
        light, shape = self.check(1)['views']
        self.assertEqual((light['luma_delta'], light['gradient_mae']), (10, 0))
        self.assertEqual((shape['luma_delta'], shape['gradient_mae']), (0, 510))
        self.assertEqual(shape['changed_pixels'], 2)
        self.assertEqual(shape['rgb_mae'], 255)
        self.assertEqual(shape['contact']['y'], 3)
        page = (self.root / 'report/changed-001.ppm').read_bytes()
        self.assertTrue(page.startswith(image(10, 5, [10, 20, 51, 51, 20, 30, 51, 51, 40, 40])))

    def test_numbered_sheet_key_and_glyph_drift(self):
        for root in (self.a, self.b):
            rows = ['sheet\tpanel\tcase\tname\ttick\tw\th']
            for i in range(1, 16):
                if root == self.b and i == 5:
                    continue
                tick = 31 if root == self.b and i == 3 else 30
                rows.append(f'01\t{i:02}\tday\ttrain\t{tick}\t1\t1')
            write(root, 'comparison/key.tsv', '\n'.join(rows).encode())
            write(root, 'comparison/01/04.ansi', root.name.encode())
            write(root, 'comparison/01.ppm', image(3, 10, [0]*29 + [int(root == self.b)]))
        report = self.check(1)
        self.assertEqual([k['status'] for k in report['key_changes']], ['changed', 'missing'])
        self.assertEqual([(v['panel'], v['changes']) for v in report['views'] if v['changes']],
                         [(3, ['key']), (4, ['glyph']), (5, ['key']), (15, ['pixels'])])
        self.assertEqual(report['views'][14]['changed_pixels'], 1)
        self.assertEqual(report['views'][0]['contact']['file'], 'control-001.ppm')

    def test_recognition_and_inspection_indices(self):
        for root in (self.a, self.b):
            write(root, 'citylife/key.tsv', b'case\tpanel\tname\nwet-night\t12\tbus\n')
            write(root, 'citylife/wet-night-1x1-2p.ppm', image(3, 8, [0]*24))
            write(root, 'inspection.csv', b'sheet,frame,site\nstreet-day,0,Harbor\n')
            write(root, 'street-day.ppm', image(3, 6, [int(root == self.b)]*18))
        views = self.check(1)['views']
        self.assertEqual(views[11]['key']['name'], 'bus')
        self.assertEqual(views[12]['key']['site'], 'Harbor')
        self.assertEqual(views[-1]['contact']['file'], 'changed-002.ppm')

    def test_metadata_only_walk_drift(self):
        for root in (self.a, self.b):
            write(root, 'landmark-walk.ppm', image(5, 6, [0]*30))
            write(root, 'approaches.csv', b'site,tick\n' + b'shop,30\n'*30 +
                  (b'shop,31\n' if root == self.a else b'shop,32\n'))
        report = self.check(1)
        self.assertEqual(report['counts']['pixels'], 0)
        self.assertEqual(report['views'][0]['changes'], ['key'])
        self.assertEqual(report['key_changes'][0]['group'], 'landmark-walk')

    def test_inventory_metadata_and_resize(self):
        write(self.a, 'gone.ppm', image(1, 1, [0]))
        write(self.b, 'new.ppm', image(1, 1, [0]))
        write(self.a, 'size.ppm', image(2, 1, [0, 0]))
        write(self.b, 'size.ppm', image(1, 2, [0, 0]))
        write(self.a, 'threshold.csv', b'trace')
        issues = self.check(1)['files']
        self.assertEqual({x['file']: x['status'] for x in issues}, {
            'gone.ppm': 'missing', 'new.ppm': 'added', 'size.ppm': 'resized',
            'threshold.csv': 'missing'})

    def test_reject_invalid_inputs(self):
        self.check(2, 'empty')
        for i, data in enumerate([b'P3', image(1, 1, []), image(0, 1, []), image(1, 1, [0, 1])]):
            write(self.a, 'bad.ppm', data)
            self.assertIn('bad.ppm', self.check(2, f'bad{i}'))
        write(self.a, 'bad.ppm', image(1, 1, [1]))
        write(self.b, 'key.tsv', b'case\tpanel\nday\t01\nday\t1\n')
        self.assertIn('duplicate', self.check(2, 'dupe'))


if __name__ == '__main__':
    unittest.main()
