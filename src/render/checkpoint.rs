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
    pixels: Option<FrameBuffer>,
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
        frame: &mut FrameBuffer,
    ) -> Plan {
        let size = view.pixels();
        if !indoor || usize::from(size.width) * usize::from(size.height) > 320_000 {
            *self = Self::default();
            return Plan::Draw;
        }
        let key = Key {
            view,
            environment,
            tile,
        };
        if self.key != Some(key) {
            self.key = Some(key);
            self.pixels = None;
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
        if common == self.prefix.len()
            && let Some(saved) = &self.pixels
        {
            #[cfg(test)]
            {
                self.hits += 1;
            }
            frame.clone_from(saved);
            return Plan::Resume(common);
        }
        // A shorter prefix has different depth. Start again at the sky.
        self.prefix.truncate(common);
        self.pixels = None;
        Plan::Capture(common)
    }

    pub(super) fn capture(&mut self, frame: &FrameBuffer) {
        self.pixels = Some(frame.clone());
    }
}
