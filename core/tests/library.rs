//! Indexing, search, duplicates, exports and migrations with real files and databases.

use sample_index_core::db::{
    Index, Problem, Query, RootState, SCHEMA_VERSION, Sort, create_old_database,
};
use sample_index_core::duplicates::{groups, hash_candidates, hash_stream};
use sample_index_core::export::{ExportFormat, export};
use sample_index_core::scan::{ScanReport, index_root};
use sample_index_core::{Cancel, Error};
use sample_index_fixtures::{Sound, WavEncoding};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tempfile::TempDir;

struct Library {
    _dir: TempDir,
    base: PathBuf,
    root: PathBuf,
    index: Index,
    id: i64,
}

fn library() -> Library {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("Samples");
    fs::create_dir_all(root.join("Drums/Kicks")).unwrap();
    fs::create_dir_all(root.join("Pads")).unwrap();
    let kick = Sound::kick(44_100, 1).wav(WavEncoding::Pcm24);
    fs::write(root.join("Drums/Kicks/Deep Kick.wav"), &kick).unwrap();
    fs::write(root.join("Drums/kick copy.wav"), &kick).unwrap();
    fs::write(
        root.join("Drums/snare_01.aiff"),
        Sound::noise_hit(48_000, 2, 0.2, 20.0).aiff(),
    )
    .unwrap();
    fs::write(
        root.join("Pads/Äänimatto 100%.flac"),
        Sound::chord(44_100, 2, 1.5, &[220.0, 277.2]).flac(),
    )
    .unwrap();
    fs::write(root.join("Pads/broken.wav"), b"RIFF\0\0\0\0WAVEfmt ").unwrap();
    fs::write(root.join("Pads/notes.txt"), "not audio").unwrap();
    let index = Index::open(&base.join("index.db")).unwrap();
    let id = index.add_root(&root).unwrap();
    Library {
        _dir: dir,
        base,
        root,
        index,
        id,
    }
}

impl Library {
    fn scan(&mut self) -> ScanReport {
        index_root(&mut self.index, self.id, &Cancel::new(), |_| {}).unwrap()
    }
    fn names(&self, query: Query) -> Vec<String> {
        let page = self
            .index
            .search(&Query {
                limit: 100,
                ..query
            })
            .unwrap();
        assert_eq!(page.total as usize, page.samples.len());
        page.samples.into_iter().map(|s| s.name).collect()
    }
    fn id_of(&self, text: &str) -> i64 {
        let query = Query {
            text: text.into(),
            limit: 1,
            ..Query::default()
        };
        self.index.search(&query).unwrap().samples[0].id
    }
}

/// Content, times and permissions of everything below a folder.
fn snapshot(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime, bool)> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        let meta = folder.metadata().unwrap();
        found.insert(
            folder.clone(),
            (
                vec![],
                meta.modified().unwrap(),
                meta.permissions().readonly(),
            ),
        );
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let meta = path.metadata().unwrap();
                let value = (
                    fs::read(&path).unwrap(),
                    meta.modified().unwrap(),
                    meta.permissions().readonly(),
                );
                found.insert(path, value);
            }
        }
    }
    found
}

#[test]
fn indexes_metadata_and_reports_unreadable_files() {
    let mut l = library();
    let report = l.scan();
    assert_eq!((report.found, report.added, report.unreadable), (5, 5, 1));
    let page = l
        .index
        .search(&Query {
            text: "matto".into(),
            limit: 10,
            ..Query::default()
        })
        .unwrap();
    let s = &page.samples[0];
    assert_eq!(s.rel_path, "Pads/Äänimatto 100%.flac");
    assert_eq!(
        (
            s.format.as_deref(),
            s.duration_ms,
            s.sample_rate,
            s.channels,
            s.bits
        ),
        (Some("flac"), Some(1500), Some(44_100), Some(2), Some(16))
    );
    let broken = Query {
        problem: Some(Problem::Unreadable),
        limit: 10,
        ..Query::default()
    };
    let broken = l.index.search(&broken).unwrap().samples;
    assert_eq!(broken[0].name, "broken.wav");
    assert_eq!(
        broken[0].error.as_deref(),
        Some("The file is damaged: no sound data.")
    );
}

#[test]
fn source_files_stay_exactly_the_same() {
    let mut l = library();
    let before = snapshot(&l.root);
    l.scan();
    hash_candidates(&mut l.index, &Cancel::new(), |_| {}).unwrap();
    let id = l.id_of("snare");
    l.index.set_favorite(id, true).unwrap();
    l.index.set_tags(id, &["short".into()]).unwrap();
    sample_index_core::audio::preview(&l.index.sample_file(id).unwrap(), &Cancel::new()).unwrap();
    export(&l.index, &l.base.join("list.csv"), ExportFormat::Csv, true).unwrap();
    l.scan();
    l.index.remove_root(l.id).unwrap();
    assert_eq!(snapshot(&l.root), before);
}

#[test]
fn a_second_run_reads_only_changed_files_and_keeps_tags() {
    let mut l = library();
    l.scan();
    let id = l.id_of("snare");
    l.index
        .set_tags(
            id,
            &["Snare".into(), " bright ".into(), "snare".into(), "".into()],
        )
        .unwrap();
    l.index.set_favorite(id, true).unwrap();
    fs::write(
        l.root.join("Drums/snare_01.aiff"),
        Sound::noise_hit(48_000, 1, 0.7, 9.0).aiff(),
    )
    .unwrap();
    let report = l.scan();
    assert_eq!((report.added, report.updated, report.unchanged), (0, 1, 4));
    let s = l.index.sample(id).unwrap();
    assert_eq!(
        (s.duration_ms, s.channels, s.favorite),
        (Some(700), Some(1), true)
    );
    assert_eq!(s.tags, ["bright", "Snare"]);
}

#[test]
fn searches_filters_and_sorts() {
    let mut l = library();
    l.scan();
    let q = Query::default;
    assert_eq!(
        l.names(Query {
            text: "KICK drums".into(),
            ..q()
        }),
        ["Deep Kick.wav", "kick copy.wav"]
    );
    // Wildcards of SQL are ordinary characters here.
    assert_eq!(
        l.names(Query {
            text: "100%".into(),
            ..q()
        }),
        ["Äänimatto 100%.flac"]
    );
    assert_eq!(
        l.names(Query {
            text: "e_0".into(),
            ..q()
        }),
        ["snare_01.aiff"]
    );
    assert!(
        l.names(Query {
            text: "' OR 1=1 --".into(),
            ..q()
        })
        .is_empty()
    );
    assert_eq!(
        l.names(Query {
            format: Some("aiff".into()),
            ..q()
        }),
        ["snare_01.aiff"]
    );
    assert_eq!(
        l.names(Query {
            min_ms: Some(1000),
            ..q()
        }),
        ["Äänimatto 100%.flac"]
    );
    assert_eq!(
        l.names(Query {
            max_ms: Some(300),
            ..q()
        }),
        ["snare_01.aiff"]
    );
    assert_eq!(
        l.names(Query {
            sample_rate: Some(48_000),
            channels: Some(2),
            ..q()
        }),
        ["snare_01.aiff"]
    );
    let longest = l.names(Query {
        sort: Sort::Duration,
        descending: true,
        ..q()
    });
    assert_eq!(longest.first().unwrap(), "Äänimatto 100%.flac");
    assert_eq!(longest.last().unwrap(), "broken.wav");

    let (kick, pad) = (l.id_of("Deep"), l.id_of("matto"));
    l.index
        .set_tags(kick, &["low".into(), "drum".into()])
        .unwrap();
    l.index.set_tags(pad, &["low".into()]).unwrap();
    l.index.set_favorite(pad, true).unwrap();
    assert_eq!(
        l.names(Query {
            tags: vec!["LOW".into()],
            ..q()
        })
        .len(),
        2
    );
    assert_eq!(
        l.names(Query {
            tags: vec!["low".into(), "drum".into()],
            ..q()
        }),
        ["Deep Kick.wav"]
    );
    assert_eq!(
        l.names(Query {
            text: "dru low".into(),
            ..q()
        }),
        ["Deep Kick.wav"]
    );
    assert_eq!(
        l.names(Query {
            favorites: true,
            ..q()
        }),
        ["Äänimatto 100%.flac"]
    );
    let tags: Vec<_> = l
        .index
        .facets()
        .unwrap()
        .tags
        .into_iter()
        .map(|t| (t.name, t.count))
        .collect();
    assert_eq!(tags, [("drum".into(), 1), ("low".into(), 2)]);
    l.index.set_tags(kick, &[]).unwrap();
    assert_eq!(l.index.facets().unwrap().tags.len(), 1);
    assert!(l.index.set_tags(kick, &["a,b".into()]).is_err());
    assert!(l.index.set_tags(kick, &["x".repeat(51)]).is_err());
}

#[test]
fn pages_do_not_overlap() {
    let mut l = library();
    l.scan();
    let mut seen = Vec::new();
    for offset in 0..5 {
        let page = l
            .index
            .search(&Query {
                offset,
                limit: 1,
                ..Query::default()
            })
            .unwrap();
        assert_eq!(page.total, 5);
        seen.push(page.samples[0].id);
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 5);
}

#[test]
fn finds_identical_files_only() {
    let mut l = library();
    // The same size as the kicks, but one bit differs.
    let mut other = fs::read(l.root.join("Drums/kick copy.wav")).unwrap();
    *other.last_mut().unwrap() ^= 1;
    fs::write(l.root.join("Drums/almost.wav"), other).unwrap();
    l.scan();
    let mut last = None;
    let report = hash_candidates(&mut l.index, &Cancel::new(), |r| last = Some(r.clone())).unwrap();
    assert_eq!(
        (report.files, report.files_total, report.skipped),
        (3, 3, 0)
    );
    assert_eq!(report.bytes, report.bytes_total);
    assert_eq!(last.unwrap(), report);
    let found = groups(&l.index, 100).unwrap();
    assert_eq!(found.len(), 1);
    let paths: Vec<_> = found[0].files.iter().map(|f| f.rel_path.as_str()).collect();
    assert_eq!(paths, ["Drums/Kicks/Deep Kick.wav", "Drums/kick copy.wav"]);
    assert!(l.index.sample(l.id_of("copy")).unwrap().duplicate);
    assert!(!l.index.sample(l.id_of("almost")).unwrap().duplicate);

    // Nothing is left to hash, until a file changes.
    assert_eq!(
        hash_candidates(&mut l.index, &Cancel::new(), |_| {})
            .unwrap()
            .files,
        0
    );
    fs::write(
        l.root.join("Drums/kick copy.wav"),
        Sound::kick(48_000, 1).wav(WavEncoding::Pcm16),
    )
    .unwrap();
    l.scan();
    assert!(groups(&l.index, 100).unwrap().is_empty());
}

#[test]
fn finds_duplicates_across_folders() {
    let mut l = library();
    let other = l.base.join("Backup");
    fs::create_dir(&other).unwrap();
    fs::copy(l.root.join("Drums/snare_01.aiff"), other.join("sn.aiff")).unwrap();
    let other_id = l.index.add_root(&other).unwrap();
    l.scan();
    index_root(&mut l.index, other_id, &Cancel::new(), |_| {}).unwrap();
    hash_candidates(&mut l.index, &Cancel::new(), |_| {}).unwrap();
    let found = groups(&l.index, 100).unwrap();
    assert_eq!(found.len(), 2);
    assert!(
        found
            .iter()
            .any(|g| g.files.iter().map(|f| f.root_id).eq([l.id, other_id]))
    );
}

#[test]
fn a_file_that_changed_after_indexing_is_not_hashed() {
    let mut l = library();
    l.scan();
    let path = l.root.join("Drums/kick copy.wav");
    let mut changed = fs::read(&path).unwrap();
    changed.push(0);
    fs::write(&path, changed).unwrap();
    let report = hash_candidates(&mut l.index, &Cancel::new(), |_| {}).unwrap();
    assert_eq!(report.skipped, 1);
    assert!(groups(&l.index, 100).unwrap().is_empty());
}

#[test]
fn hashes_streams_in_small_pieces() {
    let (hash, bytes) = hash_stream(&b"abc"[..], &Cancel::new(), |_| {}).unwrap();
    assert_eq!(bytes, 3);
    assert_eq!(
        hash,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let mut pieces = 0;
    hash_stream(
        std::io::Read::take(std::io::repeat(0), 3_000_000),
        &Cancel::new(),
        |n| {
            assert!(n <= 256 * 1024);
            pieces += 1;
        },
    )
    .unwrap();
    assert!(pieces > 10);
}

#[test]
fn cancelling_stops_and_keeps_finished_work() {
    let mut l = library();
    for n in 0..300 {
        fs::write(
            l.root.join(format!("{n:03}.wav")),
            Sound::sine(8_000, 1, 0.01, 440.0).wav(WavEncoding::Pcm8),
        )
        .unwrap();
    }
    let cancel = Cancel::new();
    let result = index_root(&mut l.index, l.id, &cancel, |r| {
        if r.found >= 220 {
            cancel.cancel();
        }
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    let saved = l
        .index
        .search(&Query {
            limit: 1,
            ..Query::default()
        })
        .unwrap()
        .total;
    assert!((220..305).contains(&saved), "{saved}");
    assert_eq!(l.index.roots().unwrap()[0].indexed_at, None);
    let report = l.scan();
    assert_eq!(
        (report.unchanged as i64, report.found, report.missing),
        (saved, 305, 0)
    );

    let cancel = Cancel::new();
    let result = hash_candidates(&mut l.index, &cancel, |r| {
        if r.files == 10 {
            cancel.cancel();
        }
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    let rest = hash_candidates(&mut l.index, &Cancel::new(), |_| {}).unwrap();
    assert_eq!(rest.files, 302 - 10);

    let cancel = Cancel::new();
    let endless = hash_stream(std::io::repeat(0), &cancel, |_| cancel.cancel());
    assert!(matches!(endless, Err(Error::Cancelled)));
}

#[test]
fn a_disconnected_folder_keeps_its_samples() {
    let mut l = library();
    l.scan();
    hash_candidates(&mut l.index, &Cancel::new(), |_| {}).unwrap();
    let id = l.id_of("snare");
    l.index.set_tags(id, &["keep".into()]).unwrap();
    let away = l.base.join("unplugged");
    fs::rename(&l.root, &away).unwrap();

    for mount_point_left in [false, true] {
        if mount_point_left {
            fs::create_dir(&l.root).unwrap();
        }
        assert_eq!(l.index.roots().unwrap()[0].state, RootState::Disconnected);
        assert!(matches!(
            index_root(&mut l.index, l.id, &Cancel::new(), |_| {}),
            Err(Error::Disconnected)
        ));
        assert!(matches!(l.index.sample_file(id), Err(Error::Disconnected)));
        assert_eq!(l.names(Query::default()).len(), 5);
        assert_eq!(
            l.names(Query {
                problem: Some(Problem::Missing),
                ..Query::default()
            })
            .len(),
            0
        );
        assert_eq!(groups(&l.index, 10).unwrap().len(), 1);
    }

    fs::remove_dir(&l.root).unwrap();
    fs::rename(&away, &l.root).unwrap();
    assert_eq!(l.index.roots().unwrap()[0].state, RootState::Available);
    let report = l.scan();
    assert_eq!((report.unchanged, report.missing), (5, 0));
    assert_eq!(l.index.sample(id).unwrap().tags, ["keep"]);
}

#[test]
fn files_that_are_gone_are_marked_and_can_return() {
    let mut l = library();
    l.scan();
    hash_candidates(&mut l.index, &Cancel::new(), |_| {}).unwrap();
    let id = l.id_of("copy");
    l.index.set_favorite(id, true).unwrap();
    let path = l.root.join("Drums/kick copy.wav");
    let hidden = l.base.join("hidden.wav");
    fs::rename(&path, &hidden).unwrap();
    assert_eq!(l.scan().missing, 1);
    assert!(l.index.sample(id).unwrap().missing);
    assert!(groups(&l.index, 10).unwrap().is_empty());
    assert!(matches!(l.index.sample_file(id), Err(Error::Invalid(_))));
    fs::rename(&hidden, &path).unwrap();
    assert_eq!(l.scan().missing, 0);
    let s = l.index.sample(id).unwrap();
    assert!(!s.missing && s.favorite && s.duplicate);
    fs::remove_file(&path).unwrap();
    l.scan();
    assert_eq!(l.index.remove_missing(l.id).unwrap(), 1);
    assert!(l.index.sample(id).is_err());
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let mut l = library();
    symlink(&l.root, l.root.join("Drums/loop")).unwrap();
    symlink("..", l.root.join("Pads/up")).unwrap();
    symlink(l.root.join("Drums/snare_01.aiff"), l.root.join("link.aiff")).unwrap();
    let secret = l.base.join("outside.wav");
    fs::write(&secret, Sound::kick(8_000, 1).wav(WavEncoding::Pcm8)).unwrap();
    symlink(&secret, l.root.join("outside.wav")).unwrap();
    let report = l.scan();
    assert_eq!((report.found, report.links_skipped), (5, 4));

    // An indexed file that is replaced with a link is not opened any more.
    let id = l.id_of("snare");
    fs::remove_file(l.root.join("Drums/snare_01.aiff")).unwrap();
    symlink(&secret, l.root.join("Drums/snare_01.aiff")).unwrap();
    assert!(matches!(l.index.sample_file(id), Err(Error::Invalid(_))));
    // The same for a folder on the way.
    let kick = l.id_of("Deep");
    fs::rename(l.root.join("Drums/Kicks"), l.base.join("Kicks")).unwrap();
    symlink(l.base.join("Kicks"), l.root.join("Drums/Kicks")).unwrap();
    assert!(matches!(l.index.sample_file(kick), Err(Error::Invalid(_))));
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_does_not_make_its_files_missing() {
    use std::os::unix::fs::PermissionsExt;
    let mut l = library();
    l.scan();
    let folder = l.root.join("Drums/Kicks");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
    let readable_anyway = fs::read_dir(&folder).is_ok(); // when the tests run as root
    let report = l.scan();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(report.missing, 0);
    assert_eq!(report.notes.len(), usize::from(!readable_anyway));
}

#[cfg(target_os = "linux")]
#[test]
fn names_that_are_not_unicode_are_reported() {
    use std::os::unix::ffi::OsStrExt;
    let mut l = library();
    fs::write(
        l.root.join(std::ffi::OsStr::from_bytes(b"bad\xff.wav")),
        b"x",
    )
    .unwrap();
    let report = l.scan();
    assert_eq!(report.found, 5);
    assert!(report.notes[0].contains("not valid Unicode"));
}

#[test]
fn very_deep_folders_are_skipped() {
    let mut l = library();
    let mut deep = l.root.clone();
    for _ in 0..70 {
        deep.push("d");
    }
    // Some Windows setups cannot create paths this long.
    if fs::create_dir_all(&deep).is_err() {
        return;
    }
    fs::write(deep.join("a.wav"), b"x").unwrap();
    let report = l.scan();
    assert_eq!(report.found, 5);
    assert!(report.notes[0].contains("too many nested folders"));
}

#[test]
fn folders_inside_each_other_are_refused() {
    let l = library();
    for path in [l.root.clone(), l.root.join("Drums"), l.base.clone()] {
        assert!(matches!(l.index.add_root(&path), Err(Error::Invalid(_))));
    }
    assert!(l.index.add_root(&l.root.join("Pads/broken.wav")).is_err());
    assert!(l.index.add_root(&l.base.join("nothing")).is_err());
    fs::create_dir(l.base.join("Samples 2")).unwrap();
    l.index.add_root(&l.base.join("Samples 2")).unwrap();
}

#[test]
fn exports_csv_and_json() {
    let mut l = library();
    fs::write(
        l.root.join("=HYPERLINK(1).wav"),
        Sound::sine(8_000, 1, 0.1, 440.0).wav(WavEncoding::Pcm16),
    )
    .unwrap();
    l.scan();
    let id = l.id_of("snare");
    l.index
        .set_tags(id, &["short".into(), "say \"hi\"".into()])
        .unwrap();
    let csv_file = l.base.join("list.csv");
    assert_eq!(
        export(&l.index, &csv_file, ExportFormat::Csv, false).unwrap(),
        6
    );
    let csv = fs::read_to_string(&csv_file).unwrap();
    assert_eq!(csv.lines().count(), 7);
    assert!(csv.contains("Samples,Drums/snare_01.aiff,aiff,200,48000,2,16,"));
    assert!(csv.contains(r#","say ""hi"", short","#));
    assert!(csv.contains("Samples,'=HYPERLINK(1).wav,"));
    let private = l.base.to_string_lossy().into_owned();
    assert!(!csv.contains(&private));

    let json_file = l.base.join("list.json");
    export(&l.index, &json_file, ExportFormat::Json, false).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&json_file).unwrap()).unwrap();
    assert_eq!(json["version"], 1);
    assert_eq!(json["samples"].as_array().unwrap().len(), 6);
    assert_eq!(json["samples"][0]["path"], "=HYPERLINK(1).wav");
    export(&l.index, &json_file, ExportFormat::Json, true).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&json_file).unwrap()).unwrap();
    assert!(json["samples"][0]["library"].as_str().unwrap().len() > "Samples".len());

    let left: Vec<_> = fs::read_dir(&l.base)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| n.to_string_lossy().contains("part"))
        .collect();
    assert!(left.is_empty());
}

#[test]
fn an_empty_index_exports_valid_files() {
    let dir = tempfile::tempdir().unwrap();
    let index = Index::open(&dir.path().join("index.db")).unwrap();
    export(&index, &dir.path().join("a.csv"), ExportFormat::Csv, false).unwrap();
    export(
        &index,
        &dir.path().join("a.json"),
        ExportFormat::Json,
        false,
    )
    .unwrap();
    assert!(
        fs::read_to_string(dir.path().join("a.csv"))
            .unwrap()
            .starts_with("library,path,")
    );
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.path().join("a.json")).unwrap()).unwrap();
    assert_eq!(json["samples"].as_array().unwrap().len(), 0);
}

#[test]
fn exports_never_go_into_a_library_folder() {
    let l = library();
    let inside = l.root.join("Drums/list.csv");
    assert!(matches!(
        export(&l.index, &inside, ExportFormat::Csv, false),
        Err(Error::Invalid(_))
    ));
    let detour = l.base.join("Samples/Pads/../list.csv");
    assert!(export(&l.index, &detour, ExportFormat::Csv, false).is_err());
    assert!(export(&l.index, &l.base.join("list.wav"), ExportFormat::Csv, false).is_err());
    assert!(!inside.exists());
}

#[test]
fn everything_is_there_after_a_restart() {
    let mut l = library();
    l.scan();
    let id = l.id_of("snare");
    l.index.set_tags(id, &["kept".into()]).unwrap();
    l.index.set_favorite(id, true).unwrap();
    let again = Index::open(&l.base.join("index.db")).unwrap();
    let s = again.sample(id).unwrap();
    assert_eq!((s.favorite, s.tags), (true, vec!["kept".to_owned()]));
}

#[test]
fn migrates_an_older_database_and_keeps_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.db");
    let old = create_old_database(&path, 1).unwrap();
    old.execute_batch(
        "INSERT INTO roots VALUES (1, '/samples', 5, 6);
         INSERT INTO samples (id, root_id, rel_path, name, size, modified_ns) VALUES (9, 1, 'a/b.wav', 'b.wav', 10, 20);",
    )
    .unwrap();
    drop(old);
    let mut index = Index::open(&path).unwrap();
    assert_eq!(index.schema_version().unwrap(), SCHEMA_VERSION);
    let s = index.sample(9).unwrap();
    assert_eq!(
        (s.rel_path.as_str(), s.size, s.favorite),
        ("a/b.wav", 10, false)
    );
    assert_eq!(index.set_tags(9, &["new".into()]).unwrap(), ["new"]);
    let copy = rusqlite::Connection::open(dir.path().join("index.v1.bak")).unwrap();
    let count: i64 = copy
        .query_row("SELECT count(*) FROM samples", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn a_failed_migration_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.db");
    let old = create_old_database(&path, 1).unwrap();
    old.execute_batch("CREATE TABLE sample_tags (x)").unwrap(); // makes step 2 fail half way
    drop(old);
    assert!(matches!(Index::open(&path), Err(Error::Database(_))));
    let db = rusqlite::Connection::open(&path).unwrap();
    let version: i64 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 1);
    assert!(db.prepare("SELECT favorite FROM samples").is_err());
}

#[test]
fn a_newer_database_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.db");
    drop(Index::open(&path).unwrap());
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    assert!(matches!(
        Index::open(&path),
        Err(Error::NewerDatabase { found: 99, .. })
    ));
}
