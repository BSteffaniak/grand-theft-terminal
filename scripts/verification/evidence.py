"""Verification inputs, checkout-local evidence and advisory reservations."""
from contextlib import contextmanager
import fcntl
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys

from libtest import STATE


def git(*args, cwd='.'):
    return subprocess.check_output(['git', *args], cwd=cwd)


def paths(raw):
    return [os.fsdecode(path) for path in raw.split(b'\0') if path]


def changed(base):
    # Include both sides of renames, index-only changes and unstaged reversals.
    commit = git('rev-parse', '--quiet', '--verify', '--end-of-options', base + '^{commit}').strip()
    flags = ('--name-only', '--no-renames', '-z')
    return sorted(set(paths(git('diff', '--cached', *flags, commit, '--'))
                      + paths(git('diff', *flags, '--'))
                      + paths(git('ls-files', '-z', '--others', '--exclude-standard'))))


def digest(obj):
    return hashlib.sha256(json.dumps(obj, sort_keys=True).encode()).hexdigest()


def checksum(path):
    with path.open('rb') as handle:
        return hashlib.file_digest(handle, 'sha256').hexdigest()


def tree(root):
    head = git('rev-parse', 'HEAD', cwd=root).decode().strip()
    # Hash all project files (including untracked inputs). For the much larger
    # sibling use HEAD plus the actual bytes of every changed/untracked path.
    if root == Path('.'):
        files = paths(git('ls-files', '-z', '--cached', '--others', '--exclude-standard'))
    else:
        files = paths(git('diff', '--name-only', '--no-renames', '-z', 'HEAD', cwd=root))
        files += paths(git('ls-files', '-z', '--others', '--exclude-standard', cwd=root))
    contents = {}
    for name in files:
        path = root / name
        if path.is_dir():
            raise RuntimeError(f'unfingerprinted directory: {path}')
        contents[name] = checksum(path) if path.exists() else None
    return dict(root=str(root.resolve()), commit=head, contents=digest(contents))


def inputs():
    return dict(project=tree(Path('.')), bmux=tree(Path('../bmux')),
                rustc=subprocess.check_output(['rustc', '-vV'], text=True),
                cargo=subprocess.check_output(['cargo', '-V'], text=True).strip(),
                python=sys.version, host=platform.platform(),
                environment=digest(dict(os.environ)))


def external_evidence(matrix):
    """Describe optional inputs, never infer human approval from a test exit."""
    review = 'journey::release::release_review'
    replay = 'postcards::replay_sites'
    comparison = 'postcards::citylife::comparison::comparison_sheets'
    costs = {'postcards::citylife::reference_sheets', 'postcards::citylife::costs::crossing_cost'}
    selected = {name for suite in matrix.values() for name, row in suite['tests'].items()
                if row['status'] != 'excluded'}
    requirements = {}
    if review in selected:
        requirements[review] = ['GTT_CITYLIFE_REVIEW', 'GTT_CITYLIFE_REVISION']
    if replay in selected:
        requirements[replay] = ['GTT_REPLAY_SITES']
    for name in sorted(selected & (costs | {comparison})):
        requirements[name] = ['GTT_CITYLIFE_HOST', 'GTT_CITYLIFE_BUILD', 'GTT_CITYLIFE_REVISION']
        if name in costs:
            requirements[name].append('GTT_CITYLIFE_BASELINES')
    return {name: [key for key in keys if not os.environ.get(key, '').strip()]
            for name, keys in requirements.items()}


def save(path, data):
    temp = path.with_suffix('.tmp')
    temp.write_text(json.dumps(data, sort_keys=True, indent=2) + '\n')
    temp.replace(path)


@contextmanager
def reservation():
    STATE.mkdir(parents=True, exist_ok=True)
    if not (STATE / 'cargo').resolve().is_relative_to(Path.cwd()):
        raise RuntimeError('verification target must be local to this checkout')
    common = Path(os.fsdecode(git('rev-parse', '--git-common-dir').rstrip()))
    with (STATE / 'lock').open('a') as local, (common / 'gtt-verify.lock').open('a') as shared:
        try:
            fcntl.flock(local, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise RuntimeError('another verification is active in this checkout') from None
        # Other linked checkouts may build or run ordinary checks, never
        # concurrently with one of our wall-clock, capture or load gates.
        fcntl.flock(shared, fcntl.LOCK_SH)
        yield local, shared
