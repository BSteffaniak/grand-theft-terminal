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
        let p = self.publication;
        let mask = match &self.shared {
            Some(parts) => parts.index.mask(p.game, seats, p.sites.len()),
            None => p.mask(seats),
        };
        let frame = match self.ready.entry(mask) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                // Delay preparation until the eighth distinct mask. Crowded
                // groups and small rosters keep the single-view cost.
                if count == 7 {
                    self.shared = Shared::new(self.publication);
                }
                let bytes = match &mut self.shared {
                    Some(parts) => parts.encode(p, entry.key())?,
                    None => p.assemble(Some(entry.key()), None)?,
                };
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
    index: interest::Index,
    hidden_fleet: Vec<u8>,
    hidden_poses: Vec<u8>,
    header: Vec<u8>,
    tail: Vec<u8>,
    perched: Vec<usize>,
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
        let mut blank = p.hidden_pose.clone();
        blank.push(b',');
        if p.game.players.len() > SNAPSHOT / blank.len() {
            return None;
        }
        Some(Self {
            index: interest::Index::new(p.game, &p.sites),
            hidden_poses: blank.repeat(p.game.players.len()),
            header: format!(r#"{{"tick":{},"pvp":{},"poses":["#, p.game.tick, p.game.pvp)
                .into_bytes(),
            tail: Vec::new(),
            perched: Vec::new(),
            hidden_fleet: p.hidden_car.repeat(p.game.cars.len()),
            entries,
            runs,
        })
    }

    fn encode(&mut self, p: &Publication<'_>, mask: &interest::Mask) -> io::Result<Arc<Vec<u8>>> {
        // Stage only the variable suffix. Reuse it across views so even a large
        // world never forces a realloc/copy of the entire fleet and pose list.
        self.perched.clear();
        let stride = p.hidden_pose.len() + 1;
        let mut pose_bytes = self.hidden_poses.len();
        for i in mask.players() {
            pose_bytes = pose_bytes - stride + p.pose_ranges[i].len() + 1;
            if p.game.players[i].perched {
                self.perched.push(i);
            }
        }
        let mut tail = std::mem::take(&mut self.tail);
        tail.clear();
        let mut suffix = Frame(&mut tail, SNAPSHOT);
        suffix.write_all(b"]")?;
        if !self.perched.is_empty() {
            suffix.write_all(br#","perched":"#)?;
            serde_json::to_writer(&mut suffix, &self.perched)?;
        }
        suffix.write_all(br#","world":"#)?;
        self.world(&mut suffix, mask)?;
        suffix.write_all(b"}")?;
        self.tail = tail;

        // The last comma is omitted. Only complete values from this mask or
        // the redacted template enter the owned, immutable delta baseline.
        let len = 4
            + self.hidden_fleet.len()
            + self.header.len()
            + pose_bytes.saturating_sub(1)
            + self.tail.len();
        if len > SNAPSHOT {
            return Err(io::Error::other("world exceeds GTT snapshot limit"));
        }
        let mut body = Vec::with_capacity(len);
        body.extend((p.game.cars.len() as u32).to_be_bytes());
        self.fleet(&mut body, p.game, mask)?;
        body.extend_from_slice(&self.header);
        let mut start = 0;
        for i in mask.players() {
            body.extend_from_slice(&self.hidden_poses[start..i * stride]);
            body.extend_from_slice(&p.poses[p.pose_ranges[i].clone()]);
            body.push(b',');
            start = (i + 1) * stride;
        }
        body.extend_from_slice(&self.hidden_poses[start..]);
        if pose_bytes != 0 {
            body.pop();
        }
        body.extend_from_slice(&self.tail);
        debug_assert_eq!(body.len(), len);
        Ok(Arc::new(body))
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
        for i in mask.cars() {
            body.extend_from_slice(&self.hidden_fleet[start..i * CAR_BYTES]);
            write_car(body, &game.cars[i])?;
            start = (i + 1) * CAR_BYTES;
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
