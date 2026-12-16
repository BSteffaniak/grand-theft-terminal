"""Build and audit the actual GTT libtest harness, never parse Rust source."""
import json
from pathlib import Path
import re
import subprocess
import time

FEATURES = {'default': [], 'headless': ['--no-default-features'], 'native': ['--all-features']}
STATE = Path('target/verify')


def build(feature, jobs, locks=()):
    command = ['cargo', 'test', '--release', '--locked', '--offline', '--no-run',
               '--message-format=json-render-diagnostics', '--target-dir', str(STATE / 'cargo'),
               '-j', str(jobs), *FEATURES[feature]]
    messages = subprocess.check_output(command, text=True, pass_fds=tuple(f.fileno() for f in locks))
    artifacts = [json.loads(line) for line in messages.splitlines()]
    binaries = [a for a in artifacts if a['reason'] == 'compiler-artifact'
                and a['profile']['test'] and a['executable']]
    # GTT is one bin crate. Refuse to silently omit new integration targets.
    if len(binaries) != 1 or binaries[0]['target']['name'] != 'gtt':
        raise RuntimeError(f'{feature}: expected one gtt test binary, found {len(binaries)}')
    artifact = binaries[0]
    expected = {'default': {'client', 'default'}, 'headless': set(),
                'native': {'client', 'default', 'native'}}
    binary = Path(artifact['executable'])
    if (set(artifact['features']) != expected[feature] or artifact['profile']['debug_assertions']
            or not binary.resolve().is_relative_to((STATE / 'cargo').resolve())):
        raise RuntimeError(f'unexpected Cargo build: {binary}, {artifact["features"]}')
    return binary


def parse_list(text):
    lines = text.strip().splitlines()
    names = [line.removesuffix(': test') for line in lines if line.endswith(': test')]
    if (not lines or not re.fullmatch(rf'{len(names)} tests?, 0 benchmarks?', lines[-1])
            or len(set(names)) != len(names) or any(not n or n.startswith('-') for n in names)
            or any(line and not line.endswith(': test') for line in lines[:-1])):
        raise RuntimeError('malformed, duplicate or incomplete libtest inventory')
    return set(names)


def inventory(binary, locks=()):
    def listing(*flags):
        return parse_list(subprocess.check_output(
            [binary, '--list', *flags], text=True, pass_fds=tuple(f.fileno() for f in locks)))

    names, ignored = listing(), listing('--ignored')
    if not names or not ignored <= names:
        raise RuntimeError('empty or inconsistent libtest inventory')
    return {name: name in ignored for name in sorted(names)}


RESULT = re.compile(r'test (.+) \.\.\. (ok|FAILED)')


def run_batch(binary, names, ignored, log, locks=()):
    """One serial libtest stream per worker. Timestamp *completed* lines.

    Keep capture enabled: --nocapture interleaves metrics and status lines.
    Gate the whole batch on counts, exact result identities AND exit status.
    """
    command = [binary, '--exact', '--test-threads=1', '--color=never', '--show-output']
    if ignored:
        command.append('--ignored')
    started = last = time.monotonic()
    results, headers, summaries = {}, [], []
    split_name = False
    with log.open('w') as output, subprocess.Popen(
            [*command, *names], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            text=True, errors='replace', pass_fds=tuple(f.fileno() for f in locks)) as child:
        for line in child.stdout:
            now = time.monotonic()
            output.write(line)
            line = line.rstrip('\n')
            # This crash-recovery test runs a nested harness which calls
            # process::exit(17) between the parent's name and its verdict.
            if names == ['store::tests::restart_after_interrupted_sale']:
                if line.rstrip() == f'test {names[0]} ...':
                    split_name = True
                if line == 'running 1 test' and split_name:
                    continue
                if line == 'ok' and split_name:
                    line = f'test {names[0]} ... ok'
            if line.startswith('running '):
                headers.append(line)
            if line.startswith('test result: '):
                summaries.append(line)
            match = RESULT.fullmatch(line)
            if match:
                name, status = match.groups()
                if name in results:
                    headers.append('duplicate result')
                results[name] = (status, now - last)
                last = now
        code = child.wait()
    seconds = time.monotonic() - started
    n = len(names)
    valid = (headers == [f'running {n} test' + ('s' if n != 1 else '')]
             and set(results) == set(names) and len(summaries) == 1
             and summaries[0].startswith(f'test result: ok. {n} passed; 0 failed; 0 ignored; 0 measured;')
             and code == 0 and all(s == 'ok' for s, _ in results.values()))
    return dict(log=str(log), exit=code, seconds=seconds, passed=valid,
                results=results, names=names)
