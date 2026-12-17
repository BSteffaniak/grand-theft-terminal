//! Read-only phone cards. Directions follow this player, never the local keyboard
//! index. Looking up a start must not replace a job, pin or map itinerary.
use super::{Game, Key, Legend, Pos, View, bearing, label, phone_help, seat_text};
use std::sync::LazyLock;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) enum Page {
    #[default]
    Help,
    Nearby,
    Rides,
    Garage,
    Race,
    Dash,
    Flags,
    Relay,
    Home,
    Wind,
}

use Page::*;
const PAGES: &[Page] = &[
    Help, Nearby, Rides, Garage, Race, Dash, Flags, Relay, Home, Wind,
];

fn direction(from: Pos, to: Pos) -> String {
    if from.dist(to) < 0.5 {
        "Here".into()
    } else {
        bearing(from, to)
    }
}

fn nearby(pos: Pos, local: Legend) -> Vec<String> {
    // Use surveyed entrances, not parcel centres or the current camera bounds.
    static DOORS: LazyLock<Vec<(&str, Pos)>> = LazyLock::new(crate::world::atlas_activities);
    let mut doors: Vec<_> = DOORS.iter().copied().enumerate().collect();
    doors.sort_by(|(_, (_, a)), (_, (_, b))| pos.dist(*a).total_cmp(&pos.dist(*b)));
    let prev = label(local, Key::Char('a'));
    let mut rows = vec!["Nearby places".into()];
    for (index, (name, door)) in doors.into_iter().take(3) {
        rows.push(format!(
            "{name} · {} · {prev} x{}",
            direction(pos, door),
            index + 1
        ));
    }
    rows.push(format!(
        "{} map: {} to Walk, then tap {prev} as shown from no selection.",
        label(local, Key::Char('m')),
        label(local, Key::Char('r'))
    ));
    rows.push(seat_text("L cycle shifts outside lifts", local));
    rows
}

impl Page {
    fn index(self) -> usize {
        PAGES.iter().position(|p| *p == self).unwrap()
    }

    pub(super) fn cycle(&mut self, forward: bool) {
        let i = self.index();
        *self = PAGES[(i + if forward { 1 } else { PAGES.len() - 1 }) % PAGES.len()];
    }

    pub(super) fn header(self, local: Legend, id: usize, heading: &str) -> String {
        let i = self.index();
        format!(
            "P{} {}/{} guide {}/{} {heading}",
            id + 1,
            label(local, Key::Char('q')),
            label(local, Key::Char('r')),
            i + 1,
            PAGES.len()
        )
    }

    pub(super) fn rows(self, g: &Game, id: usize, local: Legend, view: View) -> Vec<String> {
        let p = &g.players[id];
        let keys = |s| seat_text(s, local);
        let target = |x, z| format!("{} · X{x} Z{z}", direction(p.pos, Pos::new(x, 0., z)));
        // These are public starts, not the first timed gate. Keep the job
        // selection step separate from the action at the marked destination.
        match self {
            Help => phone_help(g, id, local, view),
            Nearby => nearby(p.pos, local),
            Rides => vec![
                "Jade motorcycle".into(),
                target(52., 74.8),
                "Mill Creek motorboat".into(),
                target(4479., 240.),
                format!(
                    "{} · {} starts timer",
                    keys("E ride on foot"),
                    label(local, Key::Char('w'))
                ),
                keys("Follow gold gates. E to get off or return."),
            ],
            Garage => vec![
                "Copper Quay garage".into(),
                target(-84., -36.),
                "Flat deck, no job or heat.".into(),
                keys("On foot: K collection or $30 van hire."),
                keys("Park your repaired car: K livery or tune."),
                keys("K next · B confirm · X close"),
            ],
            Race => vec![
                "Thorn Run · ghost race".into(),
                target(0., -160.),
                keys("J to Lantern Drive. On foot over 8m from its gate, F for Thorn Run."),
                keys("Drive to Garden Crescent grid above. Face south. F to race the cyan car."),
            ],
            Dash => vec![
                "Chimney Dash".into(),
                target(18., 30.),
                keys("J to Park sprint. On foot over 12m from Common, F for Dash."),
                keys("First Rise west stairs to roof. F at stripe. Run east + Space to jump."),
            ],
            Flags => vec![
                "Ridge Street flags".into(),
                if p.pos.x < 240. {
                    format!("Sparks · {}", target(192., 3.))
                } else {
                    format!("Kites · {}", target(288., 3.))
                },
                keys("J to Boost. F on foot for flags. Cross X240 to switch sides before signing."),
                keys("F sign at base. F take at rival flag. Run home and F plant."),
            ],
            Relay => vec![
                "Skyhook relay · duo".into(),
                match p.goal.filter(|_| p.job == "Relay") {
                    Some(q) => format!("Gate · {}", direction(p.pos, q)),
                    None => "Meet on a through street.".into(),
                },
                keys("Both on foot within 8m: J to Crew, K invite, K accept."),
                keys("One stays Crew. Other: J to Relay. At gate: K Skyhook, F regular."),
                keys("F toss. Partner: Space on signal. F finish together."),
            ],
            Home => vec![
                "First Rise · home".into(),
                target(24., 18.),
                keys("East lift: E call and board, L floor, E submit. Or west stairs."),
                keys(
                    "Rear flats F2 $750 or F4 $950. No job or heat: F at entry to buy and set home.",
                ),
                keys("H rest · F upgrade at bed or desk"),
            ],
            Wind => vec![
                "Wind Atlas".into(),
                target(80., 456.),
                keys("Common Sunset: walk to the brass sight. Face SW. E print."),
                "Turn away for next view. Check the sight near rain for foil prints.".into(),
            ],
        }
    }
}

// Preserve source row for styling, including continuations in 24-column panes.
pub(super) fn wrap(rows: &[String], width: usize) -> Vec<(String, usize)> {
    let mut lines = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let mut part = String::new();
        for word in row.split_whitespace() {
            if !part.is_empty() && part.chars().count() + 1 + word.chars().count() > width {
                lines.push((std::mem::take(&mut part), i));
            }
            if !part.is_empty() {
                part.push(' ');
            }
            part.push_str(word);
        }
        lines.push((part, i));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::super::{Controls, Panel, Phase, binding};
    use super::*;

    #[test]
    fn shared_phone_pages_consume_only_local_movement() {
        let mut seats = [Controls::default(), Controls::default()];
        for k in [Key::Backspace, Key::Down, Key::Char(']')] {
            let (i, command) = binding(k);
            seats[i].key(command, false, Phase::Press, 1, true);
        }
        assert!(seats[0].view.panel == Panel::Street);
        let second = &mut seats[1];
        second.key(Key::Char('r'), false, Phase::Repeat, 2, true);
        assert_eq!(second.view.phone_page, Nearby);
        assert_eq!(second.view.scroll, 0);
        let input = second.sample(2);
        assert_eq!((input.forward, input.strafe, input.action), (0., 0., '\0'));
        second.key(Key::Char('f'), false, Phase::Press, 3, true);
        assert!(second.view.panel == Panel::Street);
        assert_eq!(second.sample(3).action, 'f');
        second.key(Key::Char('r'), false, Phase::Press, 4, true);
        assert_eq!(second.sample(4).strafe, 1.);
    }

    #[test]
    fn compact_cards_are_reachable_and_use_physical_keys() {
        let g = crate::fresh(2);
        let mut page = Help;
        page.cycle(false);
        assert_eq!(page, Wind);
        for &expected in PAGES {
            page.cycle(true);
            assert_eq!(page, expected);
            for seat in [Legend::Primary, Legend::SharedSecond, Legend::PairedSecond] {
                assert!(page.header(seat, 1, "NW").chars().count() <= 22);
                let rows = page.rows(&g, 0, seat, View::default());
                let lines = wrap(&rows, 22);
                assert!(lines.len() <= 6 + 64);
                assert!(
                    lines.iter().all(|(s, _)| s.chars().count() <= 22),
                    "{page:?}"
                );
            }
        }
        let card = |page: Page, seat| page.rows(&g, 0, seat, View::default()).join(" ");
        assert!(card(Garage, Legend::SharedSecond).contains("Y collection"));
        assert!(card(Garage, Legend::PairedSecond).contains("K collection"));
        assert!(card(Race, Legend::SharedSecond).contains("I to Lantern Drive"));
        assert!(card(Home, Legend::SharedSecond).contains("U at entry"));
        assert!(card(Wind, Legend::SharedSecond).contains("Enter print"));
    }

    #[test]
    fn distances_follow_the_player_and_not_keyboard_order() {
        let mut g = crate::fresh(2);
        g.players[0].pos = Pos::new(52., 0., 64.8);
        g.players[1].pos = Pos::new(4479., 0., 240.);
        let rows = |id| Rides.rows(&g, id, Legend::Primary, View::default());
        assert_eq!(rows(0)[1], "N 10m · X52 Z74.8");
        assert_eq!(rows(1)[3], "Here · X4479 Z240");
        let nearest = nearby(Pos::new(504., 0., 18.), Legend::Primary);
        assert!(nearest[1].starts_with("Rooftop Market"));
        assert!(nearest[1].ends_with("A x2"));
    }
}
