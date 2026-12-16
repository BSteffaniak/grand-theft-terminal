#!/usr/bin/env python3
"""Compare two archived GTT target trees (or matching subtrees), read-only.

python3 scripts/verification/visuals.py BEFORE AFTER NEW_DIR

Exit 0 for exact matches, 1 for differences, 2 for invalid input or I/O.
summary.json indexes native P6 contact sheets: baseline | candidate | 4x
absolute RGB difference. Rows are one-based, row-major panels, not cells.
Unknown PPMs are single views. Compare ANSI and text verbatim, never render
escape sequences. Ignore derived PNGs and timing samples; record revision
labels without requiring equality. This checks parity, not capture coverage
against a fixed release manifest or subjective visual quality.
"""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import sys
from collections import Counter


# Columns, rows from src/postcards.rs and src/postcards/citylife*.rs.
GRIDS = {
    'postcards': (2, 6), 'strides': (4, 2), 'threshold': (4, 4),
    'regional': (3, 3), 'public-space': (3, 3), '72550': (1, 3),
    'ordinary-walk': (5, 6), 'landmark-walk': (5, 6),
}
RECOGNITION = re.compile(r'(.+)-(\d+)x(\d+)-[12]p')


def grid(path, keys):
    stem = path.stem
    if stem.isdigit() and (path.parent.name in ('reference', 'comparison') or
                           (path.parent / 'key.tsv', stem, 1) in keys):
        reference = path.parent.name == 'reference' or 'occupied' in keys.get(
            (path.parent / 'key.tsv', stem, 1), {})
        return (7, 2) if reference else (3, 5)
    if RECOGNITION.fullmatch(stem):
        return 3, 4
    if stem.startswith('calibration-'):
        return 3, 2
    if stem.startswith('addresses-'):
        return 4, 6
    if re.fullmatch(r'(street|exterior|interior|skyline)-(day|night)|replay-.+', stem):
        return 3, 6
    return GRIDS.get(stem, (1, 1))


def ppm(path):
    data = path.read_bytes()
    # Consume exactly the producer's final newline. RGB can start with whitespace.
    header = re.match(rb'P6\n([0-9]+) ([0-9]+)\n255\n', data)
    if not header:
        raise ValueError(f'{path}: expected GTT P6 W H 255 header')
    w, h = map(int, header.groups())
    if not w or not h or len(data) != header.end() + 3*w*h:
        raise ValueError(f'{path}: invalid raster length for {w}x{h}')
    return w, h, data[header.end():], hashlib.sha256(data).hexdigest()


def crop(image, cols, rows, index):
    width, height, data, _ = image
    w, h = width // cols, height // rows
    row, col = divmod(index, cols)
    start = 3 * (row*h*width + col*w)
    return b''.join(data[i:i+3*w] for i in range(start, start+3*width*h, 3*width))


def luma(rgb):
    return (2126*sum(rgb[::3]) + 7152*sum(rgb[1::3]) + 722*sum(rgb[2::3])) / (10000*(len(rgb)//3))


def metrics(a, b, w):
    """BT.709 luma in code values. A constant RGB offset leaves edges intact.

    Structural error = mean absolute change in signed horizontal and vertical
    RGB gradients, counting only edges inside the panel (not sheet seams).
    """
    before = luma(a)
    after = before if a == b else luma(b)
    result = dict(baseline_luma=round(before, 6), candidate_luma=round(after, 6),
                  luma_delta=round(after-before, 6), changed_pixels=0,
                  rgb_mae=0, gradient_mae=0, max_channel_delta=0)
    if a != b:
        delta = [y-x for x, y in zip(a, b)]
        stride = 3*w
        vertical = sum(abs(x-y) for x, y in zip(delta, delta[stride:]))
        horizontal = sum(abs(delta[i]-delta[i-3]) for i in range(3, len(delta))
                         if i % stride >= 3)
        edges = len(delta)*2 - stride - len(delta)//w
        result.update(changed_pixels=sum(any(delta[i:i+3]) for i in range(0, len(delta), 3)),
                      rgb_mae=round(sum(map(abs, delta))/len(delta), 6),
                      gradient_mae=round((vertical+horizontal)/max(edges, 1), 6),
                      max_channel_delta=max(map(abs, delta)))
    return result


def read_keys(path, relative, keys):
    with path.open(encoding='utf8', newline='') as f:
        reader = csv.DictReader(f, delimiter='\t' if path.suffix == '.tsv' else ',')
        fields = reader.fieldnames or []
        if path.name in ('threshold.csv', 'approaches.csv'):
            # No frame column: the producer writes ordinary then landmark,
            # six sites per sheet, five samples per site (site names repeat).
            for i, row in enumerate(reader):
                if None in row or not all(row.values()):
                    raise ValueError(f'{path}:{reader.line_num}: malformed trace')
                group, panel = 'threshold', i+1
                if path.name == 'approaches.csv':
                    group = 'ordinary-walk' if i < 30 else 'landmark-walk'
                    panel = i % 30 + 1
                if (relative, group, panel) in keys:
                    raise ValueError(f'{path}: excess trace rows')
                keys[relative, group, panel] = row
            return
        if 'panel' in fields:
            group, number = ('sheet' if 'sheet' in fields else 'case'), 'panel'
        elif 'frame' in fields:
            group, number = 'sheet', 'frame'
        else:
            return  # crossing/key.tsv is a free-form trace; compare its hash.
        if group not in fields or len(set(fields)) != len(fields):
            raise ValueError(f'{path}: bad key header')
        for row in reader:
            if None in row or not all(row.values()) or not row[number].isdecimal():
                raise ValueError(f'{path}:{reader.line_num}: malformed row')
            panel = int(row[number]) + (number == 'frame')
            key = relative, row[group], panel
            if panel < 1 or key in keys:
                raise ValueError(f'{path}:{reader.line_num}: duplicate or invalid panel {panel}')
            keys[key] = row
        if reader.line_num < 2:
            raise ValueError(f'{path}: no keys')


def catalog(root):
    hashes, revisions, keys = {}, {}, {}
    images = set()

    def fail(error):
        raise error

    for folder, dirs, files in os.walk(root, onerror=fail):
        dirs.sort()
        for name in sorted(files):
            path = Path(folder) / name
            rel = path.relative_to(root)
            if path.suffix == '.ppm':
                images.add(rel)
            elif name == 'revision':
                revisions[str(rel)] = path.read_text(encoding='utf8').strip()
            elif (name in ('contract', 'key.tsv') or path.suffix in ('.csv', '.ansi')
                  or (name.startswith(('atlas-', 'calibration-')) and name.endswith('.txt'))):
                if name in ('key.tsv', 'inspection.csv', 'threshold.csv', 'approaches.csv'):
                    read_keys(path, rel, keys)
                hashes[str(rel)] = hashlib.sha256(path.read_bytes()).hexdigest()
    return images, hashes, revisions, keys


def differences(left, right):
    for key in sorted(left.keys() | right.keys()):
        if left.get(key) != right.get(key):
            yield key, 'added' if key not in left else 'missing' if key not in right else 'changed'


class Contacts:
    """Write bounded pages; JSON supplies row labels and exact crop bounds."""
    def __init__(self, out, name):
        self.out, self.name = out, name
        self.page = 0
        self.rows = []

    def add(self, record, w, h, a, b):
        self.rows.append((record, w, h, a, b))
        if len(self.rows) == 12:
            self.flush()

    def flush(self):
        if not self.rows:
            return
        self.page += 1
        name = f'{self.name}-{self.page:03}.ppm'
        step = max(row[1] for row in self.rows) + 2
        width = 3*step - 2
        height = sum(row[2]+2 for row in self.rows) - 2
        with (self.out / name).open('xb') as f:
            f.write(f'P6\n{width} {height}\n255\n'.encode())
            y = 0
            for record, w, h, a, b in self.rows:
                if y:
                    f.write(b'\x33' * (6*width))
                record['contact'] = dict(file=name, y=y, column_step=step)
                diff = bytes(min(255, 4*abs(x-z)) for x, z in zip(a, b))
                for i in range(0, len(a), 3*w):
                    line = bytearray(b'\x33' * (3*width))
                    for col, data in enumerate((a, b, diff)):
                        x = col*3*step
                        line[x:x+3*w] = data[i:i+3*w]
                    f.write(line)
                y += h+2
        self.rows.clear()


def compare(before, after, out):
    for root in (before, after):
        if not root.is_dir() or root.resolve() in out.resolve().parents:
            raise ValueError(f'need a capture directory and separate output: {root}')
    a, left, rev_a, keys_a = catalog(before)
    b, right, rev_b, keys_b = catalog(after)
    if not a and not b:
        raise ValueError('no PPM captures')
    out.mkdir(parents=True, exist_ok=False)
    changed, controls = Contacts(out, 'changed'), Contacts(out, 'control')
    views, files = [], []
    key_changes = [dict(file=str(k[0]), group=k[1], panel=k[2], status=status,
                        baseline=keys_a.get(k), candidate=keys_b.get(k))
                   for k, status in differences(keys_a, keys_b)]
    panel_keys = {**keys_b, **keys_a}
    for path in sorted(a | b):
        images = []
        for root, paths, hashes in ((before, a, left), (after, b, right)):
            if path in paths:
                image = ppm(root / path)
                hashes[str(path)] = image[3]
                images.append(image)
        if len(images) == 1:
            files.append(dict(file=str(path), status='missing' if path in a else 'added'))
            continue
        x, z = images
        cols, rows = grid(path, panel_keys)
        if x[:2] != z[:2]:
            files.append(dict(file=str(path), status='resized', baseline=x[:2], candidate=z[:2]))
            continue
        if x[3] != z[3] and x[2] == z[2]:
            files.append(dict(file=str(path), status='header'))
        if x[0] % cols or x[1] % rows:
            raise ValueError(f'{path}: expected {cols}x{rows} grid')
        w, h = x[0]//cols, x[1]//rows
        match = RECOGNITION.fullmatch(path.stem)
        group = match[1] if match else path.stem
        if path.stem.isdigit() or match:
            table = path.parent / 'key.tsv'
        elif group == 'threshold':
            table = path.parent / 'threshold.csv'
        elif group in ('ordinary-walk', 'landmark-walk'):
            table = path.parent / 'approaches.csv'
        else:
            table = path.parent / 'inspection.csv'
        contract = str(path.parent / 'contract')
        used_control = False
        for i in range(cols*rows):
            key = table, group, i+1
            first, second = keys_a.get(key), keys_b.get(key)
            glyph = str(path.with_suffix('') / f'{i+1:02}.ansi')
            p, q = (crop(img, cols, rows, i) for img in images)
            reasons = []
            if p != q:
                reasons.append('pixels')
            if left.get(contract) != right.get(contract):
                reasons.append('contract')
            if first != second:
                reasons.append('key')
            if left.get(glyph) != right.get(glyph):
                reasons.append('glyph')
            record = dict(file=str(path), panel=i+1, width=w, height=h,
                          changes=reasons, **metrics(p, q, w))
            if first or second:
                record['key'] = first or second
            views.append(record)
            if reasons:
                changed.add(record, w, h, p, q)
            elif not used_control:
                controls.add(record, w, h, p, q)
                used_control = True
    changed.flush()
    controls.flush()
    for path, status in differences(left, right):
        if not path.endswith('.ppm'):
            files.append(dict(file=path, status=status))
    counts = Counter(pixels=0, key=0, glyph=0, contract=0)
    counts.update(reason for view in views for reason in view['changes'])
    counts.update(baseline=len(a), candidate=len(b), compared_views=len(views),
                  changed_views=sum(bool(v['changes']) for v in views),
                  file_issues=len(files), key_issues=len(key_changes))
    status = 'different' if files or key_changes or counts['changed_views'] else 'equal'
    report = dict(status=status, counts=counts, files=files, key_changes=key_changes,
                  views=views, columns=['baseline', 'candidate', 'abs_diff_x4'],
                  revisions=dict(baseline=rev_a, candidate=rev_b),
                  sha256=dict(baseline=left, candidate=right))
    with (out / 'summary.json').open('x', encoding='utf8') as f:
        json.dump(report, f, indent=2, sort_keys=True)
        f.write('\n')
    print(json.dumps(dict(status=status, counts=counts), sort_keys=True))
    return int(status != 'equal')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for arg in ('baseline', 'candidate', 'output'):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    try:
        sys.exit(compare(args.baseline, args.candidate, args.output))
    except (OSError, ValueError, csv.Error) as error:
        parser.error(str(error))
