# Chronos Chapter Edition — Experimental Pre-release

This experimental build is based on Chronos v0.1.9. It adds chapter management and chapter-based seeking for reviewing long recordings while they are still in progress.

## New Features

- **Chapter Management** — Add, edit, delete, and navigate chapters independently of the existing bookmark system.
- **Live Recording Support** — Add and navigate chapters while supported media files are still being recorded.
- **Sidecar Storage** — Save chapter information in separate sidecar files without modifying the original media.
- **Chapter Markers** — Display chapter positions directly on the seek bar.
- **Chapter Navigation** — Navigate between chapters using dedicated controls.
- **Chapter-Based Seek Range** — Use a selected chapter as the starting point of the seek bar, making navigation through long recordings easier. This feature can be toggled on or off.
- **Customizable Keyboard Shortcuts** — Configure shortcuts for chapter-related operations.
- **Cursor Modes** — Use the Windows cursor by default or switch to the software cursor for capture. The software cursor can update between video frames.

## Installation

- **Installer** — Run `Chronos-Chapters-Setup-x64.exe` and choose installation for the current Windows user or for all users. Installing for all users requires administrator approval.
- **Portable ZIP** — Extract `Chronos-Chapters-Portable-x64.zip` and run `Chronos-Chapters.exe` from the extracted folder. The included `portable.ini` keeps settings and logs inside that folder.

This release improves seeking in large standard MKV recordings while they are still being written. It also bounds reads for seekbar previews and the last complete Cluster.

## Important Notes

- This is an experimental pre-release built from the `fix/chapter-based-seek` branch.
- Chapter information is stored externally rather than embedded into media files.
- Seeking behavior during active recording may vary depending on the container format and recording state.
- Bugs and compatibility issues may occur.

## Feedback

Bug reports, feature requests, and feedback are welcome.

This build is distributed independently of the main development branch and does not replace the standard Chronos release.
