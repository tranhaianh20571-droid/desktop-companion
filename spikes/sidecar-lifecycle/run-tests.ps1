$ErrorActionPreference = 'Stop'
$dir = Split-Path -Parent $MyInvocation.MyCommand.Path
$exe = Join-Path $dir 'target\debug\sidecar-lifecycle-spike.exe'
$report = Join-Path $dir 'sidecar-report.json'
$resultsPath = Join-Path $dir 'sidecar-results.json'

function Wait-Report([string]$path) {
  for ($i = 0; $i -lt 50; $i++) {
    if (Test-Path -LiteralPath $path) {
      try { return Get-Content -LiteralPath $path -Raw | ConvertFrom-Json } catch { }
    }
    Start-Sleep -Milliseconds 200
  }
  throw "report not written: $path"
}

$results = @()

# 1. Host killed -> job closes -> child killed
Remove-Item -LiteralPath $report -ErrorAction SilentlyContinue
$hostProc = Start-Process -FilePath $exe -ArgumentList @('--mode', 'job', '--report', $report) -PassThru -WindowStyle Hidden
$job = Wait-Report $report
Start-Sleep -Milliseconds 500
$childBefore = [bool](Get-Process -Id $job.child_pid -ErrorAction SilentlyContinue)
Stop-Process -Id $job.host_pid -Force
Start-Sleep -Seconds 2
$childAfter = [bool](Get-Process -Id $job.child_pid -ErrorAction SilentlyContinue)
$results += [pscustomobject]@{
  test = 'kill-on-close'
  host_pid = $job.host_pid
  child_pid = $job.child_pid
  child_before = $childBefore
  child_after = $childAfter
  pass = ($childBefore -and -not $childAfter)
}

# 2. Graceful shutdown via stdin
Remove-Item -LiteralPath $report -ErrorAction SilentlyContinue
$hostProc = Start-Process -FilePath $exe -ArgumentList @('--mode', 'graceful', '--report', $report) -PassThru -WindowStyle Hidden
$null = $hostProc.WaitForExit(15000)
$graceful = Wait-Report $report
$gracefulChildAfter = [bool](Get-Process -Id $graceful.child_pid -ErrorAction SilentlyContinue)
$results += [pscustomobject]@{
  test = 'graceful-shutdown'
  child_pid = $graceful.child_pid
  exit_code = $graceful.exit_code
  child_after = $gracefulChildAfter
  pass = ($graceful.exit_code -eq 0 -and -not $gracefulChildAfter)
}

# 3. Stub crash -> restart attempts
Remove-Item -LiteralPath $report -ErrorAction SilentlyContinue
$hostProc = Start-Process -FilePath $exe -ArgumentList @('--mode', 'restart', '--report', $report) -PassThru -WindowStyle Hidden
$null = $hostProc.WaitForExit(20000)
$restart = Wait-Report $report
$results += [pscustomobject]@{
  test = 'restart-after-crash'
  attempts = @($restart.attempts).Count
  pass = (@($restart.attempts).Count -ge 3)
}

$results | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $resultsPath -Encoding utf8
$results | Format-Table -AutoSize
