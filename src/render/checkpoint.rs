//! One pre-lighting checkpoint per seat. The indoor key light is fixed, but
//! doors, actors and props are not. Learn an ordered common prefix; never
//! replay a pixel unless every input to that prefix still agrees.
use super::{Block, Environment, FrameBuffer, Pos, View};

#[derive(Clone, Copy, PartialEq)]
struct Key {
    view: View,
    environment: Environment,
    tile: (i32, i32),
}

fn bits(p: Pos) -> [u32; 3] {
    [p.x, p.y, p.z].map(f32::to_bits)
}

fn same(a: &Block, b: &Block) -> bool {
    a.shape == b.shape
        && a.wheel == b.wheel
        && a.color == b.color
        && bits(a.pos) == bits(b.pos)
        && bits(a.size) == bits(b.size)
        && [a.pitch, a.roll, a.yaw].map(f32::to_bits) == [b.pitch, b.roll, b.yaw].map(f32::to_bits)
}

#[derive(Default)]
pub(super) struct Checkpoint {
    #[cfg(test)]
    pub(super) hits: usize,
    key: Option<Key>,
    prefix: Vec<Block>,
    pixels: Pixels,
}

// A complete, unlit draw leaves the pre-lighting checkpoint in Pass::frame.
// Keep a separate snapshot only while later draws or effects need that buffer.
#[derive(Default)]
enum Pixels {
    #[default]
    Learning,
    InFrame,
    Saved(FrameBuffer),
}

pub(super) enum Plan {
    Draw,
    Capture(usize),
    Resume(usize),
}

impl Checkpoint {
    pub(super) fn plan(
        &mut self,
        indoor: bool,
        view: View,
        environment: Environment,
        tile: (i32, i32),
        blocks: &[Block],
    ) -> Plan {
        let size = view.pixels();
        if !indoor || usize::from(size.width) * usize::from(size.height) > 320_000 {
            if self.key.is_some() {
                *self = Self::default();
            }
            return Plan::Draw;
        }
        let key = Key {
            view,
            environment,
            tile,
        };
        if self.key != Some(key) {
            self.key = Some(key);
            self.pixels = Pixels::Learning;
            self.prefix.clear();
            self.prefix
                .extend_from_slice(&blocks[..blocks.len().min(16_384)]);
            return Plan::Draw;
        }
        let common = self
            .prefix
            .iter()
            .zip(blocks)
            .take_while(|(a, b)| same(a, b))
            .count();
        if common == self.prefix.len() && !matches!(self.pixels, Pixels::Learning) {
            #[cfg(test)]
            {
                self.hits += 1;
            }
            return Plan::Resume(common);
        }
        // A shorter prefix has different depth. Start again at the sky.
        self.prefix.truncate(common);
        self.pixels = Pixels::Learning;
        Plan::Capture(common)
    }

    // A complete first draw can seed the checkpoint without a speculative
    // snapshot. Never treat a capped or partially matched prefix as complete.
    pub(super) fn retain_complete(&mut self, count: usize) {
        if self.key.is_some() && self.prefix.len() == count {
            self.pixels = Pixels::InFrame;
        }
    }

    // Called at the prefix boundary, before any suffix or lighting writes.
    pub(super) fn prepare_suffix(&mut self, frame: &mut FrameBuffer, will_write: bool) {
        if !will_write {
            // No suffix, point lights or fog: presentation only reads the frame.
            if let Pixels::Saved(saved) = std::mem::replace(&mut self.pixels, Pixels::InFrame) {
                *frame = saved;
            }
        } else if let Pixels::Saved(saved) = &self.pixels {
            frame.clone_from(saved);
        } else {
            self.pixels = Pixels::Saved(frame.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bmux_tui::geometry::Rect;
    use bmux_tui_components::world::{Camera, Vec3};

    #[test]
    fn checkpoint_only_copies_before_writes_and_restores_the_clean_prefix() {
        let view = View::new(
            &Camera::new(Vec3::ZERO, Vec3::new(0., 0., -1.)),
            Rect::new(0, 0, 16, 8).size(),
            2.,
        )
        .unwrap();
        let env = Environment::default();
        let mut cache = Checkpoint::default();
        let mut frame = FrameBuffer::new();
        frame.resize_pixels(view.pixels());
        frame.clear(env.sky);
        let clean = frame.digest();
        let mark = super::super::rgb(0xab1234).rgb().unwrap();
        let blocks = [Block::new(Pos::default(), 1., 1., 1., 0); 2];
        let plan =
            |cache: &mut Checkpoint, n: usize| cache.plan(true, view, env, (0, 0), &blocks[..n]);
        assert!(matches!(plan(&mut cache, 1), Plan::Draw));
        cache.retain_complete(1);
        assert!(matches!(plan(&mut cache, 1), Plan::Resume(1)));
        cache.prepare_suffix(&mut frame, false);
        assert!(matches!(cache.pixels, Pixels::InFrame));
        // Unchanged, suffix appended, lights only, then neither.
        for (n, writes) in [(1, false), (2, true), (1, true), (1, false)] {
            assert!(matches!(plan(&mut cache, n), Plan::Resume(1)));
            cache.prepare_suffix(&mut frame, writes);
            assert_eq!(frame.digest(), clean);
            assert_eq!(matches!(cache.pixels, Pixels::Saved(_)), writes);
            if writes {
                frame.clear(mark);
                assert_ne!(frame.digest(), clean);
            }
        }
        assert!(matches!(plan(&mut cache, 0), Plan::Capture(0)));
        cache.prepare_suffix(&mut frame, true);
        assert!(matches!(cache.pixels, Pixels::Saved(_)));
        assert!(matches!(
            cache.plan(false, view, env, (0, 0), &blocks),
            Plan::Draw
        ));
        assert!(matches!(plan(&mut cache, 1), Plan::Draw));
        cache.retain_complete(2); // More drawn than the stored prefix covers.
        assert!(matches!(plan(&mut cache, 1), Plan::Capture(1)));
    }
}
