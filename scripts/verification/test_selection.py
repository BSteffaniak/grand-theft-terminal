"""Run with python3 -B -m unittest discover -s scripts/verification."""

import unittest

if __package__:
    from .selection import select
else:
    from selection import select


DRIVE = 'city::drive::tests::fleet_benchmark'
STREET = 'city::drive_streets::tests::local_trips_and_lights_follow_survey'
GARAGE = 'world::terrain::garage::tests::garage_drive_park_and_retrieve'
BUILDING = 'world::view::architecture::tests::citywide_coverage_and_clearance'
SURVEY = 'world::survey::six_walks_in_and_back'
MESH = 'mesh::tests::mesh_bounds'
RAIL = 'transit::physics_tests::survey_and_service_limits'
BUS = 'buses::tests::jade_signal_matches_lamps_holds_and_releases'
FERRY = 'ferry::tests::planner_skips_missed_and_full_launches'
ATLAS = 'client::atlas::tests::road_links_follow_only_the_survey'
TLS = 'net::sustained::sustained_tls'
LOOP = 'net::tests::hundred_loopback'
SAVE = 'store::tests::v6_retains_rider_offset_and_dynamics'
TRIP = 'journey::drive_across_grass_with_a_parked_save'
CAPTURE = 'postcards::inspections'
COST = 'render::tests::frame_cost'
WEATHER = 'env::tests::tide_and_time'
NAMES = [DRIVE, STREET, GARAGE, BUILDING, SURVEY, MESH, RAIL, BUS, FERRY, ATLAS,
         TLS, LOOP, SAVE, TRIP, CAPTURE, COST, WEATHER]


class SelectionTests(unittest.TestCase):
    def test_subsystems_include_dependents_and_ignored_evidence(self):
        for mode, expected, unrelated in [
            ('driving', [DRIVE, STREET, GARAGE, BUS, SAVE, TRIP, COST], FERRY),
            ('architecture', [BUILDING, SURVEY, MESH, CAPTURE, COST, TRIP], TLS),
            ('transit', [RAIL, BUS, FERRY, ATLAS, SAVE, TRIP], DRIVE),
            ('network', [TLS, LOOP, SAVE, ATLAS, TRIP], BUILDING),
        ]:
            with self.subTest(mode=mode):
                selected, reasons = select(mode, NAMES, ['Cargo.toml'])
                self.assertTrue(set(expected) <= set(selected))
                self.assertNotIn(unrelated, selected)
                self.assertIn(mode, ' '.join(reasons))

    def test_changed_paths_reuse_subsystems(self):
        for path, mode in [
            ('src/city/drive.rs', 'driving'),
            ('src/city/drive_tests.rs', 'driving'),
            ('src/jobs/garage.rs', 'driving'),
            ('src/world/architecture.rs', 'architecture'),
            ('src/world/fitout/rooms.rs', 'architecture'),
            ('data/buildings/heroes.json', 'architecture'),
            ('src/transit.rs', 'transit'),
            ('src/ferry/planner.rs', 'transit'),
            ('src/net/interest.rs', 'network'),
        ]:
            with self.subTest(path=path):
                selected, reasons = select('changed', NAMES, [path])
                self.assertEqual(selected, select(mode, NAMES, [])[0])
                self.assertIn(f'{path} -> {mode}', reasons)
                self.assertIn('journey', ' '.join(reasons))

    def test_shared_inputs_and_presentation(self):
        for path, expected in [
            ('src/buses/atlas/itinerary.rs', [BUS, FERRY, RAIL, DRIVE]),
            ('src/city/life/traffic/lanes/routing.rs', [DRIVE, BUS, FERRY]),
            ('data/terrain-lantern.in', [GARAGE, DRIVE, RAIL, SURVEY]),
            ('data/platforms.in', [RAIL, BUS, FERRY, SURVEY]),
            ('src/world/urban/footways.rs', [SURVEY, STREET, TRIP]),
            ('src/native_ui.rs', [ATLAS, COST, CAPTURE]),
            ('src/render/pose.rs', [COST, MESH, CAPTURE]),
            ('src/journey/citylife/excursion/district_runs.rs', [TRIP]),
            ('src/postcards/citylife/costs.rs', [CAPTURE]),
        ]:
            with self.subTest(path=path):
                selected, _ = select('changed', NAMES, [path])
                self.assertTrue(set(expected) <= set(selected))
                self.assertNotIn(WEATHER, selected)

    def test_union_is_deterministic_with_repeated_inputs(self):
        paths = ['src/net/delta.rs', 'src/world/interiors.rs']
        names = NAMES + [TLS]
        result = select('changed', names, paths + paths)
        self.assertEqual(result, select('changed', NAMES[::-1], paths[::-1]))
        expected = set(select('architecture', NAMES, [])[0]) | set(select('network', NAMES, [])[0])
        self.assertEqual(result[0], sorted(expected))
        self.assertEqual(names, NAMES + [TLS])

    def test_broad_path_dominates_even_with_known_changes(self):
        for path in [
            'Cargo.toml', 'Cargo.lock', '.cargo/config.toml', 'build.rs',
            'src/model.rs', 'src/main.rs', 'src/env.rs', 'src/world.rs', 'src/city.rs',
            'src/net.rs', 'src/store.rs', 'src/store/riders.rs', 'src/store/fixtures/031adbd.gtt',
            'scripts/verification/selection.py', 'src/new.rs', 'src/net/new.rs',
            'src/world/../main.rs', 'data/terrain-new.in', 'README.md',
        ]:
            with self.subTest(path=path):
                selected, reasons = select('changed', NAMES, ['src/net/policy.rs', path])
                self.assertEqual(selected, sorted(NAMES))
                self.assertIn(path, ' '.join(reasons))
                self.assertIn('fallback', ' '.join(reasons))

    def test_module_boundaries_not_keywords(self):
        names = [TLS, 'network::tests::other', 'city::tests_extra::net', 'x::net::test']
        self.assertEqual(select('network', names, [])[0], [TLS])

    def test_no_silent_zero_even_for_one_missing_group(self):
        for mode, paths in [('changed', []), ('network', []), ('unknown', []),
                            ('changed', ['src/journey.rs', 'src/postcards.rs'])]:
            with self.subTest(mode=mode, paths=paths):
                names = [WEATHER, 'journey_only::case']
                if paths:
                    names.append(TRIP)
                selected, reasons = select(mode, names, paths)
                self.assertEqual(selected, sorted(names))
                self.assertIn('all tests', ' '.join(reasons))
        selected, reasons = select('changed', [], ['src/net/policy.rs'])
        self.assertEqual(selected, [])
        self.assertIn('empty', ' '.join(reasons))


if __name__ == '__main__':
    unittest.main()
