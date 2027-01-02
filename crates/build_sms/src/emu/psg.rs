//! Texas Instruments SN76489 4-Channel PSG hardware emulator (I/O port `0x7F` / `0x7E`).

/// Emulated SN76489 Programmable Sound Generator register file and write trace.
#[derive(Clone, Debug)]
pub struct Sn76489 {
    tone_dividers: [u16; 3],
    noise_ctrl: u8,
    attenuation: [u8; 4],
    latched_channel: u8,
    latched_is_volume: bool,
    writes: Vec<u8>,
    tone_commands: usize,
}

impl Default for Sn76489 {
    fn default() -> Sn76489 {
        Self::new()
    }
}

impl Sn76489 {
    pub fn new() -> Sn76489 {
        Sn76489 {
            tone_dividers: [0; 3],
            noise_ctrl: 0,
            attenuation: [0x0F; 4],
            latched_channel: 0,
            latched_is_volume: false,
            writes: Vec::new(),
            tone_commands: 0,
        }
    }

    pub fn write(&mut self, byte: u8) {
        self.writes.push(byte);
        if (byte & 0x80) != 0 {
            let ch = (byte >> 5) & 0x03;
            let is_vol = (byte & 0x10) != 0;
            let data4 = byte & 0x0F;
            self.latched_channel = ch;
            self.latched_is_volume = is_vol;
            if is_vol {
                self.attenuation[usize::from(ch)] = data4;
            } else if ch < 3 {
                let idx = usize::from(ch);
                self.tone_dividers[idx] = (self.tone_dividers[idx] & 0x03F0) | u16::from(data4);
                self.tone_commands += 1;
            } else {
                self.noise_ctrl = data4 & 0x07;
            }
        } else if !self.latched_is_volume {
            let ch = usize::from(self.latched_channel);
            if ch < 3 {
                let hi6 = u16::from(byte & 0x3F) << 4;
                self.tone_dividers[ch] = (self.tone_dividers[ch] & 0x000F) | hi6;
            } else {
                self.noise_ctrl = byte & 0x07;
            }
        }
    }

    pub fn tone_divider(&self, channel: usize) -> u16 {
        self.tone_dividers[channel.min(2)]
    }

    pub fn attenuation(&self, channel: usize) -> u8 {
        self.attenuation[channel.min(3)]
    }

    pub fn noise_ctrl(&self) -> u8 {
        self.noise_ctrl
    }

    pub fn writes(&self) -> &[u8] {
        &self.writes
    }

    pub fn tone_commands_seen(&self) -> usize {
        self.tone_commands
    }
}
