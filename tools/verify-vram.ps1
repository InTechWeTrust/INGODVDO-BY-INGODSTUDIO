# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

param(
    [Parameter(Mandatory)][string]$TelaExe,
    [Parameter(Mandatory)][string]$ModelRoot,
    [Parameter(Mandatory)][string]$Checkpoint,
    [Parameter(Mandatory)][string]$FFprobe,
    [int]$Device = 0,
    [ValidateSet('none','generate')][string]$Audio = 'none',
    [int]$TimeoutMinutes = 90
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$run = Join-Path $root ('.work\gpu-proof\' + [guid]::NewGuid())
$models = (Resolve-Path -LiteralPath $ModelRoot).Path
if ($models -match '(?i)comfyui') { throw 'Choose a separate Tela model directory.' }
if ([IO.Path]::GetFileName($Checkpoint) -cne $Checkpoint -or !$Checkpoint.EndsWith('.safetensors')) {
    throw 'Checkpoint must be a .safetensors filename inside diffusion_models.'
}
if (!(Test-Path -LiteralPath (Join-Path $models "diffusion_models\$Checkpoint") -PathType Leaf)) {
    throw "Missing $Checkpoint in the specified model directory."
}
New-Item -ItemType Directory -Path $run | Out-Null
$env:TELA_MODELS = $models
$env:COMFYUI_MODELS = 'off'
$env:TELA_CACHE = Join-Path $run 'cache'
$tela = (Resolve-Path -LiteralPath $TelaExe).Path
$probe = (Resolve-Path -LiteralPath $FFprobe).Path
$identity = (& nvidia-smi --id=$Device --query-gpu=uuid,name,driver_version,memory.total --format=csv,noheader,nounits)
if ($LASTEXITCODE -ne 0 -or $identity.Count -ne 1) { throw 'The requested NVIDIA GPU was not found.' }
$uuid, $gpuName, $driver, $totalMemory = ($identity -split ',' | ForEach-Object { $_.Trim() })
if ($uuid -notmatch '^GPU-[a-fA-F0-9-]{36}$') { throw "Unexpected NVIDIA GPU UUID: $uuid." }
$env:CUDA_VISIBLE_DEVICES = $uuid
$env:CUDA_DEVICE_ORDER = 'PCI_BUS_ID'
& $tela doctor --json --device 0 --models $models | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $run 'doctor.json')
if ($LASTEXITCODE -ne 0) { throw "Tela is not ready. See $run\doctor.json." }
$version = (& $tela --version) -join ' '
if ($version -notmatch '\b0\.5\.19\b') { throw "Expected Tela 0.5.19, got $version." }
$caseResults = @()

foreach ($budget in @(8, 12, 16, 24, 32)) {
    $file = Join-Path $run "$budget-GiB.mp4"
    $stderr = Join-Path $run "$budget-GiB.stderr.log"
    $stdout = Join-Path $run "$budget-GiB.stdout.log"
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $command = @(
        'render', '--models', $models, '--device', '0', '--checkpoint', $Checkpoint,
        '--vram-budget', "${budget}gb", '--size', '1280x736', '--frames', '73', '--seed', '73',
        '--audio', $Audio, '--preview', 'off',
        '--prompt', 'Wide fixed shot: a blue paper kite rises over a green meadow in morning light. Soft wind and grass rustle.',
        '-o', $file
    )
    $quoted = ($command | ForEach-Object { '"' + ($_ -replace '"', '\"') + '"' }) -join ' '
    $process = Start-Process -FilePath $tela -ArgumentList $quoted -WorkingDirectory $run `
        -NoNewWindow -PassThru -RedirectStandardError $stderr -RedirectStandardOutput $stdout
    $peak = $null
    $timedOut = $false
    while (!$process.WaitForExit(1000)) {
        if ($watch.Elapsed.TotalMinutes -ge $TimeoutMinutes) {
            & taskkill.exe /PID $process.Id /T /F | Out-Null
            $process.WaitForExit()
            $timedOut = $true
            break
        }
        $usage = & nvidia-smi --id=$uuid --query-gpu=memory.used --format=csv,noheader,nounits
        if ($LASTEXITCODE -eq 0 -and $usage -match '^\s*\d+\s*$') {
            $peak = [math]::Max([int]$peak,[int]$usage)
        }
    }
    $watch.Stop()
    $streams = $null
    if ($process.ExitCode -eq 0 -and (Test-Path -LiteralPath $file -PathType Leaf)) {
        $probeText = & $probe -v error -show_entries 'stream=codec_type,width,height,nb_frames,avg_frame_rate:format=duration' -of json $file
        if ($LASTEXITCODE -eq 0) { $streams = ($probeText -join "`n") | ConvertFrom-Json }
    }
    $video = $streams.streams | Where-Object codec_type -eq 'video' | Select-Object -First 1
    $hasAudio = $null -ne ($streams.streams | Where-Object codec_type -eq 'audio' | Select-Object -First 1)
    $success = !$timedOut -and $null -ne $video -and $video.width -eq 1280 -and $video.height -eq 736 `
        -and $video.nb_frames -eq '73' -and $video.avg_frame_rate -eq '24/1' -and $hasAudio -eq ($Audio -eq 'generate')
    $caseResults += [pscustomobject]@{
        budget_gib = $budget; success = $success; exit_code = $process.ExitCode; timed_out = $timedOut
        engine = $version; gpu_uuid = $uuid; gpu = $gpuName; driver = $driver; device_memory_mib = [int]$totalMemory
        checkpoint = $Checkpoint; audio = $Audio; elapsed_s = [math]::Round($watch.Elapsed.TotalSeconds,2)
        sampled_gpu_total_used_peak_mib = $peak; probe = $streams; artifact = $file
    }
    $caseResults | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath (Join-Path $run 'results.json') -Encoding UTF8
}

$caseResults | Format-Table budget_gib,success,exit_code,elapsed_s,sampled_gpu_total_used_peak_mib
if ($caseResults | Where-Object { !$_.success }) { throw "One or more inference cases failed. See $run." }
