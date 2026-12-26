//! From the game's loop to the device's sound callback, which may run on another thread or in the middle of a tick: a
//! ring of atomics. Neither end waits for the other.

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

#[derive(Debug)]
struct Ring {
    /// Left in the low half, right in the high half. As many as a power of two, so that both counts may wrap round.
    slots: Vec<AtomicU32>,
    written: AtomicUsize,
    read: AtomicUsize,
    missed: AtomicU32,
}

impl Ring {
    fn slot(&self, count: usize) -> &AtomicU32 {
        &self.slots[count & (self.slots.len() - 1)]
    }
}

/// The end the runner fills.
#[derive(Debug)]
pub struct Feed {
    ring: Arc<Ring>,
    most: usize,
}

/// The end the device empties.
#[derive(Debug)]
pub struct Tap(Arc<Ring>);

/// The two ends of a channel that holds up to `frames` samples, left and right counting as one. That is also how late
/// a sound can be heard: 1,764 of them last 40 thousandths of a second.
pub fn channel(frames: usize) -> (Feed, Tap) {
    let slots = (0..frames.max(1).next_power_of_two()).map(|_| AtomicU32::new(0));
    let ring = Arc::new(Ring {
        slots: slots.collect(),
        written: AtomicUsize::new(0),
        read: AtomicUsize::new(0),
        missed: AtomicU32::new(0),
    });
    (
        Feed {
            ring: ring.clone(),
            most: frames,
        },
        Tap(ring),
    )
}

impl Feed {
    /// How many samples fit now.
    pub fn space(&self) -> usize {
        let written = self.ring.written.load(Ordering::Relaxed);
        let waiting = written.wrapping_sub(self.ring.read.load(Ordering::Acquire));
        self.most.saturating_sub(waiting)
    }

    /// Adds samples. Those beyond [`Feed::space`] are dropped.
    pub fn push(&mut self, samples: &[[i16; 2]]) {
        let start = self.ring.written.load(Ordering::Relaxed);
        let samples = &samples[..samples.len().min(self.space())];
        for (i, [left, right]) in samples.iter().enumerate() {
            let both = u32::from(*left as u16) | u32::from(*right as u16) << 16;
            let slot = self.ring.slot(start.wrapping_add(i));
            slot.store(both, Ordering::Relaxed);
        }
        let end = start.wrapping_add(samples.len());
        self.ring.written.store(end, Ordering::Release);
    }

    /// How many samples the device had to go without, silence in their place. It wraps round.
    pub fn missed(&self) -> u32 {
        self.ring.missed.load(Ordering::Relaxed)
    }
}

impl Tap {
    /// Takes the next samples for the device to play, as many as the shorter of the two holds, with silence for those
    /// that are not there. Gives how many were.
    pub fn fill(&mut self, left: &mut [i16], right: &mut [i16]) -> usize {
        let start = self.0.read.load(Ordering::Relaxed);
        let ready = (self.0.written.load(Ordering::Acquire)).wrapping_sub(start);
        let wanted = left.len().min(right.len());
        for (i, (left, right)) in left.iter_mut().zip(right).enumerate() {
            let both = match i < ready {
                true => self.0.slot(start.wrapping_add(i)).load(Ordering::Relaxed),
                false => 0,
            };
            (*left, *right) = (both as u16 as i16, (both >> 16) as u16 as i16);
        }
        let taken = wanted.min(ready);
        self.0
            .read
            .store(start.wrapping_add(taken), Ordering::Release);
        self.0
            .missed
            .fetch_add((wanted - taken) as u32, Ordering::Relaxed);
        taken
    }
}
