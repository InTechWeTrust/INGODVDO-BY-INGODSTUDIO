# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
# Release INGODVDO: pick the next version from the commits, build the signed installer and publish it as the
# GitHub "Latest" release that installed apps update from. See docs/RELEASE.md.
#
#   .\tools\release.ps1              automatic version (feat -> minor, breaking -> major, else patch)
#   .\tools\release.ps1 -Version 1.2.0
#   .\tools\release.ps1 -NoPublish   build, commit and tag locally; push and publish nothing

param(
    [string]$Version,
    [switch]$NoPublish,
    [string]$KeyPath = (Join-Path $env:USERPROFILE '.tauri\ingodvdo-by-ingodstudio.key'),
    [string]$Repo = 'InTechWeTrust/INGODVDO-BY-INGODSTUDIO'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Invoke-Checked([string]$File, [string[]]$Arguments) {
    & $File @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$File $($Arguments -join ' ') failed with exit code $LASTEXITCODE" }
}

if ((git branch --show-current) -ne 'main') { throw 'Release from the main branch.' }
if (git status --porcelain) { throw 'Commit your changes first; the release needs a clean tree.' }
if (!(Test-Path -LiteralPath $KeyPath)) { throw "Signing key not found: $KeyPath" }

$previous = (git tag --list 'v*' --sort=-v:refname | Select-Object -First 1)
$next = if ($Version) { python -I tools/bump.py set $Version } else { python -I tools/bump.py auto }
if ($LASTEXITCODE -ne 0) { throw 'Could not choose the version.' }
$next = "$next".Trim()
Write-Output "Releasing v$next"

Invoke-Checked python @('-I', 'tools/third_party.py')
Invoke-Checked cargo @('test', '--workspace', '--locked')
Invoke-Checked python @('-B', 'tools/test_release_boundary.py')
Invoke-Checked python @('-B', 'tools/test_prepare_basalt.py')

Invoke-Checked powershell @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'tools/vcredist.ps1')

Push-Location ui
try { Invoke-Checked trunk @('build', '--release') } finally { Pop-Location }

$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content -LiteralPath $KeyPath -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''
try {
    Invoke-Checked cargo @('tauri', 'build', '--', '--locked')
} finally {
    Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
}

$target = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
$installer = Join-Path $target "release\bundle\nsis\INGODVDO_${next}_x64-setup.exe"
if (!(Test-Path -LiteralPath "$installer.sig")) { throw "Signed installer missing: $installer" }

$assets = Join-Path $target "release-assets\v$next"
$notes = Join-Path $assets 'notes.md'
New-Item -ItemType Directory -Force -Path $assets | Out-Null
$range = if ($previous) { "$previous..HEAD" } else { 'HEAD' }
$log = git log $range --no-merges --format='- %s'
$body = "## Ingodvdo-Preview-V$next`n`n$($log -join "`n")`n`nInstall: download INGODVDO_${next}_x64-setup.exe below. Installed apps update themselves.`n"
[IO.File]::WriteAllText($notes, $body, [Text.UTF8Encoding]::new($false))
Invoke-Checked powershell @('-NoProfile', '-File', 'tools/prepare-update.ps1', '-Version', $next, '-Installer', $installer, '-NotesFile', $notes, '-OutDir', $assets, '-Repo', $Repo)

git add -A
if (git status --porcelain) { Invoke-Checked git @('commit', '-m', "release: v$next") }
Invoke-Checked git @('tag', '-a', "v$next", '-m', "Ingodvdo-Preview-V$next")

if ($NoPublish) {
    Write-Output "Built and tagged v$next locally. Nothing was pushed. Assets: $assets"
    return
}

Invoke-Checked git @('push', 'origin', 'main')
Invoke-Checked git @('push', 'origin', "v$next")
# A copy without the version in its name: README links to releases/latest/download/INGODVDO_x64-setup.exe.
$alias = Join-Path $assets 'INGODVDO_x64-setup.exe'
Copy-Item -LiteralPath $installer -Destination $alias -Force
Invoke-Checked gh @('release', 'create', "v$next", '--repo', $Repo, '--title', "Ingodvdo-Preview-V$next",
    '--notes-file', $notes, '--latest', $installer, "$installer.sig", $alias,
    (Join-Path $assets 'latest.json'), (Join-Path $assets 'SHA256SUMS.txt'))

$feed = Invoke-RestMethod "https://github.com/$Repo/releases/latest/download/latest.json"
if ($feed.version -ne $next) { throw "The update feed reports $($feed.version), expected $next" }
Write-Output "Published v$next. The update feed now points at it."
