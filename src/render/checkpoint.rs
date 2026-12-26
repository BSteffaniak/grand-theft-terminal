//! One pre-lighting checkpoint per seat. The indoor key light is fixed, but
//! doors, actors and props are not. Learn an ordered subsequence, not just
//! a prefix: even the entire skyline comes *after* the live actors.
use super::{Block, Environment, FrameBuffer, Pos, View};
use bmux_tui_components::raster3d::Part;

const MAX_BLOCKS: usize = 16_384;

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
    pub(super) bypass: bool,
    #[cfg(test)]
    pub(super) hits: usize,
    #[cfg(test)]
    pub(super) reused_after_gap: usize,
    #[cfg(test)]
    pub(super) first_change: Option<(usize, Block, Block)>,
    key: Option<Key>,
    stable: Vec<Block>,
    live: Vec<Block>,
    prefix_only: bool,
    // Only a fully covered, pre-fog layer is independent of the clear RGB.
    covered: bool,
    pixels: Pixels,
    /// The stable blocks for `bmux_raster3d`, which keeps their pixels itself.
    room: Part,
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
        #[cfg(test)]
        {
            self.reused_after_gap = 0;
        }
        #[cfg(test)]
        if self.bypass {
            return Plan::Draw;
        }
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
        if self
            .key
            .is_none_or(|old| old.view != view || old.tile != tile)
        {
            self.key = Some(key);
            self.covered = false;
            self.prefix_only = false;
            self.pixels = Pixels::Learning;
            self.stable.clear();
            self.stable
                .extend_from_slice(&blocks[..blocks.len().min(MAX_BLOCKS)]);
            return Plan::Draw;
        }
        // Lighting never changes the sequence of mesh inputs. Recapture that
        // sequence on this draw rather than drawing everything, forgetting it,
        // then capturing again next paint. Sky is only the clear value before
        // finish: it can change without recapture iff no clear pixel survives.
        let mut previous = self.key.replace(key).unwrap().environment;
        if self.covered && environment.fog == super::Fog::None {
            previous.sky = environment.sky;
        }
        if previous != environment {
            self.pixels = Pixels::Learning;
        }
        self.live.clear();
        let old = self.stable.len();
        let common = self
            .stable
            .iter()
            .zip(blocks)
            .take_while(|(a, b)| same(a, b))
            .count();
        if common == old {
            return if matches!(self.pixels, Pixels::Learning) {
                Plan::Capture(old)
            } else {
                Plan::Resume(old)
            };
        }
        #[cfg(test)]
        if self.first_change.is_none()
            && let Some(&new) = blocks.get(common)
        {
            self.first_change = Some((common, self.stable[common], new));
        }
        let mut cursor = common;
        // Find each retained draw in order. Only skip over live draws when
        // they can be depth-checked below. A bounded search can cost a miss,
        // never a false hit. On edits retain the other exact matches, so a
        // moving lift doesn't evict all the architecture following it.
        let mut budget = if self.prefix_only { 0 } else { 8 * MAX_BLOCKS };
        // Anchor the unchanged tail before searching through a crowd. The
        // number of moving parts can exceed the lookahead or search budget.
        let tail = if self.prefix_only || blocks.len() > MAX_BLOCKS {
            0
        } else {
            self.stable[common..]
                .iter()
                .rev()
                .zip(blocks[common..].iter().rev())
                .take_while(|(a, b)| same(a, b))
                .count()
        };
        let split = blocks.len() - tail;
        let mut indices = 0..old;
        let mut searching = true;
        self.stable.retain(|part| {
            let i = indices.next().unwrap();
            if i < common || i >= old - tail {
                return true;
            }
            if !searching {
                return false;
            }
            let rest = &blocks[cursor..split];
            let limit = rest.len().min(1 + budget.min(512));
            if let Some(i) = rest[..limit].iter().position(|b| same(part, b)) {
                self.live.extend_from_slice(&rest[..i]);
                cursor += i + 1;
                budget -= i;
                true
            } else {
                budget = budget.saturating_sub(limit);
                searching = budget != 0 && !rest.is_empty();
                false
            }
        });
        if tail != 0 {
            self.live.extend_from_slice(&blocks[cursor..split]);
            cursor = blocks.len();
        }
        // Don't probe a crowd to rescue a smaller tail. Keep just the exact
        // prefix and draw the rest once, in source order. This is a work
        // limit, never a relaxation of the equality or depth tests.
        if self.live.len() > self.stable.len() - common {
            self.stable.truncate(common);
            self.live.clear();
            cursor = common;
        }
        if self.stable.len() == old && !matches!(self.pixels, Pixels::Learning) {
            #[cfg(test)]
            {
                self.reused_after_gap = old - common;
            }
            return Plan::Resume(cursor);
        }
        self.pixels = Pixels::Learning;
        Plan::Capture(cursor)
    }

    // Opaque meshes use strict inverse-depth tests: equal depth keeps the
    // first draw. Compare the nearest live and stable samples before moving
    // interleaved draws to the end. Conversion to z is monotone; rounding
    // different depths to the same z just causes a conservative fallback.
    fn overlap(&self, probe: &FrameBuffer) -> Option<bool> {
        let Pixels::Saved(base) = &self.pixels else {
            unreachable!()
        };
        let size = probe.pixels();
        let mut visible = false;
        for y in 0..size.height {
            for x in 0..size.width {
                if let Some(z) = probe.depth(x, y) {
                    match base.depth(x, y) {
                        Some(other) if z == other => return None,
                        Some(other) if z > other => (),
                        _ => visible = true,
                    }
                }
            }
        }
        Some(visible)
    }

    // On a tie abandon the speculative ordering for this view, including
    // on subsequent paints. The caller starts over at terrain this paint.
    pub(super) fn replay(
        &mut self,
        pass: &mut super::Pass,
        plan: Plan,
        blocks: &[Block],
        mut draw: impl FnMut(&mut super::Pass, &[Block]),
    ) -> bool {
        let key = self.key.unwrap();
        let end = match plan {
            Plan::Capture(end) => {
                draw(pass, &self.stable);
                // Inspect the layer itself, before live objects or effects can
                // fill any holes. Recheck only when that layer is rebuilt.
                let size = pass.frame.pixels();
                self.covered = (0..size.height)
                    .all(|y| (0..size.width).all(|x| pass.frame.depth(x, y).is_some()));
                end
            }
            Plan::Resume(end) => end,
            Plan::Draw => unreachable!(),
        };
        let suffix = &blocks[end..];
        let writes = !suffix.is_empty()
            || !pass.lights.is_empty()
            || key.environment.fog != super::Fog::None;
        if self.live.is_empty() {
            self.prepare_suffix(&mut pass.frame, writes);
        } else {
            // Reuse the output allocation as the probe. No third depth buffer.
            if !matches!(self.pixels, Pixels::Saved(_)) {
                self.pixels = Pixels::Saved(pass.frame.clone());
            }
            pass.raster
                .begin(&mut pass.frame, &key.view, &key.environment);
            // The probe starts empty. Anything that loses every depth test
            // against earlier live draws must also lose with stable geometry
            // present. Compact in order; never redraw those instances.
            self.live.retain(|part| {
                let before = pass.raster.stats().pixels_written;
                draw(pass, std::slice::from_ref(part));
                pass.raster.stats().pixels_written != before
            });
            let Some(visible) = self.overlap(&pass.frame) else {
                #[cfg(test)]
                {
                    self.reused_after_gap = 0;
                }
                self.prefix_only = true;
                self.covered = false;
                self.pixels = Pixels::Learning;
                self.stable.clear();
                self.stable
                    .extend_from_slice(&blocks[..blocks.len().min(MAX_BLOCKS)]);
                return false;
            };
            self.prepare_suffix(&mut pass.frame, true);
            if visible {
                draw(pass, &self.live);
            }
        }
        draw(pass, suffix);
        #[cfg(test)]
        if matches!(plan, Plan::Resume(_)) {
            self.hits += 1;
        }
        true
    }

    /// [`Self::replay`] for `bmux_raster3d`: the stable blocks as a part, then the others. Of
    /// a live and a stable surface at exactly one depth the stable one shows.
    pub(super) fn record(
        &mut self,
        pass: &mut super::Pass,
        plan: Plan,
        blocks: &[Block],
        mut draw: impl FnMut(&mut super::Pass, &[Block]),
    ) {
        let end = match plan {
            Plan::Capture(end) => {
                draw(pass, &self.stable);
                self.room = pass.raster.take_part();
                self.pixels = Pixels::InFrame;
                end
            }
            Plan::Resume(end) => end,
            Plan::Draw => unreachable!(),
        };
        pass.raster.parts.push(self.room.clone());
        draw(pass, &self.live);
        draw(pass, &blocks[end..]);
        #[cfg(test)]
        if matches!(plan, Plan::Resume(_)) {
            self.hits += 1;
        }
    }

    // A complete first draw can seed the checkpoint without a speculative
    // snapshot. Never treat a capped or partially matched prefix as complete.
    pub(super) fn retain_complete(&mut self, count: usize) {
        if self.key.is_some() && self.stable.len() == count {
            self.pixels = Pixels::InFrame;
        }
    }

    // Called at the prefix boundary, before any suffix or lighting writes.
    fn prepare_suffix(&mut self, frame: &mut FrameBuffer, will_write: bool) {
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
    fn changed_horizon_clears_uncovered_samples_like_a_fresh_draw() {
        crate::stage::classic_only();
        use super::super::{Pass, rgb};
        let view = View::new(
            &Camera::new(Vec3::ZERO, Vec3::new(0., 0., -1.)),
            Rect::new(0, 0, 16, 8).size(),
            2.,
        )
        .unwrap();
        let mut cache = Checkpoint::default();
        let mut pass = Pass::default();
        let mut baseline = FrameBuffer::new();
        baseline.resize_pixels(view.pixels());
        for sky in [0x123456, 0x123456, 0x123457, 0x123457] {
            let env = Environment {
                sky: rgb(sky).rgb().unwrap(),
                ..Environment::default()
            };
            baseline.clear(env.sky);
            let plan = cache.plan(true, view, env, (0, 0), &[]);
            if !matches!(plan, Plan::Resume(_)) {
                pass.raster.begin(&mut pass.frame, &view, &env);
            }
            if matches!(plan, Plan::Draw) {
                cache.retain_complete(0);
            } else {
                assert!(cache.replay(&mut pass, plan, &[], |_, b| assert!(b.is_empty())));
            }
            assert_eq!(pass.frame.digest(), baseline.digest());
        }
        assert_eq!(cache.hits, 2);
    }

    #[test]
    fn covered_layer_survives_sky_but_relights_once_and_skips_zero_write_probes() {
        crate::stage::classic_only();
        use super::super::{Pass, Rotations, rgb};
        let view = View::new(
            &Camera::new(Vec3::ZERO, Vec3::new(0., 0., -1.)),
            Rect::new(0, 0, 32, 16).size(),
            2.,
        )
        .unwrap();
        let wall = Block::new(Pos::new(0., 0., 5.), 40., 40., 1., 0x884422);
        let mut actor = Block::new(Pos::new(0., 0., 3.), 1., 1., 1., 0x3366aa);
        let mut pass = Pass::default();
        let mut reference = Pass::default();
        let mut cache = Checkpoint::default();
        for i in 0..5 {
            let env = Environment {
                sky: rgb(0x123450 + i).rgb().unwrap(),
                ambient: if i < 3 { 0.4 } else { 0.6 },
                ..Environment::default()
            };
            actor.color += 1;
            // The second actor loses every depth test to the first. The
            // duplicate wall is intentional: the retained tail has two draws.
            let blocks = [actor, actor, wall, wall];
            let draw = |pass: &mut Pass, batch: &[Block]| {
                pass.draw_blocks(batch, true, &view, &env, &mut Rotations::new());
            };
            reference.raster.begin(&mut reference.frame, &view, &env);
            draw(&mut reference, &blocks);
            let plan = cache.plan(true, view, env, (0, 0), &blocks);
            match i {
                0 => {
                    assert!(matches!(plan, Plan::Draw));
                    continue;
                }
                1 | 3 => {
                    assert!(matches!(plan, Plan::Capture(4)));
                    pass.raster.begin(&mut pass.frame, &view, &env);
                }
                _ => assert!(matches!(plan, Plan::Resume(4))),
            }
            assert_eq!(cache.live.len(), 2);
            assert!(cache.replay(&mut pass, plan, &blocks, draw));
            assert!(cache.covered);
            assert_eq!(cache.live.len(), 1);
            assert_eq!(pass.frame.digest(), reference.frame.digest());
        }
        // More interleaved draws than retained draws: restore source order
        // without probing the oversized group.
        let blocks = [actor, actor, actor, wall, wall];
        let env = cache.key.unwrap().environment;
        assert!(matches!(
            cache.plan(true, view, env, (0, 0), &blocks),
            Plan::Capture(0)
        ));
        assert!(cache.live.is_empty());
    }

    #[test]
    fn exact_edits_invalidate_the_saved_layer() {
        let view = View::new(
            &Camera::new(Vec3::ZERO, Vec3::new(0., 0., -1.)),
            Rect::new(0, 0, 32, 16).size(),
            2.,
        )
        .unwrap();
        let env = Environment::default();
        let mut cache = Checkpoint::default();
        let mut b = Block::new(Pos::new(0., 0., 5.), 1., 1., 1., 0);
        assert!(matches!(
            cache.plan(true, view, env, (0, 0), &[b]),
            Plan::Draw
        ));
        cache.retain_complete(1);
        b.pos.z = f32::from_bits(b.pos.z.to_bits() + 1);
        assert!(matches!(
            cache.plan(true, view, env, (0, 0), &[b]),
            Plan::Capture(0)
        ));
        assert!(matches!(
            cache.plan(true, view, env, (1, 0), &[b]),
            Plan::Draw
        ));
        let mut changed = env;
        changed.ambient += 0.1;
        assert!(matches!(
            cache.plan(true, view, changed, (1, 0), &[b]),
            Plan::Capture(1)
        ));
    }

    #[test]
    fn live_insertions_keep_the_backdrop_but_ties_require_original_order() {
        crate::stage::classic_only();
        use super::super::{Pass, Rotations};
        let view = View::new(
            &Camera::new(Vec3::ZERO, Vec3::new(0., 0., -1.)),
            Rect::new(0, 0, 32, 16).size(),
            2.,
        )
        .unwrap();
        let env = Environment::default();
        let mut pass = Pass::default();
        let mut cache = Checkpoint::default();
        let draw = |pass: &mut Pass, batch: &[Block]| {
            pass.draw_blocks(batch, true, &view, &env, &mut Rotations::new())
        };
        let wall = Block::new(Pos::new(0., 0., 5.), 3., 3., 1., 0x884422);
        let mut actor = wall;
        actor.color = 0x3366aa;
        let mut reference = Pass::default();
        for (i, z) in [3., 7., 2., 8., 5.].into_iter().enumerate() {
            actor.pos.z = z;
            let blocks = [actor, wall];
            reference.raster.begin(&mut reference.frame, &view, &env);
            draw(&mut reference, &blocks);
            let plan = cache.plan(true, view, env, (0, 0), &blocks);
            if i == 0 {
                assert!(matches!(plan, Plan::Draw));
                continue;
            }
            if i == 1 {
                assert!(matches!(plan, Plan::Capture(2)));
                pass.raster.begin(&mut pass.frame, &view, &env);
            } else {
                assert!(matches!(plan, Plan::Resume(2)));
            }
            assert_eq!(cache.stable.len(), 1);
            let ok = cache.replay(&mut pass, plan, &blocks, draw);
            assert_eq!(ok, z != 5.);
            if ok {
                assert_eq!(pass.frame, reference.frame);
            }
        }
        assert!(cache.prefix_only);
        assert!(matches!(
            cache.plan(true, view, env, (0, 0), &[wall]),
            Plan::Capture(0)
        ));
    }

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
