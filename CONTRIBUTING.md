# Contributing

You need the current stable [Rust](https://rustup.rs/), Node.js 22.18 or newer, and the
[system packages that Tauri needs](https://tauri.app/start/prerequisites/).

```bash
npm ci
npm run app               # the application with live reload
npm run lint
npm run typecheck
npm test                  # the window, with a replaced program behind it
cargo fmt --all
cargo test -p sample-index-core      # indexing, audio, duplicates, export, migrations
cargo clippy --all-targets -- -D warnings   # needs `npm run build` first
```

On Linux, this test uses the real application like a person would. It needs `webkit2gtk-driver` and
`xvfb`:

```bash
npx tauri build --no-bundle
xvfb-run npm run test:app
```

With `-- --media <folder>` it also saves the screenshots and the frames of the demo in the README.

| Folder | Contents |
| --- | --- |
| `core` | Everything about files and the database. No window and no network. |
| `src-tauri` | The window, its commands and the long tasks |
| `src` | What the window shows, in React |
| `fixtures` | Calculates small WAV, AIFF and FLAC files for tests and the demo |

## Rules

1. **Source files are read only.** Never open a file in a library folder for writing. The test
   `source_files_stay_exactly_the_same` must pass.
2. **Local only.** No network requests, telemetry or accounts.
3. **Files are untrusted.** Check every value from a file before you calculate with it, and never
   reserve memory by a size that a file gives.
4. **Old indexes keep opening.** Published steps in `MIGRATIONS` never change. Add a new step and a
   test for it.
5. **Say what is certain.** Equal checksums mean identical files. They say nothing about files that
   sound alike.
6. **No recorded or third-party samples** in the repository. Extend `fixtures` instead.
7. **Licences.** `cargo deny check` and `npm run licenses -- --check` must pass.

## Packages

`npm run package` writes the packages for your system to `target/release/bundle`. It needs
[cargo-about](https://github.com/EmbarkStudios/cargo-about) for the licence notices. CI builds the
packages for all systems and collects them with checksums as `release-files`. The version is in
`Cargo.toml` and `package.json`.

A person checks and publishes a release. Nothing is published automatically.
