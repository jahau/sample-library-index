//! Creates the synthetic demo library: `cargo run --example demo_library -- <new folder>`.
//! With a second folder, it also creates an index database there. `--without-hashes` leaves the
//! duplicate check out, and accepts a demo library that exists already.

use sample_index_core::db::{Index, Query};
use sample_index_core::duplicates::hash_candidates;
use sample_index_core::scan::index_root;
use sample_index_core::{Cancel, Error};
use sample_index_fixtures::{Sound, WavEncoding::*};
use std::fs;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let hash = !args.iter().any(|a| a.as_os_str() == "--without-hashes");
    args.retain(|a| a.as_os_str() != "--without-hashes");
    let folder = args.first().ok_or("Give the folder to create.")?;
    if folder.exists() && hash {
        return Err("The folder exists already. Give the name of a new one.".into());
    }
    if !folder.exists() {
        for (path, bytes) in files() {
            let path = folder.join(path);
            fs::create_dir_all(path.parent().ok_or("no parent folder")?)?;
            fs::write(path, bytes)?;
        }
        println!("Created {}", folder.display());
    }
    if let Some(data) = args.get(1) {
        fs::create_dir_all(data)?;
        seed(folder, &data.join("index.db"), hash)?;
        println!("Indexed it in {}", data.display());
    }
    Ok(())
}

fn files() -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut add = |path: &str, bytes: Vec<u8>| files.push((path.to_owned(), bytes));
    let kick = Sound::kick(44_100, 1).wav(Pcm24);
    add("Studio Samples/Drums/Kicks/Kick Deep 01.wav", kick.clone());
    add(
        "Studio Samples/Drums/Kicks/Kick Tight 02.wav",
        Sound::render(44_100, 1, 0.25, |t| {
            0.9 * (std::f32::consts::TAU * (62.0 * t + 6.0 * (1.0 - (-t * 40.0).exp()))).sin()
                * (-t * 16.0).exp()
        })
        .wav(Pcm24),
    );
    for (n, decay) in [(1, 18.0), (2, 26.0), (3, 34.0)] {
        add(
            &format!("Studio Samples/Drums/Snares/Snare Bright {n:02}.wav"),
            Sound::noise_hit(44_100, 2, 0.3, decay).wav(Pcm16),
        );
    }
    for (n, decay) in [(1, 60.0), (2, 90.0)] {
        add(
            &format!("Studio Samples/Drums/Hats/Hat Closed {n:02}.aiff"),
            Sound::noise_hit(48_000, 1, 0.12, decay).aiff(),
        );
    }
    add(
        "Studio Samples/Drums/Hats/Hat Open 01.aiff",
        Sound::noise_hit(48_000, 2, 0.8, 5.0).aiff(),
    );
    let pad = Sound::chord(48_000, 2, 6.0, &[220.0, 261.63, 329.63, 392.0]).flac();
    add("Studio Samples/Pads/Pad Am7 Soft.flac", pad.clone());
    add(
        "Studio Samples/Pads/Pad Fmaj7 Wide.flac",
        Sound::chord(48_000, 2, 6.0, &[174.61, 220.0, 261.63, 329.63]).flac(),
    );
    for (name, hz) in [("C2", 65.41), ("E2", 82.41), ("G2", 98.0)] {
        add(
            &format!("Studio Samples/Bass/Bass Sine {name}.wav"),
            Sound::sine(96_000, 1, 1.2, hz).wav(Float32),
        );
    }
    add(
        "Studio Samples/Unsorted/tone test 8-bit.wav",
        Sound::sine(22_050, 1, 1.0, 440.0).wav(Pcm8),
    );
    let mut cut = Sound::sine(44_100, 1, 0.4, 330.0).wav(Pcm16);
    cut.truncate(30);
    add("Studio Samples/Unsorted/interrupted copy.wav", cut);
    // The second folder repeats some files under other names.
    add("Old Laptop/BD_deep_final.wav", kick.clone());
    add("Old Laptop/projects/track 3/kick.wav", kick);
    add("Old Laptop/projects/track 3/pad bounce.flac", pad);
    add(
        "Old Laptop/projects/track 3/lead.wav",
        Sound::chord(44_100, 1, 2.0, &[440.0, 660.0]).wav(Pcm16),
    );
    files
}

fn seed(folder: &Path, database: &Path, hash: bool) -> Result<(), Error> {
    let mut index = Index::open(database)?;
    for name in ["Studio Samples", "Old Laptop"] {
        let id = index.add_root(&folder.join(name))?;
        index_root(&mut index, id, &Cancel::new(), |_| {})?;
    }
    if hash {
        hash_candidates(&mut index, &Cancel::new(), |_| {})?;
    }
    for (text, tags, favorite) in [
        ("Deep 01", &["kick", "low"][..], true),
        ("Tight", &["kick", "punchy"], false),
        ("Snare", &["snare", "bright"], false),
        ("Hat", &["hat"], false),
        ("Am7 Soft", &["pad", "minor", "slow"], true),
        ("Fmaj7", &["pad", "slow"], false),
        ("Bass Sine", &["bass", "low"], false),
    ] {
        let query = Query {
            text: text.into(),
            limit: 100,
            ..Query::default()
        };
        for sample in index.search(&query)?.samples {
            let tags: Vec<String> = tags.iter().map(|t| (*t).to_owned()).collect();
            index.set_tags(sample.id, &tags)?;
            index.set_favorite(sample.id, favorite)?;
        }
    }
    Ok(())
}
