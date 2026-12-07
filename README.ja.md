# Chronos Chapters

[English](README.md)

Chronos Chapters は、OBS などで録画中のファイルを含む、長時間の録画を見返すための Windows 向け動画プレーヤーです。Chronos に、名前付きチャプターとチャプターを起点にしたシーク範囲を追加しています。

## Windows にインストール

[Releases ページ](https://github.com/vaac/Chronos/releases)にある Chapter Edition のプレリリースから `Chronos-Chapters-Setup-x64.exe` をダウンロードします。

| インストール方式 | 設定とログの保存先 |
| --- | --- |
| Install for this Windows user | Chronos Chapters を別アプリとして登録し、`%APPDATA%\ChronosChapters` に保存します。 |
| Portable | 実行ファイルと同じ場所にある `data` フォルダーに保存します。書き込み可能なインストール先を選んでください。 |

どちらも通常版の Chronos と共存できます。以下は現在の `chapter-based-seek` ブランチの説明です。以前のインストーラーでは一部の設定が使えない場合があります。

## チャプターを管理する

1. ローカルの録画ファイルを開き、チャプターを追加したい位置に移動します。
2. **Chapters → Add Chapter** を選ぶか、**C** を押します。
3. **Chapters → Chapter List** から、チャプターへの移動、名前の変更、削除ができます。前後のチャプターへは **Page Up** と **Page Down** で移動できます。
4. **Chapter List** でチャプター横の **Set Start** を選ぶと、その位置がシークバーの始点になります。**R** または **Chapter-based Seek Range** で範囲を切り替えられます。

チャプター情報は録画ファイルと同じフォルダーに保存します。たとえば `recording.mkv` のチャプターは `recording.mkv.chapters.json` に保存されます。録画を移動するときは、このファイルも一緒に移動してください。チャプターの編集には録画フォルダーへの書き込み権限が必要です。従来のマーカーは引き続き使えます。チャプター用のキーは **Settings** で変更できます。

書き込み中の MKV や MPEG-TS でも、ローカルの録画を開いたままチャプターを管理できます。シークできる末尾は録画形式や録画ソフトの書き込み状況によって変わります。

## カーソルを選ぶ

**ファイル → 設定** を開き、**Cursor Mode** を選びます。既定の **System Cursor** は Windows のポインターを使います。キャプチャ映像にアプリ側でカーソルを描画したい場合は **Software Cursor** を選びます。切り替えは即時に反映されます。OBS で使う場合は、カーソルが二重に映らないようキャプチャソース側のカーソル設定も確認してください。

## ソースからビルド

Windows x64、Rust の MSVC ツールチェーン、Visual Studio C++ Build Tools、LLVM、7-Zip が必要です。Windows 用の GitHub Actions も同じ依存関係をセットアップします。

```powershell
pwsh -File packaging/get-windows-dependencies.ps1
cargo build --release --locked
```

実行ファイルは `target\release\Chronos-Chapters.exe` に出力されます。Inno Setup でインストーラーを作るには、以下を実行します。

```powershell
pwsh -File packaging/package-windows.ps1 -Compiler 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'
```

インストーラーは `target\windows-package\Chronos-Chapters-Setup-x64.exe` に出力されます。
