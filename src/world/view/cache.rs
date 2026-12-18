//! Per-render-thread FIFO. Only immutable survey products go here; a hit
//! copies into the frame before landscape animation can edit any blocks.
use super::*;
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

// A seed is not a parcel identity (including for synthetic survey lots).
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub(in crate::world) struct Parcel([u32; 8]);

impl From<House> for Parcel {
    fn from(h: House) -> Self {
        Self([
            h.c.x.to_bits(),
            h.c.y.to_bits(),
            h.c.z.to_bits(),
            h.sx.to_bits(),
            h.sz.to_bits(),
            h.yaw.to_bits(),
            h.floors as u32,
            h.seed,
        ])
    }
}

pub(in crate::world) struct Cache<K, V> {
    entries: HashMap<K, V>,
    order: VecDeque<(K, usize)>,
    remaining: usize,
    limit: usize,
}

impl<K: Copy + Eq + Hash, V> Cache<K, V> {
    pub(in crate::world) fn new(limit: usize, budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            remaining: budget,
            limit,
        }
    }

    pub(in crate::world) fn visit(
        &mut self,
        key: K,
        compile: impl FnOnce() -> (V, usize),
        draw: impl FnOnce(&V),
    ) {
        if let Some(value) = self.entries.get(&key) {
            return draw(value);
        }
        let (value, cost) = compile();
        draw(&value);
        while cost > self.remaining || self.entries.len() >= self.limit {
            let Some((old, size)) = self.order.pop_front() else {
                return;
            };
            self.entries.remove(&old);
            self.remaining += size;
        }
        self.order.push_back((key, cost));
        self.remaining -= cost;
        self.entries.insert(key, value);
    }
}

impl<K: Copy + Eq + Hash> Cache<K, Box<[Block]>> {
    pub(super) fn append(
        &mut self,
        key: K,
        out: &mut Vec<Block>,
        build: impl FnOnce(&mut Vec<Block>),
    ) {
        self.visit(
            key,
            || {
                let mut parts = Vec::new();
                build(&mut parts);
                let cost = parts.len();
                (parts.into_boxed_slice(), cost)
            },
            |parts| out.extend_from_slice(parts),
        );
    }
}
