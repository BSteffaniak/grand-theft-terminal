"""Selection policy after discovery. Every inventory row gets a disposition."""
from math import ceil

SUBSYSTEMS = ('driving', 'architecture', 'transit', 'network')
MODES = ('quick', 'changed', *SUBSYSTEMS, 'integration', 'visual', 'endurance', 'release', 'profile')
# Small deterministic checks spanning the production modules. Renames must be
# reviewed rather than silently shrinking this suite. Not release evidence.
SMOKE = '''
tests::invalid_axes_are_idle
tests::bakery_shift_is_three_seconds_and_pays_once
city::drive::tests::braking_matrix_and_reverse
city::drive::tests::approaching_red_brakes_before_stop_line
world::tests::car_crossing_resolves_each_layer_and_rails
world::view::architecture::tests::first_rise_porch_stays_open_in_both_directions
transit::tests::delay_changes_prediction_and_door_deadline
buses::tests::after_hours_and_last_run_leave_on_the_curb
ferry::tests::clearance_and_step_free_landings
env::tests::advected_grid_and_replay
people::tests::facing_and_gait
jobs::tests::delivery_can_change_modes_and_pays_once
net::delta::tests::lost_update_requires_full_before_deltas_resume
store::tests::rejected_replacements_keep_last_commit
'''.split()
VISUAL = ('client::atlas::', 'render::', 'postcards::', 'mesh::', 'world::view::', 'native::', 'client::native_ui::')
INTEGRATION = ('journey::', 'net::', 'store::', 'tests::', 'client::tests::')


# Keep shared-state, capture and timing checks isolated even if the Rust
# ignore attribute changes. Journey checkpoints exercise the real store.
EXCLUSIVE = ('net::', 'store::', 'journey::', 'postcards::', 'world::lifts::', 'client::atlas::')


def changed_feature(paths):
    # NativeUi lives under client, and the host shares the presentation stack.
    if any(path in ('Cargo.toml', 'Cargo.lock', 'build.rs', 'src/main.rs', 'src/scene.rs', 'src/mesh.rs')
           or path.startswith(('.cargo/', 'src/native', 'src/client', 'src/render')) for path in paths):
        return 'native'
    return 'default'


def candidates(mode, inventory, paths):
    if mode == 'changed' or mode in SUBSYSTEMS:
        from selection import select
        return select(mode, list(inventory), paths)
    if mode == 'quick':
        return SMOKE, ['explicit cross-module smoke tests']
    if mode == 'integration':
        return [n for n in inventory if n.startswith(INTEGRATION)], ['journeys, authority, save, network and client']
    if mode == 'visual':
        return [n for n in inventory if n.startswith(VISUAL)], ['rendering, atlas, world views and captures']
    if mode == 'endurance':
        return [n for n in inventory if inventory[n]], ['all ignored checks, including load and benchmarks']
    if mode in ('profile', 'release'):
        return list(inventory), ['entire binary']
    raise ValueError(f'unknown mode {mode}')


def plan(args, inventory, paths):
    names, reasons = candidates(args.mode, inventory, paths)
    if len(set(names)) != len(names) or set(names) - inventory.keys():
        raise ValueError(f'invalid selection: missing or duplicate names {set(names) - inventory.keys()}')
    include = args.include_ignored or args.ignored or args.mode in ('release', 'endurance', 'visual')
    reasons.append('ignored only' if args.ignored else 'include ignored' if include else 'exclude ignored')
    selected = {n for n in names if (include or not inventory[n]) and (not args.ignored or inventory[n])}
    if args.exact:
        if set(args.exact) - selected:
            raise ValueError(f'not selected (check --include-ignored): {set(args.exact) - selected}')
        selected = set(args.exact)
        reasons.append('limited by --exact')
    if args.mode == 'release' and selected != inventory.keys():
        raise ValueError('release must include the entire inventory')
    if not selected:
        raise ValueError('no tests selected; inspect ignored policy or feature')
    rows = {}
    for name, ignored in inventory.items():
        exclusive = (ignored or name.startswith(EXCLUSIVE) or name.endswith(('_cost', '_benchmark'))
                     or args.mode == 'profile')
        rows[name] = dict(ignored=ignored, exclusive=exclusive,
                          status='pending' if name in selected else 'excluded',
                          reason='selected' if name in selected else 'outside scope' if name not in names
                          else 'exact filter' if args.exact else 'ignored policy')
    return rows, reasons


def batches(rows, jobs):
    ordinary, serial = [], []
    for name, row in rows.items():
        if row['status'] == 'pending':
            (serial if row['exclusive'] else ordinary).append(name)
    # Several small chunks per worker reduce long-tail imbalance. Only one
    # harness thread in each process, so no nested CPU pool or ambiguous times.
    # Start expensive previous observations first, each as its own job.
    # Cost hints affect scheduling only, never membership or reuse.
    heavy, small = [], []
    for name in ordinary:
        (heavy if rows[name].get('estimate_seconds', 0) >= 1 else small).append(name)
    heavy.sort(key=lambda n: rows[n]['estimate_seconds'], reverse=True)
    width = min(16, max(2, ceil(len(small) / (jobs * 3))))
    groups = [[n] for n in heavy] + [small[i:i + width] for i in range(0, len(small), width)]
    return groups, [[n] for n in serial]
