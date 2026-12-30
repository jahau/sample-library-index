The first version of a desktop application that indexes your own WAV, AIFF and FLAC samples on your
own computer.

- Search by name, folder and tag, and filter by format, length, sample rate and channels
- Tags and favorites that stay when you unplug a drive
- Exact duplicate files with SHA-256
- Playback of the first 30 seconds
- Export as CSV or JSON

The app only reads your audio files and never uses the network.

## Good to know

- The packages are not signed. Windows shows a warning when you open the installer.
- The `.deb` and the Windows installer are installed and opened automatically before a release. The
  `.rpm` is not tested, and playback has only been tested on Linux.
- macOS is not tested, and there is no package for it.
- Duplicates are files with exactly the same bytes, not recordings that sound alike.

Check your download with `sha256sum -c SHA256SUMS --ignore-missing`.
