use super::*;

#[test]
fn bridge_crest_lifts_all_four_wheels_then_lands_on_deck() {
    let mut g = course(ground(-34., 120.), PI / 2., 15., 0);
    let deck = world::height(0., 120.) + 5.;
    let cmd = Input {
        forward: 0.6,
        ..Default::default()
    };
    let mut climbed = false;
    let mut airborne = false;
    let mut uneven_touchdown = false;
    let mut landed = 0;
    for _ in 0..120 {
        drive(&mut g, cmd);
        let c = &g.cars[0];
        // Loads aren't serialized. Sample the next driver substep on a copy:
        // a spring above full droop can still carry no load.
        let mut d = Dynamics::read(&g, 0);
        let mut probe_input = cmd;
        RoadStep {
            s: spec(0),
            tick: g.tick,
            dt: DT / substeps(c) as f32,
            full: true,
            stopping: false,
            trains: &[],
        }
        .substep(&mut c.clone(), &mut d, &mut probe_input);
        let contact = d.loads.map(|load| load > 0.);
        if c.pos.x < -10. {
            climbed |= contact == [true; 4] && c.pitch > 0.15;
        } else if c.pos.x > 10. {
            break;
        } else if contact == [false; 4] && c.pos.y > deck + 0.19 {
            airborne = true;
        } else if airborne && c.vertical < 0. && contact.contains(&true) && contact.contains(&false)
        {
            uneven_touchdown = true;
        }
        let level = (c.pos.y - deck).abs() < 0.1 && c.pitch.abs() < 0.08;
        if airborne && contact == [true; 4] && level {
            landed += 1;
            if landed == 3 {
                break;
            }
        } else {
            landed = 0;
        }
    }
    assert!(climbed, "no nose-up climb on the west ramp");
    assert!(airborne, "no loss of contact above the deck");
    assert!(
        uneven_touchdown,
        "expected staggered wheel contact on descent"
    );
    assert_eq!(landed, 3, "did not settle on the deck: {:?}", g.cars[0]);
}
