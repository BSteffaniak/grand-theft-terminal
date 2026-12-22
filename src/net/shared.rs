//! Tick-local acceleration for many distinct views. Never cache private bytes.
use super::*;

pub(super) struct Frames<'a> {
    publication: &'a Publication<'a>,
    ready: BTreeMap<interest::Mask, Arc<Vec<u8>>>,
    shared: Option<Shared>,
}

impl<'a> Frames<'a> {
    pub(super) fn new(publication: &'a Publication<'a>) -> Self {
        Self {
            publication,
            ready: BTreeMap::new(),
            shared: None,
        }
    }

    pub(super) fn get(&mut self, seats: &[usize]) -> io::Result<Arc<Vec<u8>>> {
        let count = self.ready.len();
        let mask = self.publication.mask(seats);
        let frame = match self.ready.entry(mask) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                // Delay preparation until the eighth distinct mask. Crowded
                // groups and small rosters keep the single-view cost.
                if count == 7 {
                    self.shared = Shared::new(self.publication);
                }
                let bytes = self
                    .publication
                    .assemble(Some(entry.key()), self.shared.as_ref())?;
                entry.insert(bytes)
            }
        };
        Ok(frame.clone())
    }
}

// Each run contains whole JSON map entries (without surrounding braces).
// Only adjacent entries with identical visibility can share a decision:
// concatenating the selected runs must preserve BTreeMap order for v9 deltas.
pub(super) struct Shared {
    hidden_fleet: Vec<u8>,
    entries: Vec<u8>,
    runs: Vec<(Audience, usize)>,
}

impl Shared {
    pub(super) fn new(p: &Publication<'_>) -> Option<Self> {
        // The union may exceed SNAPSHOT even though each individual mask fits.
        // Bound speculative storage; fall back to the ordinary filtered writer.
        if p.world.len() > SNAPSHOT / std::mem::size_of::<(Audience, usize)>() {
            return None;
        }
        let mut entries = Vec::with_capacity((p.world.len() * 32).min(SNAPSHOT));
        let mut runs = Vec::new();
        for &(key, value, audience) in &p.world {
            if runs.last().is_some_and(|&(last, _)| last == audience) {
                Frame(&mut entries, SNAPSHOT).write_all(b",").ok()?;
            } else {
                runs.push((audience, 0));
            }
            append_json(&mut entries, &key, SNAPSHOT).ok()?;
            Frame(&mut entries, SNAPSHOT).write_all(b":").ok()?;
            append_json(&mut entries, &value, SNAPSHOT).ok()?;
            runs.last_mut().unwrap().1 = entries.len();
        }
        Some(Self {
            hidden_fleet: p.hidden_car.repeat(p.game.cars.len()),
            entries,
            runs,
        })
    }

    pub(super) fn fleet(
        &self,
        body: &mut Vec<u8>,
        game: &Game,
        mask: &interest::Mask,
    ) -> io::Result<()> {
        // Copy gaps from a fully redacted template. Validate and write only
        // visible cars, exactly as on the single-view path.
        let mut start = 0;
        for (i, car) in game.cars.iter().enumerate() {
            if mask.car(i) {
                body.extend_from_slice(&self.hidden_fleet[start..i * CAR_BYTES]);
                write_car(body, car)?;
                start = (i + 1) * CAR_BYTES;
            }
        }
        body.extend_from_slice(&self.hidden_fleet[start..]);
        Ok(())
    }

    pub(super) fn world(&self, frame: &mut Frame<'_>, mask: &interest::Mask) -> io::Result<()> {
        frame.write_all(b"{")?;
        let mut start = 0;
        let mut comma = false;
        for &(audience, end) in &self.runs {
            if audience.visible(mask) {
                if comma {
                    frame.write_all(b",")?;
                }
                frame.write_all(&self.entries[start..end])?;
                comma = true;
            }
            start = end;
        }
        frame.write_all(b"}")
    }
}
