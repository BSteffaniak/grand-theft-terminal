"""Select libtest names, not invocations. No Git, feature or ignored-test policy."""

# Reviewable impact closures, not a Rust import graph (the simulation is cyclic).
# Select whole module trees, including nested tests and ignored evidence. In
# particular drive_tests.rs is city::drive::tests and architecture.rs lives
# under world::view. Root tests exercise replay and seat input in main.rs.
_VIEWS = 'client native render mesh postcards'
_STATE = 'tests journey store net'
_STREETS = 'world::tests world::terrain world::urban world::view districts people'
_SERVICES = 'transit buses ferry city::commute'
_CLOSURES = {
    # Vehicle support, road users, garage/races, coach traffic and saved poses.
    'driving': f'city jobs buses transit {_STREETS} {_STATE} {_VIEWS}',
    # Doors, lifts, errands, street access, room geometry and scene captures.
    'architecture': f'world districts people places jobs city::life tests journey store {_VIEWS}',
    # Transfers cross all three services, street access, atlas and save slots.
    'transit': f'{_SERVICES} city::tests city::life jobs places {_STREETS} {_STATE} {_VIEWS}',
    # Public frames, interpolation, recovery, client input and replay.
    'network': f'{_STATE} client native render::pose city::tests',
    'presentation': f'{_VIEWS} world::view districts::view buses::view tests journey net',
    'journey': 'journey',
    'postcards': 'postcards',
}
_MODES = ('driving', 'architecture', 'transit', 'network')

# Exact repository paths: a new file (even inside a known directory) needs
# review before narrowing. Unlisted files include Cargo/build configuration,
# main, model, env, city/world roots, net.rs (wire), store and legacy fixtures.
# Group Rust stems by their consumers; no filesystem lookup on deleted paths.
_SOURCES = {
    'driving': '''
        city/drive city/drive_streets city/drive_tests jobs/garage
    ''',
    'driving transit': '''
        buses buses/access buses/atlas buses/atlas/itinerary buses/dispatch buses/planner
        buses/planner/tests buses/routes buses/shift buses/tests buses/transfers buses/view
        city/life city/life/curb city/life/curb/activity city/life/curb/dispatch
        city/life/response city/life/response/junction city/life/tests
        city/life/traffic city/life/traffic/lanes city/life/traffic/lanes/routing city/life/view
    ''',
    'architecture': '''
        world/architecture world/atlas world/circulation world/errands world/finishes
        world/fitout world/fitout/access world/fitout/institutions world/fitout/quarters
        world/fitout/rooms world/fitout/walks world/frontages world/frontages/bay_tests
        world/frontages/bays world/grand_rooms world/interiors world/interiors/walks
        world/jump world/lifts world/modern world/monuments world/plan world/plan/dispatch
        world/relocate world/residents world/settlement world/style world/survey world/tests
        world/view world/view/distant world/view/promenade world/view/promenade/tests
    ''',
    'architecture driving transit': '''
        districts districts/approaches districts/errands districts/errands/street
        districts/errands/street/tests districts/life districts/life/procession
        districts/life/transitions districts/tests districts/turns districts/view
        districts/view/contrast districts/view/frontage districts/walks
        people people/street people/street/household people/street/tests places
        jobs jobs/common jobs/crew jobs/rounds
        world/platform_walk world/terrain world/terrain/crossings world/terrain/garage
        world/terrain/hillside world/terrain/layers world/terrain/network world/terrain/port
        world/terrain/port/bank world/terrain/port/works world/terrain/structures
        world/terrain/tests world/urban world/urban/audit world/urban/detours
        world/urban/faces world/urban/footways world/urban/furniture world/urban/links
        world/urban/streets world/urban/walks
    ''',
    'transit': '''
        transit transit/alignment transit/connections transit/line transit/physics_tests
        transit/planner transit/track transit/transfers city/commute city/commute/population
        ferry ferry/planner ferry/tests client/atlas client/atlas/planner client/atlas/regional
    ''',
    'network': '''
        net/delta net/interest net/interpolate net/policy net/population net/recovery net/sustained
    ''',
    'presentation': '''
        scene mesh render render/horizon render/lighting render/paving render/pose
        native native_keys native_ui client client/bindings client/confirm client/mouse client/wire
    ''',
    'journey': '''
        journey journey/citylife journey/citylife/corridor journey/citylife/disruption
        journey/citylife/excursion journey/citylife/excursion/district_runs
        journey/citylife/frontages journey/citylife/frontages/outer journey/day
        journey/delivery journey/release
    ''',
    'postcards': 'postcards postcards/citylife postcards/citylife/comparison postcards/citylife/costs',
}
_PATHS = {f'src/{stem}.rs': groups for groups, stems in _SOURCES.items() for stem in stems.split()}
_PATHS.update({
    'data/buildings/heroes.json': 'architecture',
    'data/buildings/infill.txt': 'architecture',
    'data/landmark-sites.in': 'architecture',
    'data/footways.in': 'architecture driving transit',
    'data/platforms.in': 'architecture driving transit',
})
for _region in 'country land lantern mountains parks routes scarps suburbs town'.split():
    _PATHS[f'data/terrain-{_region}.in'] = 'architecture driving transit'


def _broad_reason(path: str) -> str:
    if path in ('src/model.rs', 'src/net.rs', 'src/store.rs') or path.startswith('src/store/'):
        return 'shared schema or compatibility'
    if path in ('Cargo.toml', 'Cargo.lock', 'build.rs') or path.startswith(('.cargo/', 'scripts/')):
        return 'build or verification tooling'
    if path in ('src/main.rs', 'src/env.rs', 'src/city.rs', 'src/world.rs'):
        return 'global simulation'
    return 'unknown path'


def select(mode: str, names: list[str], paths: list[str]) -> tuple[list[str], list[str]]:
    """Return sorted unique names and a path -> closure -> modules explanation."""
    inventory = sorted(set(names))
    if not inventory:
        return [], ['empty test inventory: no tests available to select']
    reasons = []
    if mode == 'changed':
        if not paths:
            return inventory, ['no changed paths: fallback to all tests']
        groups = set()
        for path in sorted(set(paths)):
            impact = _PATHS.get(path)
            if not impact:
                return inventory, [f'{path!r}: {_broad_reason(path)}; fallback to all tests']
            reasons.append(f'{path} -> {impact}')
            groups.update(impact.split())
    elif mode in _MODES:
        groups = {mode}
    else:
        return inventory, [f'{mode!r}: unrestricted or unknown mode; selecting all tests']

    selected = set()
    for group in sorted(groups):
        modules = _CLOSURES[group].split()
        prefixes = tuple(module + '::' for module in modules)
        matches = {name for name in inventory if name.startswith(prefixes)}
        reasons.append(f'{group} -> {", ".join(modules)} ({len(matches)} matches)')
        if not matches:
            return inventory, reasons + [f'{group}: no matching tests; fallback to all tests']
        selected.update(matches)
    return sorted(selected), reasons
