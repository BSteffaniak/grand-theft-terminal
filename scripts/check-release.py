"""Exercise a trusted local release in a disposable home, never an operator world."""

from contextlib import contextmanager, chdir
import hashlib
import io
import json
import os
from pathlib import Path
import re
import secrets
import select
import shutil
import subprocess
import sys
import tarfile
import tempfile
import termios
import time

CLIENT = 'gtt/bin/gtt'
SERVER = 'gtt/bin/gtt-server'
LEGACY = Path(__file__).resolve().parents[1] / 'src/store/fixtures/6876484.gtt'


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def install(archive):
    data = archive.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    check(Path(str(archive) + '.sha256').read_text() == f'{digest}  {archive.name}\n',
          'archive checksum mismatch')
    expected = [CLIENT, SERVER, 'gtt/BUILD.txt', 'gtt/README.md', 'gtt/NET.md', 'gtt/RELEASE.md',
                'gtt/ARCHITECTURE.md', 'gtt/JOBS.md', 'gtt/LANES.md', 'gtt/NATIVE.md',
                'gtt/PLACES.md', 'gtt/PLAN.md', 'gtt/RAIL.md', 'gtt/TERRAIN.md',
                'gtt/src/client/CONTROLS.md', 'gtt/src/client/MOUSE.md']
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        check(sorted(tar.getnames()) == sorted(expected) and all(m.isfile() for m in tar),
              'unexpected package contents')
        tar.extractall(filter='data')
    for link in re.findall(r'\]\(([^)#]+)', Path('gtt/README.md').read_text()):
        if '://' not in link:
            check(f'gtt/{link}' in expected, f'missing packaged guide: {link}')
    print('Installed', digest, Path('gtt/BUILD.txt').read_text(), sep='\n')


def run(*args, failure=None):
    result = subprocess.run(args, capture_output=True, text=True, timeout=30)
    if failure:
        check(result.returncode > 0 and failure in result.stderr, f'{args}: {result.stderr}')
    else:
        check(result.returncode == 0, f'{args}: {result.stderr}')


@contextmanager
def child(*args, **streams):
    with subprocess.Popen(args, start_new_session=True, **streams) as process:
        try:
            yield process
            check(process.wait(timeout=15) == 0, f'{args}: exit {process.returncode}')
        finally:
            if process.poll() is None:
                process.kill()


def terminal(*args):
    master, slave = os.openpty()
    with os.fdopen(master, 'rb', buffering=0), os.fdopen(slave, 'wb', buffering=0):
        termios.tcsetwinsize(slave, (40, 120))
        with child(CLIENT, *args, stdin=slave, stdout=slave) as process:
            deadline = time.monotonic() + 30
            painted = 0
            sent_quit = False
            while process.poll() is None:
                check(time.monotonic() < deadline, f'client timed out: {args}')
                if select.select([master], [], [], 0.1)[0]:
                    painted += len(os.read(master, 65536))
                    if not sent_quit and painted >= 4096:
                        os.write(master, b'\x03')  # Ctrl+C; keep draining until exit
                        sent_quit = True
            check(sent_quit, 'client did not paint')


def host(world, *options):
    stop = world / 'STOP'
    with child(SERVER, 'server', '127.0.0.1:0', '--world', world, *options,
               stderr=subprocess.PIPE) as process:
        check(select.select([process.stderr], [], [], 15)[0], 'server startup timed out')
        line = process.stderr.readline().decode()
        ready = re.match(r'GTT listening on (127\.0\.0\.1:\d+) · 16 seats', line)
        check(ready, f'unexpected server startup: {line}')
        try:
            terminal('join', ready[1], '--split')
        finally:
            stop.touch()
    check(not stop.exists(), 'shutdown request not consumed')


def roundtrip(world, restored, backup):
    run(SERVER, 'backup', backup, '--world', world)
    check(not backup.stat().st_mode & 0o077, 'backup not private')
    saved = backup.read_bytes()
    run(CLIENT, 'restore', backup, '--world', restored)
    Path('bad.gtt').write_bytes(saved[:-1] + bytes([saved[-1] ^ 1]))
    run(SERVER, 'restore', 'bad.gtt', '--world', restored, failure='checksum mismatch')
    run(CLIENT, 'backup', 'again.gtt', '--world', restored)
    check(Path('again.gtt').read_bytes() == saved, 'checkpoint changed across restore')
    return json.loads(saved[4:-8])


def drill():
    run(CLIENT, 'verify-world')
    run(SERVER, 'play', failure='rebuild with --features client')
    run(SERVER, 'server', failure='set GTT_TOKEN')
    terminal('play', '--split')
    local = roundtrip('.gtt/local', 'local-copy', Path('local.gtt'))
    check(local['tick'] > 0 and len(local['players']) == 2, 'missing split save')
    terminal('play', '--world', 'local-copy', '--split')
    print('PASS client split save, restore, corrupt input rejection and reopen')

    world, restored = Path('.gtt/server'), Path('server-copy')
    os.environ.update(GTT_TOKEN=secrets.token_hex(32), GTT_ID='seat.id')
    host(world)
    saved = roundtrip(world, restored, Path('host.gtt'))
    check(not saved['pvp'] and len(saved['players']) == 2, 'unexpected hosted state')
    for name in ('server.key', 'server.der'):
        check(not (restored / name).exists(), 'TLS material in checkpoint')
        shutil.copy2(world / name, restored / name)
    host(restored, '--locked-roster')
    run(SERVER, 'backup', 'resumed.gtt', '--world', restored)
    resumed = json.loads(Path('resumed.gtt').read_bytes()[4:-8])
    check(resumed['tick'] > saved['tick'] and len(resumed['players']) == 2,
          'restored host did not resume')
    print('PASS token required, loopback TLS, split join, STOP, restore and locked rejoin')

    original = LEGACY.read_bytes()
    Path('rollback.gtt').write_bytes(original)
    run(SERVER, 'restore', 'rollback.gtt', '--world', 'upgrade')
    run(CLIENT, 'backup', 'new.gtt', '--world', 'upgrade')
    upgraded = Path('new.gtt').read_bytes()
    check(upgraded[:4] == Path('local.gtt').read_bytes()[:4] != original[:4]
          and json.loads(upgraded[4:-8])['tick'] == 330
          and Path('rollback.gtt').read_bytes() == original, 'legacy migration failed')
    print('PASS legacy fixture upgrade with unchanged rollback input')


if __name__ == '__main__':
    archive = Path(sys.argv[1]).absolute()
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as home, chdir(home):
        os.environ.clear()
        os.environ.update(HOME=home, TMPDIR=home, TERM='xterm-256color', COLORTERM='truecolor')
        install(archive)
        drill()
