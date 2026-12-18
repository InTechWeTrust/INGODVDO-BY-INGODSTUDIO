# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
# Fetch Microsoft's latest Visual C++ Redistributable (x64) for the installer to carry.
# ingodvdo.exe, tela.exe and basalt.exe need MSVCP140.dll and VCRUNTIME140(_1).dll; a PC without the
# redistributable cannot start them. The installer runs it only when the PC has an older one or none.
#
# Writes src-tauri/windows/vcredist/vc_redist.x64.exe and vcredist.nsh (its version, for the check).
# The folder is not in git. A copy younger than 7 days is reused.

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dir = Join-Path $root 'src-tauri\windows\vcredist'
$exe = Join-Path $dir 'vc_redist.x64.exe'
$nsh = Join-Path $dir 'vcredist.nsh'
New-Item -ItemType Directory -Force -Path $dir | Out-Null

$fresh = (Test-Path -LiteralPath $exe) -and (Test-Path -LiteralPath $nsh) -and
    ((Get-Item -LiteralPath $exe).LastWriteTime -gt (Get-Date).AddDays(-7))
if (!$fresh) {
    $part = "$exe.part"
    $urls = @('https://aka.ms/vc14/vc_redist.x64.exe', 'https://aka.ms/vs/17/release/vc_redist.x64.exe')
    $done = $false
    foreach ($url in $urls) {
        try {
            Invoke-WebRequest -Uri $url -OutFile $part -UseBasicParsing
            $done = $true
            break
        } catch {
            Write-Warning "Could not fetch $url : $($_.Exception.Message)"
        }
    }
    if (!$done) { throw 'Could not download the Visual C++ Redistributable.' }
    $sig = Get-AuthenticodeSignature -LiteralPath $part
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') {
        Remove-Item -LiteralPath $part -Force
        throw "vc_redist.x64.exe is not signed by Microsoft: $($sig.Status) $($sig.SignerCertificate.Subject)"
    }
    Move-Item -LiteralPath $part -Destination $exe -Force
}

$sig = Get-AuthenticodeSignature -LiteralPath $exe
if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') {
    throw "vc_redist.x64.exe is not signed by Microsoft: $($sig.Status)"
}
$v = [version](Get-Item -LiteralPath $exe).VersionInfo.FileVersion
if ($v.Major -ne 14) { throw "Unexpected Visual C++ Redistributable version $v" }
$lines = @(
    "; Written by tools/vcredist.ps1. Version of vcredist\vc_redist.x64.exe.",
    "!define VCREDIST_MINOR $($v.Minor)",
    "!define VCREDIST_BLD $($v.Build)"
)
Set-Content -LiteralPath $nsh -Value $lines -Encoding ascii
Write-Output "Visual C++ Redistributable $v ready: $exe"
