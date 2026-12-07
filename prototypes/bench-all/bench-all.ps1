# Runs the SPEC bench for the three UI stacks, one after another, in real windows on this desktop,
# then prints one comparison table. Run from a logged-in Windows session (not over RDP-disconnected).
# Don't touch the mouse or keyboard for about a minute while the windows run.
$ErrorActionPreference = "Continue"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$stamp = Get-Date -Format "yyyyMMdd-HHmm"
$out = Join-Path $root "results-$stamp"
New-Item -ItemType Directory -Force -Path $out | Out-Null
$apps = @(
  @{ name = "gpui";  exe = Join-Path $root "gpui\turing-gpui.exe";   args = @() },
  @{ name = "wgpu";  exe = Join-Path $root "ui-wgpu\ui-wgpu.exe";    args = @() },
  @{ name = "egui";  exe = Join-Path $root "egui\turing-egui.exe";   args = @() }
)
$runs = 3
foreach ($a in $apps) {
  for ($i = 1; $i -le $runs; $i++) {
    $json = Join-Path $out "$($a.name)-$i.json"
    Write-Host "== $($a.name) run $i of $runs"
    $p = Start-Process -FilePath $a.exe -ArgumentList (@("--bench", "`"$json`"") + $a.args) `
         -WorkingDirectory (Split-Path $a.exe) -PassThru
    if (-not $p.WaitForExit(120000)) { Write-Host "   timed out, stopping it"; $p.Kill() }
    $size = (Get-Item $a.exe).Length / 1MB
    if (Test-Path $json) { Write-Host "   ok" } else { Write-Host "   no JSON written" }
  }
}
function Med($xs) { $s = $xs | Sort-Object; if ($s.Count -eq 0) { return $null }; return $s[[int][math]::Floor(($s.Count - 1) / 2)] }
$rows = @()
foreach ($a in $apps) {
  $ds = Get-ChildItem $out -Filter "$($a.name)-*.json" | ForEach-Object { Get-Content $_.FullName -Raw | ConvertFrom-Json }
  if (-not $ds) { $rows += [pscustomobject]@{ stack = $a.name; note = "no result" }; continue }
  $rows += [pscustomobject]@{
    stack          = $a.name
    backend        = $ds[0].backend
    "pan p50 ms"   = [math]::Round((Med ($ds | % { $_.frame_ms.pan_p50 })), 2)
    "pan p99 ms"   = [math]::Round((Med ($ds | % { $_.frame_ms.pan_p99 })), 2)
    "interval p50" = [math]::Round((Med ($ds | % { $_.interval_ms.pan_p50 })), 2)
    "interval p99" = [math]::Round((Med ($ds | % { $_.interval_ms.pan_p99 })), 2)
    "in->frame p50"= [math]::Round((Med ($ds | % { $_.input_to_frame_ms.p50 })), 2)
    "in->frame p99"= [math]::Round((Med ($ds | % { $_.input_to_frame_ms.p99 })), 2)
    "idle MB"      = [math]::Round((Med ($ds | % { $_.idle_rss_mb })), 0)
    "exe MB"       = [math]::Round((Get-Item $a.exe).Length / 1MB, 1)
  }
}
$table = $rows | Format-Table -AutoSize | Out-String -Width 200
Write-Host $table
$table | Set-Content (Join-Path $out "table.txt")
Write-Host "Median of $runs runs each. Results in $out"
Write-Host "Note: wgpu's frame_ms waits for the GPU to finish; gpui and egui stop the clock when present returns (see TRY-ME.md)."
