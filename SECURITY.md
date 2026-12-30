# Security and privacy

## How the app protects your files and data

- **Audio files are opened for reading only.** No part of the program can change, move or delete
  them. Reading can update the "last accessed" time that some file systems keep.
- **The only files it writes** are its index and the exports you ask for. An export into one of your
  library folders is refused.
- **No network.** The program makes no network requests. The window's content security policy
  allows it to talk only to the program itself, and it cannot open web pages.
- **Audio files are untrusted.** Sizes in a file are never used to reserve memory. The number of
  header chunks is limited to 4,096. A damaged file is listed as unreadable and does not stop the
  run.
- **Previews are limited** to 30 seconds and 16 MB of decoded sound. If the FLAC decoder fails on
  damaged data, only that preview fails.
- **Links are not followed,** so a loop of links cannot trap the app, and a link cannot lead it out
  of the folders you chose. Before a file is played, the app checks again that it is still a regular
  file inside its folder.
- **The window cannot name files.** It asks for samples by their number in the index. Folders and
  export files are chosen in the system's own dialogs.
- **File names and tags are shown as text,** never as HTML, and are never put into database commands.
- **CSV exports** get an apostrophe before text that a spreadsheet would run as a formula.

## What to keep in mind

- The index and its exports contain file and folder names, which can be private. The index is not
  encrypted. Anyone who can read your files can read it.
- "Include where the folders are" adds full paths, often with your user name, to an export.
- Another program that swaps files for links at the same moment as the app reads them can make it
  read another file. It would only show that file's length and format.
- Playback uses the sound system of the web view, WebKitGTK or WebView2. Keep your system updated.

## Reporting a problem

Please use [private vulnerability reporting](https://github.com/jahau/sample-library-index/security/advisories/new)
instead of a public issue. If that page is not available, open an issue that asks for a contact and
leaves out the details.
