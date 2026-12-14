# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
# Write latest.json (the Tauri update feed) and SHA256SUMS.txt for one signed installer.

param(
    [Parameter(Mandatory=$true)][string]$Version,
    [Parameter(Mandatory=$true)][string]$Installer,
    [Parameter(Mandatory=$true)][string]$NotesFile,
    [Parameter(Mandatory=$true)][string]$OutDir,
    [string]$Repo = 'InTechWeTrust/INGODVDO-BY-INGODSTUDIO'
)

$ErrorActionPreference = 'Stop'
if ($Version -notmatch '^\d+\.\d+\.\d+$') {
    throw 'Use a release version such as 1.2.3.'
}
$binary = Get-Item -LiteralPath $Installer
if ($binary.Name -cne "INGODVDO_${Version}_x64-setup.exe" -or $binary.VersionInfo.ProductVersion -ne $Version) {
    throw 'Installer filename or product version does not match the release.'
}
$signature = (Get-Content -LiteralPath ($binary.FullName + '.sig') -Raw).Trim()
if (!$signature) { throw 'Build the updater-signed NSIS installer first.' }
[void][Convert]::FromBase64String($signature)
$sha = (Get-FileHash -LiteralPath $binary.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
$update = [ordered]@{
    version = $Version
    notes = [IO.File]::ReadAllText((Resolve-Path -LiteralPath $NotesFile).Path)
    pub_date = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = @{
        'windows-x86_64' = @{
            url = "https://github.com/$Repo/releases/download/v${Version}/$($binary.Name)"
            signature = $signature
        }
    }
}
$destination = (New-Item -ItemType Directory -Path $OutDir -Force).FullName
$utf8 = [Text.UTF8Encoding]::new($false)
[IO.File]::WriteAllText((Join-Path $destination 'latest.json'), ($update | ConvertTo-Json -Depth 5), $utf8)
[IO.File]::WriteAllText((Join-Path $destination 'SHA256SUMS.txt'), "$sha  $($binary.Name)`n", $utf8)
Write-Output "Prepared signed v$Version update manifest and SHA-256 in $destination"
