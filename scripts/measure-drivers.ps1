<#
.SYNOPSIS
  Measures how the game starts and draws with each rendering driver, on each
  graphics card, cold and warm.

.DESCRIPTION
  Each run is the exported game riding a road of Listenbourg for half a
  minute, then closing by itself. The game adds a line to the file of
  measures (its --measure: how long it took to be there and its route to be
  ready, the longest frame, those long enough to be felt, what a frame takes
  once everything is loaded); this script adds a line of its own under it:
  which run it was, and how long it lasted from its start to its end.

  A cold run empties first what Godot keeps for the game of the shaders it
  has compiled (the shader cache, and Vulkan's pipelines): what a first
  start after an update is like. The warm run that follows is every other
  start.

  Nothing of the game's settings is touched: the driver and the card are
  named on its command line.

.PARAMETER Game
  The game. Without it: rustine.exe beside this script, else in the current
  folder.

.PARAMETER Out
  The file the measures are added to. Without it: measures.txt in the
  current folder.

.PARAMETER Route
  The route to ride, by its name: one the game makes itself, by default.

.PARAMETER Cards
  The graphics cards to measure on, each by its place in the driver's list
  (Godot's --gpu-index). The game's line says which card drew.

.PARAMETER Drivers
  The rendering drivers to measure.

.PARAMETER DriverCaches
  A cold run also empties the graphics drivers' own caches of shaders
  (Direct3D's, NVIDIA's, AMD's). Every program that draws then builds its
  own again at its next start: only where that is wanted.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File measure-drivers.ps1 -Game C:\Games\Rustine\rustine.exe
#>
param(
    [string]$Game,
    [string]$Out = (Join-Path (Get-Location) 'measures.txt'),
    [string]$Route = 'col-du-firn-1',
    [int[]]$Cards = @(0, 1),
    [string[]]$Drivers = @('vulkan', 'd3d12'),
    [switch]$DriverCaches
)

$ErrorActionPreference = 'Stop'

if (-not $Game) {
    $beside = Join-Path $PSScriptRoot 'rustine.exe'
    if (Test-Path $beside) {
        $Game = $beside
    } else {
        $Game = Join-Path (Get-Location) 'rustine.exe'
    }
}
if (-not (Test-Path $Game)) {
    throw "No game at ${Game}: say where it is with -Game."
}
$Game = (Resolve-Path $Game).Path

# What Godot keeps for the game: the shaders it compiled, Vulkan's pipelines.
$godot = Join-Path $env:APPDATA 'Godot\app_userdata\Rustine'
$caches = @(
    (Join-Path $godot 'shader_cache'),
    (Join-Path $godot 'vulkan')
)
if ($DriverCaches) {
    $caches += @(
        (Join-Path $env:LOCALAPPDATA 'D3DSCache'),
        (Join-Path $env:LOCALAPPDATA 'NVIDIA\DXCache'),
        (Join-Path $env:LOCALAPPDATA 'NVIDIA\GLCache'),
        (Join-Path $env:LOCALAPPDATA 'AMD\DxCache'),
        (Join-Path $env:LOCALAPPDATA 'AMD\DxcCache'),
        (Join-Path $env:LOCALAPPDATA 'AMD\VkCache')
    )
}

# The picture a run saves before it closes is not kept.
$picture = Join-Path $env:TEMP 'rustine-measure.png'

foreach ($driver in $Drivers) {
    foreach ($card in $Cards) {
        foreach ($pass in @('cold', 'warm')) {
            if ($pass -eq 'cold') {
                foreach ($cache in $caches) {
                    if (Test-Path $cache) {
                        Get-ChildItem -Path $cache -Force |
                            Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
                    }
                }
            }
            Write-Host "${driver}, card ${card}, ${pass}..."
            $options = "--rendering-driver $driver --gpu-index $card " +
                '--demo --no-bluetooth --no-update --size 1920x1080 ' +
                "--route `"$Route`" --at 6.8 --hour 10 --hold-hour --weather fine " +
                "--screenshot `"$picture`" --screenshot-after 20 --measure `"$Out`""
            $took = Measure-Command {
                Start-Process -FilePath $Game -ArgumentList $options -Wait
            }
            $line = '^ {0}, card {1}, {2}: {3:N1} s from its start to its end' -f `
                $driver, $card, $pass, $took.TotalSeconds
            Add-Content -Path $Out -Value $line
        }
    }
}
Remove-Item -Force -ErrorAction SilentlyContinue $picture
Write-Host "Done: the measures are in $Out"
