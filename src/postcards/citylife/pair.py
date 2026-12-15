"""python3 pair.py BEFORE/comparison AFTER/comparison NEW_DIR --seed PRIVATE_SEED

Capture both revisions with comparison_sheets and the same HOST/BUILD tags.
Share only NEW_DIR/blind. Record identification, path, mistakes and confusing
frames by pair/side/frame before consulting private.tsv. Use trusted ANSI only.
"""
import argparse
import csv
import hashlib
from pathlib import Path
from tempfile import TemporaryDirectory


def crop(data, w, h, panel):
    # sheet() encodes two vertical pixels per cell, no gutters or scaling.
    header = f"P6\n{3*w} {5*h}\n255\n".encode()
    if not data.startswith(header) or len(data) != len(header) + 45*w*h:
        raise ValueError("bad 3x5 PPM")
    row, col = divmod(panel - 1, 3)
    start = len(header) + (row*h*3 + col)*w*3
    return f"P6\n{w} {h}\n255\n".encode() + b''.join(
        data[i:i+3*w] for i in range(start, start + h*9*w, 9*w))


def pair(roots, out, seed):
    if out.exists():
        raise FileExistsError(out)
    revisions = [(r / 'revision').read_text().strip() for r in roots]
    if not all(revisions) or revisions[0] == revisions[1]:
        raise ValueError('need two distinct tagged captures')
    for name in ('contract', 'key.tsv'):
        a, b = [(r / name).read_bytes() for r in roots]
        if not a or a != b:
            raise ValueError(f'missing or mismatched {name}')
    with (roots[0] / 'key.tsv').open() as f:
        fields, *rows = csv.reader(f, delimiter='\t')
    expected = [(f'{s:02}', f'{p:02}') for s in range(1, 31) for p in range(1, 16)]
    if [tuple(row[:2]) for row in rows] != expected:
        raise ValueError('incomplete or unordered comparison matrix')

    # A stable shuffle independent of Python's random implementation. Keep
    # both render modes and all three samples of a ride on the same side.
    def rank(i):
        return hashlib.sha256(f'{seed}:{i}'.encode()).digest()

    groups = sorted((i for i in range(len(rows)) if i % 15 < 13), key=rank)
    with TemporaryDirectory(dir=out.parent) as tmp:
        staging = Path(tmp)
        with (staging / 'private.tsv').open('w') as f:
            key = csv.writer(f, delimiter='\t', lineterminator='\n')
            key.writerow(['pair', 'side', 'frame', 'revision', *fields])
            for number, i in enumerate(groups, 1):
                folder = staging / 'blind' / f'{number:03}'
                folder.mkdir(parents=True)
                for side, letter in enumerate('AB'):
                    index = side ^ (rank(i)[-1] & 1)
                    root = roots[index]
                    sheet = rows[i][0]
                    data = (root / f'{sheet}.ppm').read_bytes()
                    for j in range(3 if i % 15 == 12 else 1):
                        row = rows[i+j]
                        panel, w, h = int(row[1]), int(row[5]), int(row[6])
                        image = crop(data, w, 2*h, panel)
                        glyph = (root / sheet / f'{panel:02}.ansi').read_bytes()
                        if glyph.count(b'\x1b[38;2;') != w*h or glyph.count(b'\x1b[0m\n') != h:
                            raise ValueError(f'bad glyph frame {root}/{sheet}/{panel}')
                        stem = folder / f'{letter}{j+1}'
                        stem.with_suffix('.ppm').write_bytes(image)
                        stem.with_suffix('.ansi').write_bytes(glyph)
                        key.writerow([folder.name, letter, j+1, revisions[index], *row])
        staging.rename(out)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('before', type=Path)
    parser.add_argument('after', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--seed', required=True)
    args = parser.parse_args()
    pair([args.before, args.after], args.output, args.seed)
