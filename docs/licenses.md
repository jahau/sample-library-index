# Licences

Sample Library Index is under the [MIT licence](../LICENSE).

## Formats and decoders

| Part | Used for | Licence |
| --- | --- | --- |
| Own code | WAV and AIFF headers and PCM data, FLAC headers | MIT |
| [claxon](https://github.com/ruuda/claxon) | Decoding FLAC for playback | Apache-2.0 |

The app only reads audio. It contains no encoder, no MP3 or AAC decoder and no FFmpeg. FLAC is an open
format, and WAV and AIFF with PCM data are plain containers. Compressed data in WAV or AIFF-C files is
not decoded. This is a review by the developers, not legal advice.

The system's web view plays the decoded samples. WebKitGTK, GStreamer and WebView2 are parts of the
system, or are installed separately, and are not in the packages.

## Software in the packages

Every package has a `THIRD-PARTY-NOTICES.txt` with the licence texts. `npm run licenses` creates it
from the lock files.

- **Rust crates** may have these licences: MIT, Apache-2.0, BSD-3-Clause, MPL-2.0, Unicode-3.0,
  Unlicense and Zlib. `cargo deny check` enforces the list in `deny.toml`.
- **MPL-2.0** applies to a few small crates that Tauri uses: `cssparser`, `cssparser-macros`,
  `dtoa-short`, `option-ext` and `selectors`. It covers changes to those files, not programs that use
  them. They are used without changes, and the notices tell where their source code is.
- **SQLite** is in the public domain.
- **`libgsttauriasset.so`** in the Linux packages is a GStreamer plugin that Tauri's bundler adds by
  itself. This app does not use it, because it does not turn on Tauri's asset protocol. Its licence is
  MIT or Apache-2.0.
- **npm packages** in the window are React and the Tauri API, under MIT or Apache-2.0.
  `npm run licenses -- --check` checks them and the build tools.

## Sounds and pictures

The repository has no recorded or third-party samples. The program in `fixtures` calculates all
sounds in the tests and the demo. The icon and the screenshots were made for this project.
