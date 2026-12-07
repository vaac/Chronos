$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$setup = Join-Path $root 'target\windows-package\Chronos-Chapters-Setup-x64.exe'
$temp = Join-Path ([IO.Path]::GetTempPath()) ("chronos-setup-" + [guid]::NewGuid())
$installed = Join-Path $temp 'installed'
$portable = Join-Path $temp 'portable'
$apps = 'HKCU:\Software\RegisteredApplications'
$name = 'Chronos Chapters'
$progId = 'HKCU:\Software\Classes\vaac.ChronosChapters.Video'

function Invoke-Setup($mode, $destination) {
    $log = Join-Path $temp "$mode.log"
    $arguments = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR="{0}" /LOG="{1}"' -f $destination, $log
    if ($mode -eq 'Portable') { $arguments += ' /PORTABLE=1' }
    $process = Start-Process $setup -ArgumentList $arguments -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 40 }
        throw "$mode setup failed with exit code $($process.ExitCode)."
    }
    foreach ($file in 'Chronos-Chapters.exe', 'libmpv-2.dll', 'avformat-63.dll') {
        if (!(Test-Path -LiteralPath (Join-Path $destination $file))) { throw "$mode is missing $file." }
    }
}

New-Item -ItemType Directory -Path $temp | Out-Null
Invoke-Setup Portable $portable
if (!(Test-Path -LiteralPath "$portable\portable.ini") -or
    (Test-Path -LiteralPath "$portable\unins000.exe") -or
    (Get-ItemPropertyValue -Path $apps -Name $name -ErrorAction SilentlyContinue)) {
    throw 'Portable setup changed Windows app registration or did not create its marker.'
}

Invoke-Setup Installed $installed
if ((Test-Path -LiteralPath "$installed\portable.ini") -or
    !(Test-Path -LiteralPath "$installed\unins000.exe") -or
    (Get-ItemPropertyValue -Path $apps -Name $name) -ne 'Software\vaac\ChronosChapters\Capabilities' -or
    (Get-Item -LiteralPath "$progId\shell\open\command").GetValue('') -ne ('"{0}\Chronos-Chapters.exe" "%1"' -f $installed)) {
    throw 'Installed setup did not register its executable.'
}

$process = Start-Process "$installed\unins000.exe" -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode -ne 0 -or
    (Get-ItemPropertyValue -Path $apps -Name $name -ErrorAction SilentlyContinue) -or
    !(Test-Path -LiteralPath "$portable\Chronos-Chapters.exe")) {
    throw 'Uninstall did not remove the installed app registration and preserve the portable copy.'
}
