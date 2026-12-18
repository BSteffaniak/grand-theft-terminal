#!/usr/bin/env python3
"""Package atlas.json as a standalone map and export its canvas with local Chrome."""

import argparse
import base64
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


PRESETS = ('roads', 'elevation', 'footprints', 'full')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    root = parser.parse_args().directory.resolve()
    atlas = (root / 'atlas.json').read_text(encoding='utf-8')
    template = Path(__file__).with_suffix('.html').read_text(encoding='utf-8')
    page = root / 'index.html'
    page.write_text(template.replace('__ATLAS__', atlas.replace('<', r'\u003c')), encoding='utf-8')

    chrome = (os.getenv('CHROME') or shutil.which('google-chrome') or shutil.which('chromium')
              or '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
    # Export one town at a time to bound the size of the serialized DOM.
    towns = json.loads(atlas)['towns']
    del atlas
    used = set()
    with tempfile.TemporaryDirectory() as profile:
        for index, (name, _, _) in enumerate(towns):
            slug = re.sub(r'[^a-z0-9]+', '-', name.lower()).strip('-') or 'town'
            while slug in used:
                slug += f'-{index}'
            used.add(slug)
            result = subprocess.run([
                chrome, '--headless', '--disable-gpu', '--disable-background-networking', '--no-first-run',
                '--disable-sync', '--disable-extensions', f'--user-data-dir={profile}',
                '--dump-dom', f'{page.as_uri()}#export={index}',
            ], capture_output=True, timeout=180)
            images = re.findall(rb'<pre>([A-Za-z0-9+/=]+)</pre>', result.stdout)
            if result.returncode or len(images) != len(PRESETS):
                error = re.search(rb'<output>(.*?)</output>', result.stdout, re.S)
                detail = error[1] if error else result.stderr[-1500:]
                raise SystemExit(f'Chrome export failed for {name}: {detail.decode(errors="replace")}')
            for preset, data in zip(PRESETS, images):
                (root / f'{slug}-{preset}.png').write_bytes(base64.b64decode(data, validate=True))
            print(f'{name}: {slug}-{{{",".join(PRESETS)}}}.png', flush=True)


if __name__ == '__main__':
    main()
