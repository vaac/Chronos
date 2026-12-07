$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = Split-Path -Parent $PSScriptRoot
$cache = Join-Path $root 'target\windows-dependencies'
$lib = Join-Path $root 'lib'
New-Item -ItemType Directory -Force -Path $cache, $lib | Out-Null

function Get-Archive($url, $sha256) {
    $path = Join-Path $cache ([IO.Path]::GetFileName($url))
    Invoke-WebRequest -Uri $url -OutFile $path
    if ((Get-FileHash -LiteralPath $path).Hash -ne $sha256) {
        throw "SHA-256 mismatch: $path"
    }
    $path
}

$ffmpegName = 'ffmpeg-9.1-full_build-shared'
$ffmpeg = Get-Archive "https://github.com/GyanD/codexffmpeg/releases/download/9.1/$ffmpegName.zip" 'd010a19b78d5eae62dca8d4c7f195acd56dae8ed6fb85f72821edd9437da2898'
Expand-Archive -LiteralPath $ffmpeg -DestinationPath $cache -Force
$ffmpegRoot = Join-Path $lib 'ffmpeg'
New-Item -ItemType Directory -Force -Path $ffmpegRoot | Out-Null
Copy-Item -Path "$cache\$ffmpegName\*" -Destination $ffmpegRoot -Recurse -Force

$mpv = Get-Archive 'https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261204/mpv-dev-x86_64-20261204-git-97f1d50712.7z' 'eab23d8f7ccdc68e09c12372338a23fee8e279e6f74ddccc5b449cf2919ad201'
& (Join-Path $env:ProgramFiles '7-Zip\7z.exe') x $mpv "-o$lib\mpv" -y
if ($LASTEXITCODE -ne 0) { throw 'Could not extract libmpv.' }

$fontSource = 'https://raw.githubusercontent.com/google/fonts/295d98a7a0c17c68f1341eaeea354e7960ea70d3/ofl/notosansjp'
New-Item -ItemType Directory -Force -Path "$lib\fonts", "$lib\cursor" | Out-Null
Invoke-WebRequest "$fontSource/NotoSansJP%5Bwght%5D.ttf" -OutFile "$lib\fonts\NotoSansJP-Regular.ttf"
Invoke-WebRequest "$fontSource/OFL.txt" -OutFile "$lib\fonts\OFL.txt"
Copy-Item -Path "$PSScriptRoot\cursor\*.png" -Destination "$lib\cursor" -Force
