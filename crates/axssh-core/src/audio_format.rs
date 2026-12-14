use anyhow::{Result, ensure};

pub const SAMPLE_RATE: u32 = 16_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
}
impl AudioFormat {
    pub const SPEECH: Self = Self {
        sample_rate: SAMPLE_RATE,
        channels: 1,
    };
    pub fn validate(self) -> Result<()> {
        ensure!(
            [
                8000, 16000, 22050, 24000, 32000, 44100, 48000, 96000, 192000
            ]
            .contains(&self.sample_rate),
            "unsupported audio sample rate"
        );
        ensure!(
            [1, 2, 4, 6, 8].contains(&self.channels),
            "unsupported audio channel count"
        );
        Ok(())
    }
    pub fn packet_bytes(self) -> usize {
        self.sample_rate as usize / 50 * self.channels as usize * 2
    }
}
