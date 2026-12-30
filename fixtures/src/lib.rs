//! Small synthetic audio files for tests and the demo.
//!
//! Every sound is calculated here, so the repository needs no recorded or third-party samples.

use std::f32::consts::TAU;

/// Interleaved samples between -1.0 and 1.0.
#[derive(Clone, Debug)]
pub struct Sound {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

/// How samples are stored in a WAV file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WavEncoding {
    Pcm8,
    Pcm16,
    Pcm24,
    Float32,
}

impl Sound {
    /// Renders `seconds` of the given function of time, the same in every channel.
    pub fn render(sample_rate: u32, channels: u16, seconds: f32, f: impl Fn(f32) -> f32) -> Self {
        let frames = (seconds * sample_rate as f32).round() as usize;
        let mut samples = Vec::with_capacity(frames * usize::from(channels));
        for n in 0..frames {
            let value = f(n as f32 / sample_rate as f32).clamp(-1.0, 1.0);
            samples.extend(std::iter::repeat_n(value, usize::from(channels)));
        }
        Self {
            sample_rate,
            channels,
            samples,
        }
    }

    pub fn sine(sample_rate: u32, channels: u16, seconds: f32, hz: f32) -> Self {
        Self::render(sample_rate, channels, seconds, |t| {
            0.8 * (TAU * hz * t).sin() * fade(t, seconds)
        })
    }

    /// A falling sine with a quick decay.
    pub fn kick(sample_rate: u32, channels: u16) -> Self {
        Self::render(sample_rate, channels, 0.45, |t| {
            let phase = 48.0 * t + 11.0 * (1.0 - (-t * 28.0).exp());
            0.95 * (TAU * phase).sin() * (-t * 9.0).exp()
        })
    }

    /// Decaying noise from a fixed sequence, so the result is always the same.
    pub fn noise_hit(sample_rate: u32, channels: u16, seconds: f32, decay: f32) -> Self {
        Self::render(sample_rate, channels, seconds, |t| {
            let mut x = (t * sample_rate as f32).round() as u32 ^ 0x9e37_79b9;
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x = x.wrapping_mul(0x2545_f491);
            (x as f32 / u32::MAX as f32 * 2.0 - 1.0) * 0.6 * (-t * decay).exp()
        })
    }

    /// A few sine waves together.
    pub fn chord(sample_rate: u32, channels: u16, seconds: f32, notes: &[f32]) -> Self {
        Self::render(sample_rate, channels, seconds, |t| {
            let sum: f32 = notes.iter().map(|hz| (TAU * hz * t).sin()).sum();
            0.8 * sum / notes.len() as f32 * fade(t, seconds)
        })
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels)
    }

    fn i16s(&self) -> impl Iterator<Item = i16> {
        self.samples.iter().map(|s| (s * 32767.0).round() as i16)
    }

    pub fn wav(&self, encoding: WavEncoding) -> Vec<u8> {
        let (tag, bits) = match encoding {
            WavEncoding::Pcm8 => (1u16, 8u16),
            WavEncoding::Pcm16 => (1, 16),
            WavEncoding::Pcm24 => (1, 24),
            WavEncoding::Float32 => (3, 32),
        };
        let mut data = Vec::new();
        for &s in &self.samples {
            match encoding {
                WavEncoding::Pcm8 => data.push((s * 127.0 + 128.0).round() as u8),
                WavEncoding::Pcm16 => {
                    data.extend(((s * 32767.0).round() as i16).to_le_bytes());
                }
                WavEncoding::Pcm24 => {
                    data.extend(&((s * 8_388_607.0).round() as i32).to_le_bytes()[..3]);
                }
                WavEncoding::Float32 => data.extend(s.to_le_bytes()),
            }
        }
        let block = self.channels * bits / 8;
        let mut fmt = Vec::new();
        fmt.extend(tag.to_le_bytes());
        fmt.extend(self.channels.to_le_bytes());
        fmt.extend(self.sample_rate.to_le_bytes());
        fmt.extend((self.sample_rate * u32::from(block)).to_le_bytes());
        fmt.extend(block.to_le_bytes());
        fmt.extend(bits.to_le_bytes());
        riff(&[(b"fmt ", &fmt), (b"data", &data)])
    }

    /// 16-bit big-endian AIFF.
    pub fn aiff(&self) -> Vec<u8> {
        let mut comm = Vec::new();
        comm.extend(self.channels.to_be_bytes());
        comm.extend((self.frames() as u32).to_be_bytes());
        comm.extend(16u16.to_be_bytes());
        comm.extend(extended(self.sample_rate));
        let mut ssnd = vec![0u8; 8];
        ssnd.extend(self.i16s().flat_map(i16::to_be_bytes));
        let mut body = b"AIFF".to_vec();
        for (id, data) in [(b"COMM", &comm), (b"SSND", &ssnd)] {
            body.extend(id);
            body.extend((data.len() as u32).to_be_bytes());
            body.extend(data);
            if data.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut out = b"FORM".to_vec();
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(body);
        out
    }

    /// 16-bit FLAC with uncompressed ("verbatim") subframes, which every decoder accepts.
    pub fn flac(&self) -> Vec<u8> {
        const BLOCK: usize = 4096;
        assert!((1..=8).contains(&self.channels));
        let channels = usize::from(self.channels);
        let mut out = b"fLaC".to_vec();
        out.extend([0x80, 0, 0, 34]);
        out.extend((BLOCK as u16).to_be_bytes());
        out.extend((BLOCK as u16).to_be_bytes());
        out.extend([0; 6]); // frame sizes unknown
        let packed = (u64::from(self.sample_rate) << 44)
            | (u64::from(self.channels - 1) << 41)
            | (15 << 36)
            | self.frames() as u64;
        out.extend(packed.to_be_bytes());
        out.extend([0; 16]); // no MD5
        let samples: Vec<i16> = self.i16s().collect();
        for (number, block) in samples.chunks(BLOCK * channels).enumerate() {
            let frames = block.len() / channels;
            let mut frame = vec![0xff, 0xf8, 0x70, ((self.channels as u8 - 1) << 4) | 0x08];
            frame.extend(utf8_number(number as u32));
            frame.extend((frames as u16 - 1).to_be_bytes());
            frame.push(crc8(&frame));
            for channel in 0..channels {
                frame.push(0x02);
                for n in 0..frames {
                    frame.extend(block[n * channels + channel].to_be_bytes());
                }
            }
            let crc = crc16(&frame);
            frame.extend(crc.to_be_bytes());
            out.extend(frame);
        }
        out
    }
}

/// A RIFF/WAVE file with the given chunks.
pub fn riff(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut body = b"WAVE".to_vec();
    for (id, data) in chunks {
        body.extend(*id);
        body.extend((data.len() as u32).to_le_bytes());
        body.extend(*data);
        if data.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut out = b"RIFF".to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

/// The sample rate as an 80-bit float, the way AIFF stores it.
pub fn extended(rate: u32) -> [u8; 10] {
    assert!(rate > 0);
    let shift = rate.leading_zeros();
    let mut out = [0; 10];
    out[..2].copy_from_slice(&(16383 + 31 - shift as u16).to_be_bytes());
    out[2..6].copy_from_slice(&(rate << shift).to_be_bytes());
    out
}

fn fade(t: f32, seconds: f32) -> f32 {
    (t / 0.01).min((seconds - t) / 0.05).clamp(0.0, 1.0)
}

fn utf8_number(n: u32) -> Vec<u8> {
    let c = char::from_u32(n).expect("demo sounds are short");
    c.encode_utf8(&mut [0; 4]).as_bytes().to_vec()
}

fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0, |crc, byte| {
        (0..8).fold(crc ^ byte, |c, _| {
            if c & 0x80 != 0 {
                (c << 1) ^ 0x07
            } else {
                c << 1
            }
        })
    })
}

fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0, |crc, byte| {
        (0..8).fold(crc ^ (u16::from(*byte) << 8), |c, _| {
            if c & 0x8000 != 0 {
                (c << 1) ^ 0x8005
            } else {
                c << 1
            }
        })
    })
}
