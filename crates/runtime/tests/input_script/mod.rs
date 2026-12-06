//! Deterministic native delivery and browser snapshot sources.

use std::collections::{HashSet, VecDeque};

use runtime::input::{
    DeviceEvent as D, HostEvent as H, InputBackend, PadAxis, PadButton, PadId, Rumble, RumbleError,
    TextEvent,
};

pub struct Snapshot {
    pub id: PadId,
    pub x: f32,
    pub south: bool,
}

pub struct Script {
    frames: VecDeque<Vec<H>>,
    queued: Vec<H>,
    snapshots: Vec<Snapshot>,
    connected: HashSet<PadId>,
    rumble: bool,
    output: Vec<(PadId, Rumble)>,
}

impl Script {
    pub fn new() -> Self {
        Self::from_frames([])
    }

    pub fn from_frames(frames: impl IntoIterator<Item = Vec<H>>) -> Self {
        Self {
            frames: frames.into_iter().collect(),
            queued: Vec::new(),
            snapshots: Vec::new(),
            connected: HashSet::new(),
            rumble: false,
            output: Vec::new(),
        }
    }

    pub fn with_rumble() -> Self {
        Self {
            rumble: true,
            ..Self::new()
        }
    }

    pub fn take_output(&mut self) -> Vec<(PadId, Rumble)> {
        std::mem::take(&mut self.output)
    }

    pub fn push(&mut self, events: Vec<H>) {
        self.queued.extend(events);
    }

    pub fn snapshot(&mut self, mut native: Vec<H>, reports: &[Snapshot]) {
        for old in &self.snapshots {
            if !reports.iter().any(|report| report.id == old.id) {
                native.push(H::Device(D::PadDisconnected(old.id)));
            }
        }
        let mut sorted: Vec<_> = reports.iter().collect();
        sorted.sort_by_key(|report| report.id);
        for report in sorted {
            let old = self.snapshots.iter().find(|old| old.id == report.id);
            if old.is_none() {
                native.push(H::Device(D::PadConnected(report.id)));
            }
            if old.map_or(0., |old| old.x) != report.x {
                native.push(H::Device(D::PadAxis(report.id, PadAxis::LeftX, report.x)));
            }
            if old.is_some_and(|old| old.south) != report.south {
                native.push(H::Device(D::PadButton(
                    report.id,
                    PadButton::South,
                    report.south,
                )));
            }
        }
        self.snapshots = reports
            .iter()
            .map(|report| Snapshot {
                id: report.id,
                x: report.x,
                south: report.south,
            })
            .collect();
        self.frames.push_back(native);
    }

    pub fn native_text(&mut self, ime: Option<&str>, platform: Option<&str>) {
        self.queued.extend(
            ime.into_iter()
                .chain(platform.filter(|payload| Some(*payload) != ime))
                .map(|text| H::Text(TextEvent::Commit(text.into()))),
        );
    }
}

impl InputBackend for Script {
    fn drain(&mut self, out: &mut Vec<H>) {
        let first = out.len();
        if let Some(frame) = self.frames.pop_front() {
            out.extend(frame);
        }
        out.append(&mut self.queued);
        for event in &out[first..] {
            match event {
                H::Device(D::PadConnected(id)) => {
                    self.connected.insert(*id);
                }
                H::Device(D::PadDisconnected(id)) => {
                    self.connected.remove(id);
                }
                _ => {}
            }
        }
    }

    fn rumble(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError> {
        if !self.connected.contains(&pad) {
            return Err(RumbleError::Disconnected);
        }
        if !self.rumble {
            return Err(RumbleError::Unsupported);
        }
        self.output.push((pad, effect));
        Ok(())
    }
}
