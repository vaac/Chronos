param([switch]$PortableOnly)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$package = Join-Path $root 'target\windows-package'
$setup = Join-Path $package 'Chronos-Chapters-Setup-x64.exe'
$zip = Join-Path $package 'Chronos-Chapters-Portable-x64.zip'
$temp = Join-Path ([IO.Path]::GetTempPath()) ("chronos-setup-" + [guid]::NewGuid())
$name = 'Chronos Chapters'
$capabilities = 'Software\vaac\ChronosChapters\Capabilities'
$progId = 'Software\Classes\vaac.ChronosChapters.Video'
$required = 'Chronos-Chapters.exe', 'libmpv-2.dll', 'avformat-63.dll'

function Assert-Payload($destination) {
    foreach ($file in $required) {
        $expected = (Get-FileHash -LiteralPath (Join-Path "$package\payload" $file)).Hash
        $actual = (Get-FileHash -LiteralPath (Join-Path $destination $file)).Hash
        if ($actual -ne $expected) { throw "Incorrect payload file: $destination\$file" }
    }
}

New-Item -ItemType Directory -Path $temp | Out-Null
Expand-Archive -LiteralPath $zip -DestinationPath $temp
$portable = Join-Path $temp 'Chronos-Chapters-Portable'
Assert-Payload $portable
if (!(Test-Path -LiteralPath "$portable\portable.ini") -or
    (Get-ChildItem -LiteralPath $portable -Filter 'unins*.exe')) {
    throw 'The ZIP does not contain a standalone portable application.'
}

$log = Join-Path $temp 'RejectPortable.log'
$argsLine = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOCLOSEAPPLICATIONS /CURRENTUSER /DIR="{0}" /LOG="{1}"' -f $portable, $log
$process = Start-Process $setup -ArgumentList $argsLine -WindowStyle Hidden -PassThru
if (!$process.WaitForExit(60000)) {
    $process.Kill()
    throw 'Setup did not finish checking the portable destination.'
}
if ($process.ExitCode -eq 0 -or !(Select-String -LiteralPath $log -SimpleMatch 'This folder contains a portable copy' -Quiet)) {
    throw 'Setup did not reject the portable destination.'
}
Assert-Payload $portable
Write-Host 'Portable ZIP and protection against installing over it passed.'
if ($PortableOnly) { return }

function Assert-Registration($hive, $expected) {
    $appKey = "$hive\Software\RegisteredApplications"
    $actual = [Microsoft.Win32.Registry]::GetValue($appKey, $name, $null)
    if ($actual -ne $expected) { throw "Unexpected Chronos Chapters registration in $hive." }
}

foreach ($hive in 'HKEY_CURRENT_USER', 'HKEY_LOCAL_MACHINE') {
    Assert-Registration $hive $null
    if (Test-Path -LiteralPath "Registry::$hive\$progId") {
        throw "The installer test requires a clean registry in $hive."
    }
}

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$admin = [Security.Principal.WindowsPrincipal]::new($identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$scopes = @(@{ Argument = '/CURRENTUSER'; Hive = 'HKEY_CURRENT_USER'; Other = 'HKEY_LOCAL_MACHINE' })
if ($admin) {
    $scopes += @{ Argument = '/ALLUSERS'; Hive = 'HKEY_LOCAL_MACHINE'; Other = 'HKEY_CURRENT_USER' }
} else {
    Write-Host 'All-users setup requires an elevated test runner.'
}

foreach ($scope in $scopes) {
    $mode = $scope.Argument.TrimStart('/')
    $installed = Join-Path $temp $mode
    $log = Join-Path $temp "$mode.log"
    $argsLine = '{0} /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOCLOSEAPPLICATIONS /DIR="{1}" /LOG="{2}"' -f $scope.Argument, $installed, $log
    $uninstaller = Join-Path $installed 'unins000.exe'
    try {
        $process = Start-Process $setup -ArgumentList $argsLine -WindowStyle Hidden -Wait -PassThru
        if ($process.ExitCode -ne 0) {
            if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 40 }
            throw "$mode setup failed with exit code $($process.ExitCode)."
        }
        Assert-Payload $installed
        Assert-Registration $scope.Hive $capabilities
        Assert-Registration $scope.Other $null
        $command = (Get-Item -LiteralPath "Registry::$($scope.Hive)\$progId\shell\open\command").GetValue('')
        if ((Test-Path -LiteralPath "$installed\portable.ini") -or
            !(Test-Path -LiteralPath $uninstaller) -or
            $command -ne ('"{0}\Chronos-Chapters.exe" "%1"' -f $installed)) {
            throw "$mode setup did not register its executable."
        }
    } finally {
        if (Test-Path -LiteralPath $uninstaller) {
            $process = Start-Process $uninstaller -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -WindowStyle Hidden -Wait -PassThru
            if ($process.ExitCode -ne 0) { throw "$mode uninstall failed." }
        }
    }
    Assert-Registration $scope.Hive $null
    Assert-Registration $scope.Other $null
    Assert-Payload $portable
    Write-Host "$mode installation and uninstall passed."
}
