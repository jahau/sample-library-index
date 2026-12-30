# Sample Library Index

[![CI](https://github.com/jahau/sample-library-index/actions/workflows/ci.yml/badge.svg)](https://github.com/jahau/sample-library-index/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/jahau/sample-library-index)](https://github.com/jahau/sample-library-index/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A desktop application that indexes your own audio samples on your own computer. Search thousands of
WAV, AIFF and FLAC files by name, folder, tag, length or format, listen to them, and find files that
you have more than once.

It only reads your audio files. It never changes, moves or deletes them, and it never uses the
network.

![The library with search, filters, tags and a sample that is playing](docs/media/library.png)

## Find duplicate files

![Demo: the duplicate check finds a kick drum in three places](docs/media/duplicates.gif)

The app compares whole files with SHA-256. It reads only files that have the same size as another
file, in small pieces, and you can cancel at any time. Finished work is kept.

Two files are duplicates here only if every byte is the same. A recording that sounds the same but
has another format, volume or tag is **not** found. The app shows where the copies are. What you do
with them is up to you.

## What it does

- **Indexes folders** that you choose, and shows length, sample rate, channels, bit depth and size.
  The next run reads only new and changed files.
- **Searches** names, folders and tags, and filters by format, length, sample rate and channels.
- **Tags and favorites** are kept in the index, not in your files.
- **External drives:** when a drive is not connected, its samples stay in the list with their tags,
  marked as disconnected.
- **Plays** the first 30 seconds of a sample.
- **Exports** the index as CSV or JSON. The place of your folders on the computer is left out unless
  you ask for it.
- **Works with the keyboard:** Tab moves between controls, and the arrow keys move in the list.

## Install

There is no release yet. When there is one, its packages will be on the
[releases page](https://github.com/jahau/sample-library-index/releases) with a `SHA256SUMS` file.

| System | Package | Tested |
| --- | --- | --- |
| Linux, x64 | `.deb`, `.rpm`; needs WebKitGTK 4.1 (Ubuntu 22.04 or newer, for example) | The application from the `.deb`, on Ubuntu 24.04. The `.rpm` is not tested. |
| Windows 10 and 11, x64 | `-setup.exe`; not signed, so Windows shows a warning | Only what CI tests: installing and opening the window |
| macOS | None | **Not tested.** The code has nothing that is specific to macOS, but nobody has tried it. |

On Linux, playback needs GStreamer's base and good plugins (`gstreamer1.0-plugins-base` and
`gstreamer1.0-plugins-good`), which most desktops have.

To build it yourself, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Supported files

| Format | Listed with metadata | Playback |
| --- | --- | --- |
| WAV, including RF64 and BW64 | All | PCM 8–32 bits, float 32 and 64 bits |
| AIFF and AIFF-C | All | PCM 8–32 bits, float 32 and 64 bits |
| FLAC | All | All |

Compressed WAV and AIFF-C files, such as ADPCM or MP3 in a WAV file, are listed but cannot be played.
Their length is shown if the file states it. Files are found by the extensions `.wav`, `.wave`,
`.aif`, `.aiff`, `.aifc` and `.flac`, and their format is then decided from their content. MP3, Ogg
and other formats are not indexed. More in [docs/formats.md](docs/formats.md).

## Your data

- **The index** is one SQLite file, `index.db`, in the application's data folder:
  - Linux: `~/.local/share/io.github.jahau.sample-library-index/`
  - Windows: `%LOCALAPPDATA%\io.github.jahau.sample-library-index\`
- It contains folder and file names, metadata, checksums, tags and favorites. It contains no audio.
- To start again, close the app and delete that folder. Your samples are not affected.
- When a new version changes the format of the index, it first saves a copy next to it.
- `sample-library-index --data-dir <folder>` keeps the index somewhere else, for example on the
  drive with your samples.

There is no account, no telemetry and no update check. [SECURITY.md](SECURITY.md) tells how the app
handles damaged files and what it does not protect against.

## Limits

- Symbolic links and Windows junctions are not followed. The app tells how many it skipped.
- Folders inside each other cannot be added separately.
- Files whose names are not valid Unicode are skipped and reported.
- Folders nested more than 64 levels deep are skipped and reported.
- Moving a file looks like one missing and one new file, so its tags stay with the old place.
- Hard links to the same file count as duplicates, although they take no extra space.
- The duplicates view shows the 500 groups that take the most space.

## Try it without your own files

The demo library is synthetic: a program calculates every sound.

```console
$ cargo run -p sample-index-core --example demo_library -- demo demo-data
$ sample-library-index --data-dir demo-data
```

## License

[MIT](LICENSE). The packages include other open-source software, see
[docs/licenses.md](docs/licenses.md). The names of the audio formats belong to their owners.
