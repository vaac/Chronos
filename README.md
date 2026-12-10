# Chronos Chapters

[日本語の使い方](README.ja.md)

Chronos Chapters is a Windows video player for reviewing long recordings, including OBS recordings that are still being written. This edition adds named chapters and a chapter-based seek range to Chronos.

## Install on Windows

Download `Chronos-Chapters-Setup-x64.exe` from a Chapter Edition pre-release on the [Releases page](https://github.com/vaac/Chronos/releases).

| Setup option | App data |
| --- | --- |
| Install for this Windows user | Registers Chronos Chapters as a separate app and stores settings and logs in `%APPDATA%\ChronosChapters`. |
| Portable | Keeps settings and logs in the `data` folder beside the executable. Choose a writable installation folder. |

Both modes can coexist with standard Chronos. The `fix/chapter-based-seek` branch is based on upstream Chronos v0.1.9.

## Manage chapters

1. Open a local recording and move to the position you want to mark.
2. Choose **Chapters → Add Chapter**, or press **C**.
3. Open **Chapters → Chapter List** to jump to, rename, or delete a chapter. Use **Page Up** and **Page Down** to navigate between chapters.
4. In **Chapter List**, choose **Set Start** beside a chapter to make it the start of the seek bar. Press **R** or use **Chapter-based Seek Range** to toggle the range.

Chronos stores chapters in a sidecar file next to the recording. For example, `recording.mkv` uses `recording.mkv.chapters.json`. Keep the two files together when moving the recording. Chapter management needs write access to the recording folder. The standard marker shortcut remains available, and chapter shortcuts can be customized in **Settings**.

Chapter management works while a local recording is open, including growing MKV and MPEG-TS files. The seekable end depends on the media container and how much data the recorder has written.

## Choose a cursor

From the **ファイル** menu, choose **設定** and find **Cursor Mode** in the Settings window. **System Cursor** uses the Windows pointer and is the default. **Software Cursor** draws the pointer in the Chronos window for capture setups that need it in the app image. Switching takes effect immediately. For OBS, check the selected capture source's cursor setting so you capture the pointer once.

## Chapter shortcuts and seek start

The bottom chapter controls open the list, save a chapter, and move to the previous or next chapter. Select a chapter name in the list, then use **Set Chapter Start**, or use **Set Start** on that row. The active chapter has a **Seek Start** badge.

**Set Current Start** starts the seek range at the current playback position, including when paused. An existing chapter at the same millisecond takes precedence. Other positions are temporary and do not create chapters. **Seek Range** disables or restores the last start for the open file. Enable **Hide chapters before seek start** in Settings to hide earlier chapters from the list while the range is active.

## Build from source

Use Windows x64 with Rust (MSVC toolchain), Visual Studio C++ Build Tools, LLVM and 7-Zip. The Windows workflow installs the same dependencies for CI.

```powershell
pwsh -File packaging/get-windows-dependencies.ps1
cargo build --release --locked
```

The executable is `target\release\Chronos-Chapters.exe`. To assemble an installer with Inno Setup, run:

```powershell
pwsh -File packaging/package-windows.ps1 -Compiler 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'
```

The installer is written to `target\windows-package\Chronos-Chapters-Setup-x64.exe`.
