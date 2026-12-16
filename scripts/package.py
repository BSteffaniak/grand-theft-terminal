"""Build both host executables and wrap only the release allowlist."""

import gzip
import hashlib
import io
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def revision(repo):
    git = ['git', '--no-optional-locks', '-C', repo]
    if subprocess.check_output([*git, 'status', '--porcelain', '-uall']):
        raise SystemExit(f'Clean or commit changes in {repo} before packaging')
    return subprocess.check_output([*git, 'rev-parse', 'HEAD'], text=True).strip()


def provenance():
    return (f'gtt {revision(ROOT)}\nbmux {revision(ROOT.parent / "bmux")}\n'
            f'Cargo.lock sha256 {hashlib.sha256(Path("Cargo.lock").read_bytes()).hexdigest()}\n'
            + subprocess.check_output(['cargo', '-V'], text=True)
            + subprocess.check_output(['rustc', '-Vv'], text=True)).encode()


def build(target, *features):
    subprocess.run(['cargo', 'build', '--release', '--locked', '--offline',
                    '--bin', 'gtt', *features], check=True)
    # The next Cargo invocation replaces the same executable.
    return (target / 'release/gtt').read_bytes()


def main():
    target = Path(os.environ['CARGO_TARGET_DIR']).resolve()
    os.environ['CARGO_TARGET_DIR'] = str(target)
    os.chdir(ROOT)
    if os.getenv('CARGO_BUILD_TARGET'):
        raise SystemExit('Unset CARGO_BUILD_TARGET for a host release')
    files = {'BUILD.txt': provenance(), 'bin/gtt': build(target),
             'bin/gtt-server': build(target, '--no-default-features')}
    for name in ('README.md', 'NET.md', 'RELEASE.md', 'ARCHITECTURE.md',
                 'INTERIORS.md', 'data/landmark-sites.in', 'JOBS.md',
                 'LANES.md', 'NATIVE.md', 'PLACES.md', 'PLAN.md', 'RAIL.md', 'TERRAIN.md',
                 'src/client/CONTROLS.md', 'src/client/MOUSE.md'):
        files[name] = Path(name).read_bytes()
    # Keep developer references readable without distributing Rust sources.
    files['ARCHITECTURE.md'] = re.sub(rb'\[[^]]+\]\((src/world/[^)]+\.rs)\)',
                                      rb'`\1`', files['ARCHITECTURE.md'])
    files['README.md'] = (b'> **Terminal package:** Start with [RELEASE.md](RELEASE.md) for '
                          b'installed commands. Cargo, verification and native mode require '
                          b'a source checkout.\n\n' + files['README.md'])
    if files['BUILD.txt'] != provenance():
        raise SystemExit('Sources or toolchain changed during build')

    dist = target / 'dist'
    dist.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dist) as tmp:
        archive = Path(tmp) / 'gtt.tar.gz'
        with archive.open('wb') as out, gzip.GzipFile(
            filename='', mode='wb', fileobj=out, mtime=0, compresslevel=9
        ) as gz, tarfile.open(fileobj=gz, mode='w', format=tarfile.USTAR_FORMAT) as tar:
            for name, data in sorted(files.items()):
                info = tarfile.TarInfo('gtt/' + name)  # zero uid, gid and mtime
                info.mode = 0o755 if name.startswith('bin/') else 0o644
                info.size = len(data)
                tar.addfile(info, io.BytesIO(data))
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        sidecar = archive.with_suffix('.gz.sha256')
        sidecar.write_text(f'{digest}  {archive.name}\n')
        archive.replace(dist / archive.name)
        sidecar.replace(dist / sidecar.name)
        print(digest, dist / archive.name)


if __name__ == '__main__':
    main()
