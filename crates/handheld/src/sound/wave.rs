//! WAV files, read where they lie: nothing is copied or decoded ahead.

/// One sound: 8 or 16-bit PCM, mono or stereo.
#[derive(Clone, Copy, Debug)]
pub struct Wave {
    data: &'static [u8],
    rate: u32,
    stereo: bool,
    wide: bool,
}

impl Wave {
    /// Reads a WAV file, or says what is wrong with it.
    pub fn new(file: &'static [u8]) -> Result<Wave, &'static str> {
        const CUT: &str = "the WAV file is cut short";
        if file.get(..4) != Some(b"RIFF") || file.get(8..12) != Some(b"WAVE") {
            return Err("not a WAV file");
        }
        let (mut rest, mut format) = (&file[12..], None);
        while rest.len() >= 8 {
            let size = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
            let end = size.checked_add(8).filter(|end| *end <= rest.len());
            let end = end.ok_or(CUT)?;
            let body = &rest[8..end];
            match &rest[..4] {
                b"fmt " => format = Some(body.get(..16).ok_or(CUT)?),
                b"data" => return Wave::of(format.ok_or("a WAV file without a format")?, body),
                _ => {}
            }
            // Chunks start on even bytes.
            rest = rest.get(end + end % 2..).unwrap_or(&[]);
        }
        Err("a WAV file without samples")
    }

    fn of(format: &[u8], data: &'static [u8]) -> Result<Wave, &'static str> {
        let at = |i: usize| u16::from_le_bytes([format[i], format[i + 1]]);
        // 0xFFFE says the same in a longer chunk, which some tools write for plain PCM too.
        if ![1, 0xFFFE].contains(&at(0)) {
            return Err("only PCM WAV files are carried");
        }
        let wave = Wave {
            data,
            rate: u32::from_le_bytes([format[4], format[5], format[6], format[7]]),
            stereo: match at(2) {
                1 => false,
                2 => true,
                _ => return Err("only mono and stereo are carried"),
            },
            wide: match at(14) {
                8 => false,
                16 => true,
                _ => return Err("only 8 and 16-bit samples are carried"),
            },
        };
        if !(1_000..=96_000).contains(&wave.rate) {
            return Err("a sample rate from 1,000 to 96,000 is carried");
        }
        if wave.frames() == 0 {
            return Err("a WAV file without samples");
        }
        Ok(wave)
    }

    /// Samples a second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn stereo(&self) -> bool {
        self.stereo
    }

    /// The bytes of its samples.
    pub fn bytes(&self) -> usize {
        self.data.len()
    }

    fn frame_bytes(&self) -> usize {
        (1 + usize::from(self.stereo)) * (1 + usize::from(self.wide))
    }

    /// Its length in samples, a stereo pair counting as one.
    pub fn frames(&self) -> usize {
        self.data.len() / self.frame_bytes()
    }

    /// Left and right at sample `i`, the same twice for a mono sound; silence past the end.
    #[inline]
    pub fn at(&self, i: usize) -> [i16; 2] {
        let start = i * self.frame_bytes();
        match self.data.get(start..start + self.frame_bytes()) {
            Some(&[a]) => [byte(a); 2],
            Some(&[a, b]) if self.wide => [i16::from_le_bytes([a, b]); 2],
            Some(&[a, b]) => [byte(a), byte(b)],
            Some(&[a, b, c, d]) => [i16::from_le_bytes([a, b]), i16::from_le_bytes([c, d])],
            _ => [0; 2],
        }
    }
}

/// An 8-bit sample, whose silence is 128.
fn byte(sample: u8) -> i16 {
    (i16::from(sample) - 128) * 256
}
