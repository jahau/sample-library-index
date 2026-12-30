//! Reads WAV, AIFF and FLAC headers, and decodes short previews.
//!
//! Files are untrusted. Sizes in a header are never used to reserve memory, the number of header
//! chunks is limited, and every calculation that uses a value from the file is checked.

use crate::Cancel;
use serde::Serialize;
use std::fs::File;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// More header chunks than this mean a damaged or hostile file.
const MAX_CHUNKS: usize = 4096;
const MAX_CHANNELS: u16 = 256;
const MAX_SAMPLE_RATE: u32 = 6_144_000;
/// The largest block a FLAC file may use, from the format's 16-bit field.
const MAX_FLAC_BLOCK: u32 = 65_535;

pub const PREVIEW_SECONDS: u32 = 30;
/// Limits a preview to 16 MB of 16-bit samples, whatever the sample rate.
pub const PREVIEW_MAX_SAMPLES: usize = 8_000_000;

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("The file could not be read: {0}")]
    Io(std::io::Error),
    #[error("The file ends too early.")]
    Truncated,
    #[error("The file is not WAV, AIFF or FLAC audio.")]
    UnknownFormat,
    #[error("The file is damaged: {0}.")]
    Malformed(&'static str),
    #[error("Playback does not support this encoding ({0}).")]
    Unsupported(String),
    #[error("Cancelled")]
    Cancelled,
}

impl From<std::io::Error> for AudioError {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == ErrorKind::UnexpectedEof {
            Self::Truncated
        } else {
            Self::Io(e)
        }
    }
}

type Result<T> = std::result::Result<T, AudioError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Wav,
    Aiff,
    Flac,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Aiff => "aiff",
            Self::Flac => "flac",
        }
    }
}

/// What the file header says.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioInfo {
    pub format: Format,
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: Option<u16>,
    /// Unknown for compressed WAV or AIFF data without a length, and for some streamed FLAC files.
    pub frames: Option<u64>,
}

impl AudioInfo {
    pub fn duration_ms(&self) -> Option<i64> {
        let ms = u128::from(self.frames?) * 1000 / u128::from(self.sample_rate);
        i64::try_from(ms).ok()
    }
}

/// How sample data is stored in a WAV or AIFF file.
#[derive(Clone, Debug, PartialEq)]
enum Coding {
    /// Integer PCM, stored in this many bytes.
    Int {
        bytes: u16,
        big_endian: bool,
        unsigned: bool,
    },
    Float {
        bytes: u16,
        big_endian: bool,
    },
    Other(String),
}

struct Parsed {
    info: AudioInfo,
    coding: Coding,
    data_start: u64,
    data_len: u64,
}

/// File name extensions that are indexed.
pub fn has_audio_extension(name: &str) -> bool {
    // macOS stores extra file information in "._name.wav" files. They are not audio.
    if name.starts_with("._") {
        return false;
    }
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty()
            && ["wav", "wave", "aif", "aiff", "aifc", "flac"]
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

/// Reads the header. The format is decided from the content, not from the file name.
pub fn probe(path: &Path) -> Result<AudioInfo> {
    let mut reader = BufReader::new(File::open(path)?);
    probe_reader(&mut reader)
}

pub fn probe_reader<R: Read + Seek>(r: &mut R) -> Result<AudioInfo> {
    Ok(parse(r)?.info)
}

fn parse<R: Read + Seek>(r: &mut R) -> Result<Parsed> {
    let len = r.seek(SeekFrom::End(0))?;
    r.seek(SeekFrom::Start(0))?;
    let mut magic = [0; 4];
    r.read_exact(&mut magic)?;
    match &magic {
        b"RIFF" | b"RF64" | b"BW64" => parse_wav(r, len),
        b"FORM" => parse_aiff(r, len),
        b"fLaC" => parse_flac(r, 4),
        [b'I', b'D', b'3', _] => {
            // Some programs put an ID3v2 tag before the FLAC data.
            let mut rest = [0; 6];
            r.read_exact(&mut rest)?;
            let size = rest[2..]
                .iter()
                .fold(0u64, |n, b| (n << 7) | u64::from(b & 0x7f));
            r.seek(SeekFrom::Start(10 + size))?;
            r.read_exact(&mut magic)
                .map_err(|_| AudioError::UnknownFormat)?;
            if &magic == b"fLaC" {
                parse_flac(r, 14 + size)
            } else {
                Err(AudioError::UnknownFormat)
            }
        }
        _ => Err(AudioError::UnknownFormat),
    }
}

fn check_basics(sample_rate: u32, channels: u16) -> Result<()> {
    if !(1..=MAX_SAMPLE_RATE).contains(&sample_rate) {
        return Err(AudioError::Malformed("impossible sample rate"));
    }
    if !(1..=MAX_CHANNELS).contains(&channels) {
        return Err(AudioError::Malformed("impossible number of channels"));
    }
    Ok(())
}

/// Reads up to `N` bytes of a chunk. Missing bytes stay zero; `min` bytes must exist.
fn chunk_head<const N: usize>(r: &mut impl Read, size: u64, min: u64) -> Result<[u8; N]> {
    if size < min {
        return Err(AudioError::Malformed("a header chunk is too short"));
    }
    let mut buffer = [0; N];
    let wanted = usize::try_from(size).unwrap_or(N).min(N);
    r.read_exact(&mut buffer[..wanted])?;
    Ok(buffer)
}

fn u16le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn u32le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn u16be(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}
fn u32be(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn parse_wav<R: Read + Seek>(r: &mut R, file_len: u64) -> Result<Parsed> {
    let mut head = [0; 8];
    r.read_exact(&mut head)?;
    if &head[4..] != b"WAVE" {
        return Err(AudioError::UnknownFormat);
    }
    let mut at = 12u64;
    let mut long_data = None; // RF64 keeps the real data size in a ds64 chunk
    let mut fact = None;
    let mut fmt: Option<[u8; 26]> = None;
    for _ in 0..MAX_CHUNKS {
        r.seek(SeekFrom::Start(at))?;
        let mut chunk = [0; 8];
        if r.read_exact(&mut chunk).is_err() {
            break;
        }
        let size = u64::from(u32le(&chunk, 4));
        let start = at + 8;
        match &chunk[..4] {
            b"ds64" => {
                let b: [u8; 16] = chunk_head(r, size, 16)?;
                long_data = Some(u64::from(u32le(&b, 8)) | (u64::from(u32le(&b, 12)) << 32));
            }
            b"fmt " => fmt = Some(chunk_head(r, size, 16)?),
            b"fact" if size >= 4 => {
                let b: [u8; 4] = chunk_head(r, size, 4)?;
                fact = Some(u64::from(u32le(&b, 0)));
            }
            b"data" => {
                let Some(fmt) = fmt else {
                    return Err(AudioError::Malformed(
                        "sound data comes before its description",
                    ));
                };
                let declared = match (size, long_data) {
                    (0xffff_ffff, Some(long)) => long,
                    _ => size,
                };
                return finish_wav(&fmt, fact, start, declared.min(file_len - start));
            }
            _ => {}
        }
        // Chunks are padded to an even length.
        at = start + size + (size & 1);
    }
    Err(AudioError::Malformed("no sound data"))
}

fn finish_wav(fmt: &[u8; 26], fact: Option<u64>, data_start: u64, data_len: u64) -> Result<Parsed> {
    let mut tag = u16le(fmt, 0);
    let channels = u16le(fmt, 2);
    let sample_rate = u32le(fmt, 4);
    let block = u16le(fmt, 12);
    let bits = u16le(fmt, 14);
    if tag == 0xfffe {
        tag = u16le(fmt, 24); // the start of the sub-format GUID
    }
    check_basics(sample_rate, channels)?;
    let bytes = block / channels;
    let whole = block > 0 && block.is_multiple_of(channels);
    let coding = match tag {
        1 if whole && (1..=4).contains(&bytes) && (1..=bytes * 8).contains(&bits) => Coding::Int {
            bytes,
            big_endian: false,
            unsigned: bytes == 1,
        },
        3 if whole && (bytes == 4 || bytes == 8) => Coding::Float {
            bytes,
            big_endian: false,
        },
        1 | 3 => return Err(AudioError::Malformed("impossible sample size")),
        2 | 17 => Coding::Other("ADPCM".into()),
        6 => Coding::Other("A-law".into()),
        7 => Coding::Other("µ-law".into()),
        85 => Coding::Other("MP3".into()),
        other => Coding::Other(format!("WAV type {other}")),
    };
    let frames = match coding {
        Coding::Other(_) => fact.filter(|&f| f > 0),
        _ => Some(data_len / u64::from(block)),
    };
    Ok(Parsed {
        info: AudioInfo {
            format: Format::Wav,
            sample_rate,
            channels,
            bits_per_sample: (bits > 0).then_some(bits),
            frames,
        },
        coding,
        data_start,
        data_len,
    })
}

/// AIFF stores the sample rate as an 80-bit float.
fn extended_to_rate(b: &[u8]) -> Option<u32> {
    let exponent = i32::from(u16be(b, 0)) - 16383; // a negative number gets a huge exponent
    let mantissa = (u64::from(u32be(b, 2)) << 32) | u64::from(u32be(b, 6));
    if !(0..32).contains(&exponent) {
        return None;
    }
    u32::try_from(mantissa >> (63 - exponent)).ok()
}

fn parse_aiff<R: Read + Seek>(r: &mut R, file_len: u64) -> Result<Parsed> {
    let mut head = [0; 8];
    r.read_exact(&mut head)?;
    let compressed = match &head[4..] {
        b"AIFF" => false,
        b"AIFC" => true,
        _ => return Err(AudioError::UnknownFormat),
    };
    let mut at = 12u64;
    let mut comm: Option<[u8; 22]> = None;
    let mut data = None;
    for _ in 0..MAX_CHUNKS {
        r.seek(SeekFrom::Start(at))?;
        let mut chunk = [0; 8];
        if r.read_exact(&mut chunk).is_err() {
            break;
        }
        let size = u64::from(u32be(&chunk, 4));
        let start = at + 8;
        match &chunk[..4] {
            b"COMM" => comm = Some(chunk_head(r, size, if compressed { 22 } else { 18 })?),
            b"SSND" => {
                let b: [u8; 8] = chunk_head(r, size, 8)?;
                let data_start = start + 8 + u64::from(u32be(&b, 0));
                let end = (start + size).min(file_len);
                data = Some((data_start, end.saturating_sub(data_start)));
            }
            _ => {}
        }
        if comm.is_some() && data.is_some() {
            break;
        }
        at = start + size + (size & 1);
    }
    let comm = comm.ok_or(AudioError::Malformed("no sound description"))?;
    let channels = u16be(&comm, 0);
    let declared = u64::from(u32be(&comm, 2));
    let bits = u16be(&comm, 6);
    let sample_rate =
        extended_to_rate(&comm[8..18]).ok_or(AudioError::Malformed("impossible sample rate"))?;
    check_basics(sample_rate, channels)?;
    let int = |big_endian| {
        let bytes = bits.div_ceil(8);
        if (1..=4).contains(&bytes) {
            Ok(Coding::Int {
                bytes,
                big_endian,
                unsigned: false,
            })
        } else {
            Err(AudioError::Malformed("impossible sample size"))
        }
    };
    let coding = if compressed {
        match &comm[18..22] {
            b"NONE" | b"twos" | b"in24" | b"in32" => int(true)?,
            b"sowt" => int(false)?,
            b"fl32" | b"FL32" => Coding::Float {
                bytes: 4,
                big_endian: true,
            },
            b"fl64" | b"FL64" => Coding::Float {
                bytes: 8,
                big_endian: true,
            },
            other => Coding::Other(other.escape_ascii().to_string()),
        }
    } else {
        int(true)?
    };
    let (data_start, data_len) = match data {
        Some(found) => found,
        None if declared == 0 => (file_len, 0),
        None => return Err(AudioError::Malformed("no sound data")),
    };
    let frames = match &coding {
        Coding::Int { bytes, .. } | Coding::Float { bytes, .. } => {
            Some(declared.min(data_len / (u64::from(*bytes) * u64::from(channels))))
        }
        Coding::Other(_) => (declared > 0).then_some(declared),
    };
    Ok(Parsed {
        info: AudioInfo {
            format: Format::Aiff,
            sample_rate,
            channels,
            bits_per_sample: (bits > 0).then_some(bits),
            frames,
        },
        coding,
        data_start,
        data_len,
    })
}

/// `at` is the position after the "fLaC" marker.
fn parse_flac<R: Read + Seek>(r: &mut R, at: u64) -> Result<Parsed> {
    r.seek(SeekFrom::Start(at))?;
    let mut b = [0; 4 + 34];
    r.read_exact(&mut b)?;
    if b[0] & 0x7f != 0 || u32be(&b, 0) & 0xff_ffff != 34 {
        return Err(AudioError::Malformed("no FLAC stream description"));
    }
    let max_block = u32::from(u16be(&b, 6));
    let packed = (u64::from(u32be(&b, 14)) << 32) | u64::from(u32be(&b, 18));
    let sample_rate = (packed >> 44) as u32;
    let channels = ((packed >> 41) & 7) as u16 + 1;
    let bits = ((packed >> 36) & 31) as u16 + 1;
    let frames = packed & 0xf_ffff_ffff;
    check_basics(sample_rate, channels)?;
    if !(16..=MAX_FLAC_BLOCK).contains(&max_block) || bits < 4 {
        return Err(AudioError::Malformed("impossible FLAC stream description"));
    }
    Ok(Parsed {
        info: AudioInfo {
            format: Format::Flac,
            sample_rate,
            channels,
            bits_per_sample: Some(bits),
            frames: (frames > 0).then_some(frames),
        },
        coding: Coding::Other("FLAC".into()),
        data_start: at - 4,
        data_len: 0,
    })
}

/// Decoded audio for playback: at most two channels of 16-bit samples.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<i16>,
    /// The file is longer than the preview.
    pub shortened: bool,
}

/// Decodes the start of a file. Channels after the second are left out.
pub fn preview(path: &Path, cancel: &Cancel) -> Result<Preview> {
    preview_reader(BufReader::new(File::open(path)?), cancel)
}

pub fn preview_reader<R: Read + Seek>(mut r: R, cancel: &Cancel) -> Result<Preview> {
    let parsed = parse(&mut r)?;
    let info = &parsed.info;
    let out_channels = info.channels.min(2);
    let max_frames = (u64::from(info.sample_rate) * u64::from(PREVIEW_SECONDS))
        .min((PREVIEW_MAX_SAMPLES / usize::from(out_channels)) as u64);
    r.seek(SeekFrom::Start(parsed.data_start))?;
    let (samples, shortened) = if info.format == Format::Flac {
        // The decoder is old and may stop with a panic on hostile data. That must only fail this file.
        catch_unwind(AssertUnwindSafe(|| {
            flac_samples(r, out_channels, max_frames, cancel)
        }))
        .unwrap_or(Err(AudioError::Malformed(
            "the FLAC data cannot be decoded",
        )))?
    } else {
        pcm_samples(
            r.take(parsed.data_len),
            &parsed,
            out_channels,
            max_frames,
            cancel,
        )?
    };
    Ok(Preview {
        sample_rate: info.sample_rate,
        channels: out_channels,
        samples,
        shortened,
    })
}

fn pcm_samples(
    mut r: impl Read,
    parsed: &Parsed,
    out_channels: u16,
    max_frames: u64,
    cancel: &Cancel,
) -> Result<(Vec<i16>, bool)> {
    let bytes = match &parsed.coding {
        Coding::Int { bytes, .. } | Coding::Float { bytes, .. } => usize::from(*bytes),
        Coding::Other(name) => return Err(AudioError::Unsupported(name.clone())),
    };
    let frames = parsed.info.frames.unwrap_or(0);
    let mut frame = vec![0u8; bytes * usize::from(parsed.info.channels)];
    let mut out = Vec::new();
    for n in 0..frames.min(max_frames) {
        if n % 65_536 == 0 && cancel.is_cancelled() {
            return Err(AudioError::Cancelled);
        }
        r.read_exact(&mut frame)?;
        for sample in frame.chunks_exact(bytes).take(usize::from(out_channels)) {
            out.push(to_i16(sample, &parsed.coding));
        }
    }
    Ok((out, frames > max_frames))
}

fn to_i16(sample: &[u8], coding: &Coding) -> i16 {
    // The sample with its most significant byte first, at the top of the array.
    let mut b = [0u8; 8];
    let (big_endian, float) = match coding {
        Coding::Int { big_endian, .. } => (*big_endian, false),
        Coding::Float { big_endian, .. } => (*big_endian, true),
        Coding::Other(_) => return 0,
    };
    for (n, slot) in b.iter_mut().take(sample.len()).enumerate() {
        *slot = sample[if big_endian { n } else { sample.len() - 1 - n }];
    }
    if float {
        let value = if sample.len() == 4 {
            f64::from(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        } else {
            f64::from_be_bytes(b)
        };
        return (value.clamp(-1.0, 1.0) * 32767.0) as i16; // NaN becomes 0
    }
    if matches!(coding, Coding::Int { unsigned: true, .. }) {
        b[0] ^= 0x80;
    }
    i16::from_be_bytes([b[0], b[1]])
}

fn flac_samples(
    r: impl Read,
    out_channels: u16,
    max_frames: u64,
    cancel: &Cancel,
) -> Result<(Vec<i16>, bool)> {
    let options = claxon::FlacReaderOptions {
        metadata_only: false,
        read_vorbis_comment: false, // tags are not needed, and may be huge
    };
    let mut reader = claxon::FlacReader::new_ext(r, options).map_err(flac_error)?;
    let bits = reader.streaminfo().bits_per_sample;
    let to_i16 = |s: i32| -> i16 {
        let s = if bits > 16 {
            s >> (bits - 16)
        } else {
            s << (16 - bits)
        };
        s.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
    };
    let mut blocks = reader.blocks();
    let mut buffer = Vec::new();
    let mut out = Vec::new();
    let mut done = 0u64;
    loop {
        if cancel.is_cancelled() {
            return Err(AudioError::Cancelled);
        }
        let Some(block) = blocks.read_next_or_eof(buffer).map_err(flac_error)? else {
            return Ok((out, false));
        };
        if block.channels() < u32::from(out_channels) {
            return Err(AudioError::Malformed("the number of channels changes"));
        }
        for n in 0..block.duration() {
            if done == max_frames {
                return Ok((out, true));
            }
            for channel in 0..u32::from(out_channels) {
                out.push(to_i16(block.sample(channel, n)));
            }
            done += 1;
        }
        buffer = block.into_buffer();
    }
}

fn flac_error(e: claxon::Error) -> AudioError {
    match e {
        claxon::Error::IoError(e) => e.into(),
        claxon::Error::FormatError(why) => AudioError::Malformed(why),
        claxon::Error::Unsupported(what) => AudioError::Unsupported(what.into()),
    }
}
