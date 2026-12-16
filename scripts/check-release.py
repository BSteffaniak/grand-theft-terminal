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
FIXTURES = Path(__file__).resolve().parents[1] / 'src/store/fixtures'
CURRENT = b'GTT\x06'


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def install(archive):
    data = archive.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    check(Path(str(archive) + '.sha256').read_text() == f'{digest}  {archive.name}\n',
          'archive checksum mismatch')
    expected = [CLIENT, SERVER, 'gtt/BUILD.txt', 'gtt/README.md', 'gtt/NET.md', 'gtt/RELEASE.md',
                'gtt/ARCHITECTURE.md', 'gtt/INTERIORS.md', 'gtt/data/landmark-sites.in',
                'gtt/JOBS.md', 'gtt/LANES.md', 'gtt/NATIVE.md',
                'gtt/PLACES.md', 'gtt/PLAN.md', 'gtt/RAIL.md', 'gtt/TERRAIN.md',
                'gtt/src/client/CONTROLS.md', 'gtt/src/client/MOUSE.md']
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        check(sorted(tar.getnames()) == sorted(expected) and all(m.isfile() for m in tar),
              'unexpected package contents')
        tar.extractall(filter='data')
    for guide in Path('gtt').rglob('*.md'):
        for link in re.findall(r'\]\(([^)#]+)', guide.read_text()):
            if '://' not in link:
                target = os.path.normpath(guide.parent / link)
                check(target in expected, f'{guide}: missing packaged link: {link}')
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


@contextmanager
def host(world, *options):
    stop = world / 'STOP'
    with child(SERVER, 'server', '127.0.0.1:0', '--world', world, *options,
               stderr=subprocess.PIPE) as process:
        check(select.select([process.stderr], [], [], 15)[0], 'server startup timed out')
        line = process.stderr.readline().decode()
        ready = re.match(r'GTT listening on (127\.0\.0\.1:\d+) · 16 seats', line)
        check(ready, f'unexpected server startup: {line}')
        try:
            yield ready[1]
        finally:
            stop.touch()
    check(not stop.exists(), 'shutdown request not consumed')


def roundtrip(world, restored, backup):
    run(SERVER, 'backup', backup, '--world', world)
    check(not backup.stat().st_mode & 0o077, 'backup not private')
    saved = backup.read_bytes()
    check(saved.startswith(CURRENT), 'expected checkpoint v6')
    run(CLIENT, 'restore', backup, '--world', restored)
    Path('bad.gtt').write_bytes(saved[:-1] + bytes([saved[-1] ^ 1]))
    run(SERVER, 'restore', 'bad.gtt', '--world', restored, failure='checksum mismatch')
    Path('future.gtt').write_bytes(b'GTT\xff' + saved[4:])
    run(SERVER, 'restore', 'future.gtt', '--world', restored, failure='incompatible GTT checkpoint')
    again = backup.with_suffix('.again.gtt')
    run(CLIENT, 'backup', again, '--world', restored)
    check(again.read_bytes() == saved, 'checkpoint changed across restore')
    return json.loads(saved[4:-8])


def historical():
    for version, writer in enumerate(('6876484', '0d9355f', 'ac72c2c', '3ab7bbe'), start=1):
        upgrade(version, writer)
    upgrade(5, '943974a')
    upgrade(5, '5cae2a6')
    upgrade(6, '031adbd')
    print('PASS seven historical checkpoints, rider recovery and unchanged rollback inputs')


def upgrade(version, writer):
    original = (FIXTURES / f'{writer}.gtt').read_bytes()
    check(original[:4] == b'GTT' + bytes([version]), f'{writer}: unexpected fixture version')
    rollback = Path(f'{writer}.gtt')
    rollback.write_bytes(original)
    run(SERVER, 'restore', rollback, '--world', writer)
    current = Path(f'{writer}.new.gtt')
    run(CLIENT, 'backup', current, '--world', writer)
    upgraded = current.read_bytes()
    check(upgraded.startswith(CURRENT), f'{writer}: expected v6')
    game = json.loads(upgraded[4:-8])
    players, changes = game['players'], game['changes']
    check(game['tick'] == 330 and len(players) == 2 and players[0]['owned'] == [0]
          and all((p['cash'], p['score']) == (970, 2) for p in players)
          and changes.get('net:v1:' + '0' * 64) == 2, f'{writer}: lost progress or seats')
    if version < 5:
        check(players[1]['car'] == 0 and players[1]['pos'] == game['cars'][0]['pos'],
              f'{writer}: detached driver')
    elif writer == '943974a':
        check(changes['service/bus/0/load'] == 2
              and {changes[f'places:{i}:bus:seat'] for i in range(2)} == {0, 1},
              'Jade pair did not receive separate seats')
    else:
        check(changes['places:0:jade'] == changes['service/ferry/1'] == 0
              and changes['service/district/workshop'] == 5
              and changes['service/rooftop-market/setup'] == 0, f'{writer}: lost tickets or work')
    if version == 6:
        # Same-version restore preserves raw bytes; load repairs the missing slots in memory.
        check(upgraded == original, 'early v6 rewritten on restore')
        # Stop a paused host before riders can reach the next stop.
        with host(Path(writer), '--pause-when-empty', '--locked-roster'):
            pass
        run(SERVER, 'backup', 'paused.gtt', '--world', writer)
        paused = json.loads(Path('paused.gtt').read_bytes()[4:-8])
        slots = ('places:0:bus:seat', 'service/bus/slot/0', 'service/bus/slot/30')
        check(paused['tick'] == 330 and [paused['changes'][k] for k in slots] == [0, 11, 10],
              'early v6 transfer repair failed or paused clock advanced')
    check(rollback.read_bytes() == original, f'{writer}: rollback input changed')


def drill():
    for binary in (CLIENT, SERVER):
        run(binary, 'verify-world')
    run(SERVER, 'play', failure='rebuild with --features client')
    run(SERVER, 'server', failure='set GTT_TOKEN')
    terminal('play', '--split')
    local = roundtrip('.gtt/local', 'local-copy', Path('local.gtt'))
    check(local['tick'] > 0 and len(local['players']) == 2, 'missing split save')
    terminal('play', '--world', 'local-copy', '--split')
    run(SERVER, 'backup', 'reopened.gtt', '--world', 'local-copy')
    reopened = json.loads(Path('reopened.gtt').read_bytes()[4:-8])
    check(reopened['tick'] > local['tick'] and len(reopened['players']) == 2,
          'restored local game did not resume')
    print('PASS client split save, restore, corrupt input rejection and reopen')

    world, restored = Path('.gtt/server'), Path('server-copy')
    os.environ.update(GTT_TOKEN=secrets.token_hex(32), GTT_ID='seat.id')
    with host(world) as address:
        terminal('join', address, '--split')
    saved = roundtrip(world, restored, Path('host.gtt'))
    verifier = 'net:v1:' + hashlib.sha256(Path('seat.id').read_bytes()).hexdigest()
    check(not saved['pvp'] and len(saved['players']) == 2 and saved['changes'].get(verifier) == 2,
          'unexpected hosted state or split identity')
    for name in ('server.key', 'server.der'):
        check(not (restored / name).exists(), 'TLS material in checkpoint')
        shutil.copy2(world / name, restored / name)
    with host(restored, '--locked-roster', '--pause-when-empty') as address:
        terminal('join', address, '--split')
    run(SERVER, 'backup', 'resumed.gtt', '--world', restored)
    resumed = json.loads(Path('resumed.gtt').read_bytes()[4:-8])
    check(resumed['tick'] > saved['tick'] and len(resumed['players']) == 2
          and resumed['changes'].get(verifier) == 2,
          'restored host did not resume')
    print('PASS token required, loopback TLS, split join, STOP, restore and locked rejoin')

    historical()


if __name__ == '__main__':
    archive = Path(sys.argv[1]).absolute()
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as home, chdir(home):
        os.environ.clear()
        os.environ.update(HOME=home, TMPDIR=home, TERM='xterm-256color', COLORTERM='truecolor')
        install(archive)
        drill()
