//! In a file of its own, because it silences panic messages for the whole process.

use sample_index_core::Cancel;
use sample_index_core::audio::{preview_reader, probe_reader};
use sample_index_fixtures::{Sound, WavEncoding};
use std::io::Cursor;

/// Cuts files short at every byte and flips bytes in a fixed pseudo-random pattern. Any result is
/// fine except a panic, an endless loop or more samples than the limit.
#[test]
fn damaged_files_never_panic() {
    let sound = Sound::sine(8_000, 2, 0.05, 440.0);
    let mut state = 0x1234_5678u32;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as usize
    };
    // The preview turns a panic of the decoder into an error. Do not print those here.
    std::panic::set_hook(Box::new(|_| {}));
    for file in [
        sound.wav(WavEncoding::Pcm16),
        sound.wav(WavEncoding::Float32),
        sound.aiff(),
        sound.flac(),
    ] {
        for len in 0..file.len().min(400) {
            let _ = probe_reader(&mut Cursor::new(&file[..len]));
            let _ = preview_reader(Cursor::new(&file[..len]), &Cancel::new());
        }
        for _ in 0..4_000 {
            let mut bad = file.clone();
            for _ in 0..1 + random() % 4 {
                let at = random() % if random() % 2 == 0 { 64 } else { bad.len() };
                bad[at] = random() as u8;
            }
            let _ = probe_reader(&mut Cursor::new(&bad));
            if let Ok(p) = preview_reader(Cursor::new(&bad), &Cancel::new()) {
                assert!(p.samples.len() <= 2 * bad.len().max(70_000 * 8));
            }
        }
    }
    let _ = std::panic::take_hook();
}
