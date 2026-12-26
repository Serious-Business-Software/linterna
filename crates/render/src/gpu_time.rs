//! How long the GPU works on each composed frame, from timestamps at the start of the first pass and the end of the
//! last one. Results come a few frames late and are read without waiting for the GPU.

use crate::gpu::Gpu;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Frames that can be on their way at once. A frame with no free place is not timed.
const SLOTS: usize = 6;
/// Two timestamps, padded to what a resolved query set must be aligned to.
const STRIDE: u64 = wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT;
const PAIR: u64 = 16;

enum Slot {
    Free,
    /// Drawn, in an encoder the caller submits before the next call.
    Recorded,
    /// The GPU is at work on it. Its timestamps are copied out only once it is done: Metal does not make a copy wait
    /// for the pass that writes them.
    Drawing(Arc<AtomicBool>),
    Reading(Arc<AtomicBool>),
}

/// Times composed frames on a device made with [`features`].
pub struct GpuTimer {
    queries: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    read: Vec<wgpu::Buffer>,
    slots: Vec<Slot>,
    /// The next slot to use, and to read: frames finish in the order they were drawn.
    next: usize,
    oldest: usize,
    /// The slot of the frame being drawn.
    current: Option<usize>,
    nanos_per_tick: f64,
    last_end: u64,
    times: Vec<u64>,
}

/// The device features a [`GpuTimer`] needs, or none when `offered` lacks them.
pub fn features(offered: wgpu::Features) -> wgpu::Features {
    offered & wgpu::Features::TIMESTAMP_QUERY
}

/// The GPU's own time on a frame, in ticks. A frame may start while the one before it is still being drawn, and that
/// part belongs to the earlier frame.
pub fn busy_ticks(start: u64, end: u64, last_end: u64) -> u64 {
    end.saturating_sub(start.max(last_end))
}

fn flag() -> (Arc<AtomicBool>, Arc<AtomicBool>) {
    let flag = Arc::new(AtomicBool::new(false));
    (flag.clone(), flag)
}

impl GpuTimer {
    /// A timer for `gpu`, or `None` when its device has no timestamps.
    pub fn new(gpu: &Gpu) -> Option<GpuTimer> {
        let device = &gpu.device;
        if features(device.features()).is_empty() {
            return None;
        }
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        use wgpu::BufferUsages as Usage;
        Some(GpuTimer {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("frame time"),
                ty: wgpu::QueryType::Timestamp,
                count: 2 * SLOTS as u32,
            }),
            resolved: buffer(
                "frame time",
                STRIDE * SLOTS as u64,
                Usage::QUERY_RESOLVE | Usage::COPY_SRC,
            ),
            read: (0..SLOTS)
                .map(|_| buffer("frame time read", PAIR, Usage::MAP_READ | Usage::COPY_DST))
                .collect(),
            slots: (0..SLOTS).map(|_| Slot::Free).collect(),
            next: 0,
            oldest: 0,
            current: None,
            nanos_per_tick: f64::from(gpu.queue.get_timestamp_period()),
            last_end: 0,
            times: Vec::new(),
        })
    }

    /// Starts a frame: collects what has finished and takes a slot if one is free.
    pub(crate) fn begin(&mut self, gpu: &Gpu) {
        self.collect(gpu);
        self.current = matches!(self.slots[self.next], Slot::Free).then_some(self.next);
        if self.current.is_some() {
            self.next = (self.next + 1) % SLOTS;
        }
    }

    /// The timestamp the frame's first pass writes as it begins.
    pub(crate) fn first(&self) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let slot = self.current? as u32;
        Some(wgpu::RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(2 * slot),
            end_of_pass_write_index: None,
        })
    }

    /// The timestamp the frame's last pass writes as it ends.
    pub(crate) fn last(&self) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let slot = self.current? as u32;
        Some(wgpu::RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: None,
            end_of_pass_write_index: Some(2 * slot + 1),
        })
    }

    /// Ends the frame: its last pass has been recorded.
    pub(crate) fn finish(&mut self) {
        if let Some(slot) = self.current.take() {
            self.slots[slot] = Slot::Recorded;
        }
    }

    /// Copies the finished frame's timestamps out of `slot` and asks to read them.
    fn read_out(&self, gpu: &Gpu, slot: usize) -> Arc<AtomicBool> {
        let (first, at) = (2 * slot as u32, STRIDE * slot as u64);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&self.queries, first..first + 2, &self.resolved, at);
        encoder.copy_buffer_to_buffer(&self.resolved, at, &self.read[slot], 0, PAIR);
        gpu.queue.submit([encoder.finish()]);
        let (ready, done) = flag();
        self.read[slot]
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| {
                done.store(r.is_ok(), Ordering::Release);
            });
        ready
    }

    fn collect(&mut self, gpu: &Gpu) {
        for slot in &mut self.slots {
            if matches!(slot, Slot::Recorded) {
                let (ready, done) = flag();
                gpu.queue
                    .on_submitted_work_done(move || done.store(true, Ordering::Release));
                *slot = Slot::Drawing(ready);
            }
        }
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        for i in 0..SLOTS {
            if matches!(&self.slots[i], Slot::Drawing(ready) if ready.load(Ordering::Acquire)) {
                self.slots[i] = Slot::Reading(self.read_out(gpu, i));
            }
        }
        while let Slot::Reading(ready) = &self.slots[self.oldest]
            && ready.load(Ordering::Acquire)
        {
            let buffer = &self.read[self.oldest];
            let mut pair = [0u64; 2];
            if let Ok(bytes) = buffer.slice(..).get_mapped_range() {
                pair.copy_from_slice(bytemuck::cast_slice(&bytes));
            }
            buffer.unmap();
            let [start, end] = pair;
            let ticks = busy_ticks(start, end, self.last_end);
            self.last_end = self.last_end.max(end);
            self.times.push((ticks as f64 * self.nanos_per_tick) as u64);
            self.slots[self.oldest] = Slot::Free;
            self.oldest = (self.oldest + 1) % SLOTS;
        }
    }

    /// Moves the finished frames' times, in nanoseconds and in order, into `into`.
    pub fn take(&mut self, gpu: &Gpu, into: &mut Vec<u64>) {
        self.collect(gpu);
        into.append(&mut self.times);
    }
}
