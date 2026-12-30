//! Header parsing and preview decoding with synthetic and damaged files.

use sample_index_core::Cancel;
use sample_index_core::audio::{
    AudioError, AudioInfo, Format, PREVIEW_SECONDS, has_audio_extension, preview_reader,
    probe_reader,
};
use sample_index_fixtures::{Sound, WavEncoding, extended, riff};
use std::io::Cursor;

fn probe(bytes: &[u8]) -> Result<AudioInfo, AudioError> {
    probe_reader(&mut Cursor::new(bytes))
}

fn fmt(tag: u16, channels: u16, rate: u32, block: u16, bits: u16) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(tag.to_le_bytes());
    b.extend(channels.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * u32::from(block)).to_le_bytes());
    b.extend(block.to_le_bytes());
    b.extend(bits.to_le_bytes());
    b
}

#[test]
fn reads_every_supported_format() {
    let sound = Sound::sine(48_000, 2, 0.5, 440.0);
    let files = [
        (sound.wav(WavEncoding::Pcm8), Format::Wav, 8),
        (sound.wav(WavEncoding::Pcm16), Format::Wav, 16),
        (sound.wav(WavEncoding::Pcm24), Format::Wav, 24),
        (sound.wav(WavEncoding::Float32), Format::Wav, 32),
        (sound.aiff(), Format::Aiff, 16),
        (sound.flac(), Format::Flac, 16),
    ];
    for (bytes, format, bits) in files {
        let info = probe(&bytes).unwrap();
        assert_eq!(
            info,
            AudioInfo {
                format,
                sample_rate: 48_000,
                channels: 2,
                bits_per_sample: Some(bits),
                frames: Some(24_000),
            }
        );
        assert_eq!(info.duration_ms(), Some(500));
    }
}

#[test]
fn previews_of_every_format_have_the_same_sound() {
    let sound = Sound::sine(22_050, 2, 0.3, 330.0);
    let expected =
        preview_reader(Cursor::new(sound.wav(WavEncoding::Pcm16)), &Cancel::new()).unwrap();
    assert_eq!((expected.sample_rate, expected.channels), (22_050, 2));
    assert_eq!(expected.samples.len(), sound.samples.len());
    assert!(!expected.shortened);
    let others = [
        (sound.wav(WavEncoding::Pcm8), 400),
        (sound.wav(WavEncoding::Pcm24), 2),
        (sound.wav(WavEncoding::Float32), 1),
        (sound.aiff(), 0),
        (sound.flac(), 0),
    ];
    for (bytes, tolerance) in others {
        let got = preview_reader(Cursor::new(bytes), &Cancel::new()).unwrap();
        assert_eq!(got.samples.len(), expected.samples.len());
        for (a, b) in got.samples.iter().zip(&expected.samples) {
            assert!(
                (i32::from(*a) - i32::from(*b)).abs() <= tolerance,
                "{a} {b}"
            );
        }
    }
}

#[test]
fn a_long_file_gets_a_short_preview() {
    let sound = Sound::sine(8_000, 1, PREVIEW_SECONDS as f32 + 2.0, 200.0);
    for bytes in [sound.wav(WavEncoding::Pcm16), sound.flac()] {
        let got = preview_reader(Cursor::new(bytes), &Cancel::new()).unwrap();
        assert!(got.shortened);
        assert_eq!(got.samples.len(), 8_000 * PREVIEW_SECONDS as usize);
    }
}

#[test]
fn a_preview_can_be_cancelled_and_has_at_most_two_channels() {
    let sound = Sound::sine(44_100, 6, 0.1, 440.0);
    let got = preview_reader(Cursor::new(sound.wav(WavEncoding::Pcm16)), &Cancel::new()).unwrap();
    assert_eq!((got.channels, got.samples.len()), (2, 8_820));
    let cancel = Cancel::new();
    cancel.cancel();
    for bytes in [sound.wav(WavEncoding::Pcm16), sound.flac()] {
        assert!(matches!(
            preview_reader(Cursor::new(bytes), &cancel),
            Err(AudioError::Cancelled)
        ));
    }
}

#[test]
fn skips_other_chunks_and_padding() {
    let data = [0u8; 8];
    let file = riff(&[
        (b"LIST", b"odd length "),
        (b"fmt ", &fmt(1, 1, 44_100, 2, 16)),
        (b"smpl", &[7; 61]),
        (b"data", &data),
    ]);
    assert_eq!(probe(&file).unwrap().frames, Some(4));
}

#[test]
fn reads_extensible_and_rf64_files() {
    let mut long = fmt(0xfffe, 2, 96_000, 6, 24);
    long.extend(22u16.to_le_bytes());
    long.extend(24u16.to_le_bytes());
    long.extend(3u32.to_le_bytes());
    long.extend(1u16.to_le_bytes());
    long.extend([0; 14]);
    let info = probe(&riff(&[(b"fmt ", &long), (b"data", &[0; 60])])).unwrap();
    assert_eq!((info.bits_per_sample, info.frames), (Some(24), Some(10)));

    let mut ds64 = vec![0; 8];
    ds64.extend(40u64.to_le_bytes());
    ds64.extend([0; 12]);
    let mut file = riff(&[
        (b"ds64", &ds64),
        (b"fmt ", &fmt(1, 1, 48_000, 2, 16)),
        (b"data", &[0; 50]),
    ]);
    file[..4].copy_from_slice(b"RF64");
    let size_at = file.len() - 54;
    file[size_at..size_at + 4].copy_from_slice(&[0xff; 4]);
    assert_eq!(probe(&file).unwrap().frames, Some(20));
}

#[test]
fn lists_compressed_wav_but_does_not_play_it() {
    let file = riff(&[
        (b"fmt ", &fmt(85, 2, 44_100, 1, 0)),
        (b"fact", &44_100u32.to_le_bytes()),
        (b"data", &[1; 100]),
    ]);
    let info = probe(&file).unwrap();
    assert_eq!(
        (info.duration_ms(), info.bits_per_sample),
        (Some(1000), None)
    );
    let error = preview_reader(Cursor::new(&file), &Cancel::new()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Playback does not support this encoding (MP3)."
    );
    let no_length = riff(&[(b"fmt ", &fmt(85, 2, 44_100, 1, 0)), (b"data", &[1; 100])]);
    assert_eq!(probe(&no_length).unwrap().duration_ms(), None);
}

#[test]
fn reads_little_endian_aifc() {
    let sound = Sound::sine(32_000, 1, 0.05, 440.0);
    let plain = sound.aiff();
    let mut comm = Vec::new();
    comm.extend(1u16.to_be_bytes());
    comm.extend(1600u32.to_be_bytes());
    comm.extend(16u16.to_be_bytes());
    comm.extend(extended(32_000));
    comm.extend(b"sowt\0\0");
    let samples = &plain[plain.len() - 3200..];
    let mut body = b"AIFCCOMM".to_vec();
    body.extend((comm.len() as u32).to_be_bytes());
    body.extend(&comm);
    body.extend(b"SSND");
    body.extend(3208u32.to_be_bytes());
    body.extend([0; 8]);
    body.extend(samples.chunks(2).flat_map(|b| [b[1], b[0]]));
    let mut file = b"FORM".to_vec();
    file.extend((body.len() as u32).to_be_bytes());
    file.extend(body);
    let cancel = Cancel::new();
    assert_eq!(
        preview_reader(Cursor::new(file), &cancel).unwrap(),
        preview_reader(Cursor::new(plain), &cancel).unwrap()
    );
}

#[test]
fn reads_flac_after_an_id3_tag() {
    let mut file = b"ID3\x04\0\0\0\0\x01\x02".to_vec();
    file.extend([0; 130]);
    file.extend(Sound::sine(44_100, 1, 0.1, 440.0).flac());
    assert_eq!(probe(&file).unwrap().format, Format::Flac);
    assert_eq!(
        preview_reader(Cursor::new(file), &Cancel::new())
            .unwrap()
            .samples
            .len(),
        4_410
    );
}

#[test]
fn explains_what_is_wrong() {
    let cases: [(&[u8], &str); 7] = [
        (b"", "The file ends too early."),
        (b"RIFF", "The file ends too early."),
        (
            b"MThd\0\0\0\x06....",
            "The file is not WAV, AIFF or FLAC audio.",
        ),
        (
            b"RIFF\x04\0\0\0AVI ",
            "The file is not WAV, AIFF or FLAC audio.",
        ),
        (b"RIFF\x04\0\0\0WAVE", "The file is damaged: no sound data."),
        (
            b"FORM\0\0\0\x04AIFF",
            "The file is damaged: no sound description.",
        ),
        (b"fLaC\0\0\0\x22", "The file ends too early."),
    ];
    for (bytes, message) in cases {
        assert_eq!(probe(bytes).unwrap_err().to_string(), message);
    }
    for (channels, rate, block, bits) in [
        (0, 44_100, 2, 16),
        (1, 0, 2, 16),
        (2, 44_100, 3, 16),
        (1, 44_100, 2, 0),
    ] {
        let file = riff(&[
            (b"fmt ", &fmt(1, channels, rate, block, bits)),
            (b"data", &[0; 4]),
        ]);
        assert!(matches!(probe(&file), Err(AudioError::Malformed(_))));
    }
}

#[test]
fn huge_declared_sizes_do_not_reserve_memory() {
    let mut wav = Sound::sine(44_100, 1, 0.01, 440.0).wav(WavEncoding::Pcm16);
    wav[40..44].copy_from_slice(&0xffff_fff0u32.to_le_bytes());
    assert_eq!(probe(&wav).unwrap().frames, Some(441));
    let mut flac = Sound::sine(44_100, 1, 0.01, 440.0).flac();
    flac[21] |= 0x0f;
    flac[22..26].copy_from_slice(&[0xff; 4]); // almost 2^36 frames
    let got = preview_reader(Cursor::new(flac), &Cancel::new());
    assert!(got.map_or(true, |p| p.samples.len() <= 441));
}

#[test]
fn endless_chunk_lists_end() {
    let mut file = riff(&[]);
    for _ in 0..100_000 {
        file.extend(b"junk\0\0\0\0");
    }
    assert!(matches!(
        probe(&file),
        Err(AudioError::Malformed("no sound data"))
    ));
}

#[test]
fn chooses_files_by_extension() {
    for name in [
        "a.wav", "A.WAV", "b.flac", "c.aif", "d.AIFF", "e.aifc", "f.wave", "x.y.wav",
    ] {
        assert!(has_audio_extension(name), "{name}");
    }
    for name in ["a.mp3", "wav", ".wav", "._a.wav", "a.wav.asd", "a", ""] {
        assert!(!has_audio_extension(name), "{name}");
    }
}
