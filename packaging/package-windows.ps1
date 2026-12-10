param(
    [Parameter(Mandatory)][string]$Compiler,
    [string]$PackageVersion,
    [switch]$UseExistingBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$output = Join-Path $root 'target\windows-package'
$payload = Join-Path $output 'payload'
Push-Location -LiteralPath $root
try {
    if (!$UseExistingBuild) {
        cargo build --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    }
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
    Get-ChildItem 'lib\mpv' -File | Where-Object Name -Match '^(license|copying|mpv-|copyright)' | Copy-Item -Destination "$payload\licenses" -Force
    $mpv = Get-Item -LiteralPath "$payload\libmpv-2.dll"
    $mpvHash = (Get-FileHash -LiteralPath $mpv.FullName).Hash
    $source = 'https://github.com/mpv-player/mpv'
    if ($mpv.VersionInfo.ProductVersion -match '-g([0-9a-f]{7,40})$') {
        $source += "/tree/$($Matches[1])"
    }
    @"
FFmpeg: https://github.com/GyanD/codexffmpeg/releases/tag/9.1
libmpv $($mpv.VersionInfo.ProductVersion) source: $source
Bundled libmpv-2.dll SHA-256: $mpvHash
Noto Sans JP: https://github.com/google/fonts/tree/295d98a7a0c17c68f1341eaeea354e7960ea70d3/ofl/notosansjp
"@ | Set-Content -LiteralPath "$payload\licenses\Sources.txt" -Encoding utf8

    if (!$PackageVersion) {
        $PackageVersion = (Select-String -LiteralPath Cargo.toml -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    }
    & $Compiler "/DPayloadDir=$payload" "/DOutputPath=$output" "/DAppVersion=$PackageVersion" "$PSScriptRoot\Chronos-Chapters.iss"
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup compilation failed.' }

    $archive = Join-Path $output 'Chronos-Chapters-Portable-x64.zip'
    $temporary = "$archive.$([guid]::NewGuid().ToString('N')).tmp"
    try {
        $zip = [IO.Compression.ZipFile]::Open($temporary, [IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($file in (Get-ChildItem -LiteralPath $payload -Recurse -File)) {
                $relative = [IO.Path]::GetRelativePath($payload, $file.FullName).Replace('\', '/')
                [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                    $zip, $file.FullName, "Chronos-Chapters-Portable/$relative")
            }
            $marker = $zip.CreateEntry('Chronos-Chapters-Portable/portable.ini')
            $writer = [IO.StreamWriter]::new($marker.Open())
            try {
                $writer.WriteLine('[ChronosChapters]')
                $writer.WriteLine('Mode=Portable')
            } finally {
                $writer.Dispose()
            }
        } finally {
            $zip.Dispose()
        }
        Move-Item -LiteralPath $temporary -Destination $archive -Force
    } finally {
        if (Test-Path -LiteralPath $temporary) {
            Remove-Item -LiteralPath $temporary
        }
    }
    Write-Host "Portable archive: $archive"
} finally {
    Pop-Location
}
