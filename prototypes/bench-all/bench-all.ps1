# Runs the SPEC bench for the three UI stacks, one after another, in real windows on this desktop,
# then prints one comparison table. Run from a logged-in Windows session (not over RDP-disconnected).
# Don't touch the mouse or keyboard for about a minute while the windows run.
param([string]$SummarizeOnly = "")
$ErrorActionPreference = "Continue"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$stamp = Get-Date -Format "yyyyMMdd-HHmm"
if ($SummarizeOnly) { $out = $SummarizeOnly } else { $out = Join-Path $root "results-$stamp" }
New-Item -ItemType Directory -Force -Path $out | Out-Null
$apps = @(
  @{ name = "gpui";  exe = Join-Path $root "gpui\turing-gpui.exe";   args = @() },
  @{ name = "wgpu";  exe = Join-Path $root "ui-wgpu\ui-wgpu.exe";    args = @() },
  @{ name = "egui";  exe = Join-Path $root "egui\turing-egui.exe";   args = @() }
)
$runs = 3
if (-not $SummarizeOnly) { foreach ($a in $apps) {
  for ($i = 1; $i -le $runs; $i++) {
    $json = Join-Path $out "$($a.name)-$i.json"
    Write-Host "== $($a.name) run $i of $runs"
    $p = Start-Process -FilePath $a.exe -ArgumentList (@("--bench", "`"$json`"") + $a.args) `
         -WorkingDirectory (Split-Path $a.exe) -PassThru
    if (-not $p.WaitForExit(240000)) { Write-Host "   timed out, stopping it"; $p.Kill() }
    $size = (Get-Item $a.exe).Length / 1MB
    if (Test-Path $json) { Write-Host "   ok" } else { Write-Host "   no JSON written" }
  }
} }
function Med($xs) { $s = @($xs | Where-Object { $_ -ne $null } | Sort-Object); if ($s.Count -eq 0) { return "-" }; return [math]::Round([double]$s[[int][math]::Floor(($s.Count - 1) / 2)], 2) }
$rows = @()
foreach ($a in $apps) {
  $ds = Get-ChildItem $out -Filter "$($a.name)-*.json" | ForEach-Object { Get-Content $_.FullName -Raw | ConvertFrom-Json }
  $ds = @($ds)
  $exeMB = if (Test-Path $a.exe) { [math]::Round((Get-Item $a.exe).Length / 1MB, 1) } else { "-" }
  $rows += [pscustomobject]@{
    stack          = $a.name
    runs           = $ds.Count
    backend        = $(if ($ds.Count) { $ds[0].backend } else { "no result" })
    "pan p50 ms"   = (Med ($ds | % { $_.frame_ms.pan_p50 }))
    "pan p99 ms"   = (Med ($ds | % { $_.frame_ms.pan_p99 }))
    "interval p50" = (Med ($ds | % { $_.interval_ms.pan_p50 }))
    "interval p99" = (Med ($ds | % { $_.interval_ms.pan_p99 }))
    "in->frame p50"= (Med ($ds | % { $_.input_to_frame_ms.p50 }))
    "in->frame p99"= (Med ($ds | % { $_.input_to_frame_ms.p99 }))
    "anim p50"     = (Med ($ds | % { $_.anim.frame_ms_p50 }))
    "anim p99"     = (Med ($ds | % { $_.anim.frame_ms_p99 }))
    "anim dropped" = (Med ($ds | % { $_.anim.dropped }))
    "key->motion"  = (Med ($ds | % { $_.anim.input_to_first_motion_ms_p50 }))
    "idle MB"      = (Med ($ds | % { $_.idle_rss_mb }))
    "exe MB"       = $exeMB
  }
}
$table = $rows | Format-Table -AutoSize | Out-String -Width 260
Write-Host $table
$table | Set-Content (Join-Path $out "table.txt")
Write-Host "Median of $runs runs each. Results in $out"
Write-Host "Note: wgpu's frame_ms waits for the GPU to finish; gpui and egui stop the clock when present returns (see TRY-ME.md)."
