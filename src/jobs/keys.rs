//! Share immutable change-map keys, never a seat's state or a map lookup result.
use crate::model::Game;
use std::{borrow::Cow, sync::OnceLock};

const SEATS: usize = 128;

pub(crate) struct SeatKeys<T> {
    make: fn(usize) -> T,
    slots: [OnceLock<T>; SEATS],
}

impl<T: Clone> SeatKeys<T> {
    pub(crate) const fn new(make: fn(usize) -> T) -> Self {
        Self {
            make,
            slots: [const { OnceLock::new() }; SEATS],
        }
    }

    pub(crate) fn get(&self, i: usize) -> Cow<'_, T> {
        // Cache up to the server seat limit without imposing it on local saves.
        match self.slots.get(i) {
            Some(slot) => Cow::Borrowed(slot.get_or_init(|| (self.make)(i))),
            None => Cow::Owned((self.make)(i)),
        }
    }
}

// Zero is a real value for some activities. Sparse fields remove it at the caller.
pub(crate) fn store(g: &mut Game, key: &str, value: i32) {
    if let Some(old) = g.changes.get_mut(key) {
        *old = value;
    } else {
        g.changes.insert(key.to_owned(), value);
    }
}

pub(crate) static STREET_RIDER: SeatKeys<String> =
    SeatKeys::new(|i| format!("service/street/rider/{i}"));
