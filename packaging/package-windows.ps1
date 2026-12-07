param([Parameter(Mandatory)][string]$Compiler)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$output = Join-Path $root 'target\windows-package'
$payload = Join-Path $output 'payload'
Push-Location -LiteralPath $root
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    New-Item -ItemType Directory -Force -Path $payload, "$payload\licenses" | Out-Null
    Copy-Item -LiteralPath 'target\release\Chronos-Chapters.exe', 'lib\mpv\libmpv-2.dll' -Destination $payload -Force
    Copy-Item -Path 'lib\ffmpeg\bin\*.dll' -Destination $payload -Force
    $notices = @{
        'FFmpeg-LICENSE.txt' = 'lib\ffmpeg\LICENSE'
        'FFmpeg-Build.txt' = 'lib\ffmpeg\README.txt'
        'NotoSansJP-OFL.txt' = 'lib\fonts\OFL.txt'
    }
    foreach ($name in $notices.Keys) {
        if (Test-Path -LiteralPath $notices[$name]) {
            Copy-Item -LiteralPath $notices[$name] -Destination "$payload\licenses\$name" -Force
        }
    }
    Get-ChildItem 'lib\mpv' -File | Where-Object Name -Match '^(license|copying)' | Copy-Item -Destination "$payload\licenses" -Force
    @'
FFmpeg: https://github.com/GyanD/codexffmpeg/releases/tag/9.1
libmpv: https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261204
mpv source: https://github.com/mpv-player/mpv
'@ | Set-Content -LiteralPath "$payload\licenses\Sources.txt" -Encoding utf8

    $version = (Select-String -LiteralPath Cargo.toml -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    & $Compiler "/DPayloadDir=$payload" "/DOutputPath=$output" "/DAppVersion=$version" "$PSScriptRoot\Chronos-Chapters.iss"
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup compilation failed.' }
} finally {
    Pop-Location
}
