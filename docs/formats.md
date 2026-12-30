# Audio formats

The app has its own readers for WAV and AIFF headers and PCM data, and for the FLAC stream
description. FLAC audio is decoded with [claxon](https://github.com/ruuda/claxon).

## What is read

| Value | WAV | AIFF, AIFF-C | FLAC |
| --- | --- | --- | --- |
| Rate, channels, bits | `fmt ` chunk | `COMM` chunk | `STREAMINFO` block |
| Length | Size of the `data` chunk; `fact` chunk for compressed data | `COMM` chunk, limited by the `SSND` chunk | `STREAMINFO` block |

- If a file was cut short, the length is what is really there.
- RF64 and BW64 files, which can be larger than 4 GB, state their size in a `ds64` chunk.
- Some FLAC files that were written as a stream do not state their length. It is shown as "–".
- An ID3 tag before FLAC data is skipped.
- Titles, artists, tempo, key, loops and other tags in the files are not read.

## Playback

The program decodes the start of a file, at most 30 seconds, to 16-bit samples, and the web view plays
them. Playback is for recognizing a sample, not for judging its quality: 24-bit and float files are
reduced to 16 bits, and only the first two channels are heard. The web view may refuse unusual sample
rates.

Supported encodings: integer PCM with 1 to 4 bytes per sample, and 32-bit and 64-bit float. AIFF-C
types `NONE`, `twos`, `sowt`, `in24`, `in32`, `fl32` and `fl64`.

## Exports

A CSV export has a header row, and a JSON export is one object with `format`, `version` (now 1) and
`samples`. Both have the same fields:

| Field | Meaning |
| --- | --- |
| `library` | Name of the folder in the library, or its full path if you chose that |
| `path` | Path inside that folder, always with `/` |
| `format` | `wav`, `aiff` or `flac`; empty if the file is unreadable |
| `duration_ms`, `sample_rate`, `channels`, `bits_per_sample` | Empty if unknown |
| `size_bytes` | File size when it was indexed |
| `favorite`, `missing` | `true` or `false` |
| `tags` | A list in JSON; separated by commas in CSV |
| `sha256` | Only for files that the duplicate check had to read |
| `error` | Why the file is unreadable |
