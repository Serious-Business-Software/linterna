use game::{Inputs, Space};
use render::present::Camera;

use super::{
    ActionMap, DefaultResolver, DesktopText, DeviceEvent, HostEvent, InputBackend, LiveInput,
    PadId, Rumble, RumbleError, TextEvent, TextReport,
};

/// A queue of host events that a window backend fills as callbacks arrive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueuedInput {
    events: Vec<HostEvent>,
}

impl QueuedInput {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, event: HostEvent) {
        self.events.push(event);
    }

    pub fn push_device(&mut self, event: DeviceEvent) {
        self.events.push(HostEvent::Device(event));
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

impl InputBackend for QueuedInput {
    fn drain(&mut self, out: &mut Vec<HostEvent>) {
        out.append(&mut self.events);
    }

    fn rumble(&mut self, _pad: PadId, _effect: Rumble) -> Result<(), RumbleError> {
        Err(RumbleError::Unsupported)
    }
}

/// Platform adapters, each drained exactly once per frame, in registration order.
#[derive(Default)]
pub struct FrameAdapters {
    adapters: Vec<Box<dyn InputBackend>>,
}

impl FrameAdapters {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, adapter: impl InputBackend + 'static) {
        self.push_boxed(Box::new(adapter));
    }

    pub fn push_boxed(&mut self, adapter: Box<dyn InputBackend>) {
        self.adapters.push(adapter);
    }

    pub fn len(&self) -> usize {
        self.adapters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.adapters.is_empty()
    }

    pub fn drain_into(&mut self, out: &mut Vec<HostEvent>) {
        for adapter in &mut self.adapters {
            adapter.drain(out);
        }
    }

    /// Asks every adapter to report its pads' axis positions on the next drain.
    pub fn resync_pads(&mut self) {
        for adapter in &mut self.adapters {
            adapter.resync_pads();
        }
    }

    pub fn rumble(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError> {
        let mut last = Err(RumbleError::Unsupported);
        for adapter in &mut self.adapters {
            match adapter.rumble(pad, effect) {
                Ok(()) => return Ok(()),
                Err(error) => last = Err(error),
            }
        }
        last
    }
}

/// The desktop runner's input: one frame batch, one sample per due tick, default resolver.
pub struct RunnerInput {
    live: LiveInput,
    resolver: DefaultResolver,
    window: QueuedInput,
    adapters: FrameAdapters,
    events: Vec<HostEvent>,
    text: DesktopText,
    viewport: [u32; 2],
    focused: bool,
    /// Where this frame's adapter events start in `events`, after the window queue's.
    adapter_start: usize,
}

impl RunnerInput {
    pub fn new(map: ActionMap, viewport: [u32; 2]) -> Self {
        Self {
            live: LiveInput::new(map, viewport),
            resolver: DefaultResolver,
            window: QueuedInput::new(),
            adapters: FrameAdapters::new(),
            events: Vec::new(),
            text: DesktopText::new(),
            viewport,
            focused: true,
            adapter_start: 0,
        }
    }

    pub fn from_adapters(
        map: ActionMap,
        viewport: [u32; 2],
        adapters: impl IntoIterator<Item = Box<dyn InputBackend>>,
    ) -> Self {
        let mut input = Self::new(map, viewport);
        for adapter in adapters {
            input.adapters.push_boxed(adapter);
        }
        input
    }

    /// Registers one platform adapter. Every adapter drains once per `begin_frame`.
    pub fn add_adapter(&mut self, adapter: impl InputBackend + 'static) {
        self.adapters.push(adapter);
    }

    pub fn with_adapter(mut self, adapter: impl InputBackend + 'static) -> Self {
        self.add_adapter(adapter);
        self
    }

    pub fn push(&mut self, event: HostEvent) {
        self.window.push(event);
    }

    pub fn push_device(&mut self, event: DeviceEvent) {
        self.window.push_device(event);
    }

    /// Releases all currently held and tapped keyboard keys without changing capture mode or other devices.
    pub fn clear_keys(&mut self) {
        self.live.clear_keys();
    }

    /// Releases held and tapped keyboard keys, pointer buttons/wheel, gamepad buttons/axes, and
    /// touch gestures without altering capture mode, cursor position, or pad slot assignments. The pads report
    /// their axis positions again on the next frame, so a stick still held then reads where it is.
    pub fn clear_controls(&mut self) {
        self.live.clear_controls();
        self.adapters.resync_pads();
    }

    /// The events this frame's adapters delivered (desktop keys, mouse and pads), not those queued with `push`.
    pub fn adapter_events(&self) -> &[HostEvent] {
        &self.events[self.adapter_start.min(self.events.len())..]
    }

    /// Every event this frame delivered, the window queue's first, as `LiveInput` read them.
    pub fn frame_events(&self) -> &[HostEvent] {
        &self.events
    }

    pub fn window_mut(&mut self) -> &mut QueuedInput {
        &mut self.window
    }

    /// Feed one platform text report into the desktop translator. Pending key text waits for
    /// the next `begin_frame`, which flushes it exactly once.
    pub fn push_text(&mut self, report: TextReport) {
        let mut events = Vec::new();
        self.text.translate(report, &mut events);
        for event in events {
            self.window.push(HostEvent::Text(event));
        }
    }

    pub fn set_viewport(&mut self, viewport: [u32; 2]) {
        if viewport != self.viewport {
            self.viewport = viewport;
            self.live.ingest(&[HostEvent::Viewport(viewport)]);
        }
    }

    /// Delivers the window queue and one drain per adapter, then ingests the ordered batch.
    pub fn begin_frame(&mut self) {
        self.begin_frame_with(|_| {});
    }

    /// [`RunnerInput::begin_frame`] with the batch passed through `filter`, which leaves in it what the game and its
    /// UI may see.
    pub fn begin_frame_with(&mut self, filter: impl FnOnce(&mut Vec<HostEvent>)) {
        let mut flushed = Vec::new();
        self.text.flush(&mut flushed);
        for event in flushed {
            self.window.push(HostEvent::Text(event));
        }
        let mut events = std::mem::take(&mut self.events);
        events.clear();
        self.window.drain(&mut events);
        self.adapter_start = events.len();
        self.adapters.drain_into(&mut events);
        let was_focused = self.focused;
        for event in &events {
            if let HostEvent::Device(DeviceEvent::Focus(focused)) = event {
                self.focused = *focused;
            }
        }
        if was_focused && !self.focused {
            self.stop_rumble();
        }
        filter(&mut events);
        self.live.ingest(&events);
        self.events = events;
    }

    /// Submit best-effort rumble to the pad assigned to `player`, if focused and connected.
    pub fn rumble(&mut self, player: usize, effect: Rumble) -> Result<(), RumbleError> {
        if !self.focused {
            return Err(RumbleError::Unavailable);
        }
        let pad = self
            .live
            .pad_for_player(player)
            .ok_or(RumbleError::Disconnected)?;
        self.adapters.rumble(pad, effect)
    }

    fn stop_rumble(&mut self) {
        let pads: Vec<_> = (0..4)
            .filter_map(|player| self.live.pad_for_player(player))
            .collect();
        for pad in pads {
            let _ = self.adapters.rumble(pad, Rumble::default());
        }
    }

    pub fn take_tick_inputs(&mut self, camera: &Camera, space: Space) -> Inputs {
        self.sample(camera, space)
    }

    pub fn sample(&mut self, camera: &Camera, space: Space) -> Inputs {
        self.live.sample(&self.resolver, camera, space)
    }

    pub fn set_map(&mut self, map: ActionMap) {
        self.live.set_map(map);
    }

    /// Maps pointers and contacts through `setup`'s frame onto its screen from now on (E5 rule 7).
    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.live.set_screen(setup);
    }

    pub fn set_pointer_mode(&mut self, mode: Option<game::d3::PointerMode3d>, locked: bool) {
        self.live.set_pointer_mode(mode, locked);
    }

    pub fn take_text(&mut self, out: &mut Vec<TextEvent>) {
        self.live.take_text(out);
    }

    pub fn pad_for_player(&self, player: usize) -> Option<PadId> {
        self.live.pad_for_player(player)
    }

    pub fn live(&self) -> &LiveInput {
        &self.live
    }

    pub fn live_mut(&mut self) -> &mut LiveInput {
        &mut self.live
    }
}
