# Installs, opens, closes and removes metal, and fails if something is not as it should be.
# Not on a computer in use: it opens metal for a moment. -NoOpen only installs and removes.
param([Parameter(Mandatory)][string]$Setup, [string]$Dir = "$env:TEMP\metal-try", [switch]$NoOpen)
$ErrorActionPreference = 'Stop'
function Check([bool]$ok, [string]$what) { if ($ok) { "ok      $what" } else { throw "FAILED  $what" } }
function Run([string]$exe, [string[]]$with) {
  $p = Start-Process $exe $with -PassThru
  if (-not $p.WaitForExit(120000)) { throw "FAILED  $exe never ended" }
  $p.ExitCode
}
$install = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER', '/TASKS=""', "/DIR=`"$Dir`""
Check ((Run $Setup $install) -eq 0) 'installs'
$exe = "$Dir\metal.exe"
Check ((Test-Path $exe) -and (Test-Path "$Dir\THIRD-PARTY.txt") -and (Test-Path "$Dir\LICENSE.txt")) 'the files are there'
Check ((Get-Item $exe).VersionInfo.ProductName -eq 'Metal') 'it says what it is'
Check (-not (Test-Path "$([Environment]::GetFolderPath('Startup'))\Metal.lnk") -or $NoOpen) 'it does not start with Windows without being asked'
if (-not $NoOpen) {
  $mine = { @(Get-Process metal -ErrorAction Ignore | Where-Object Path -eq $exe) }
  Start-Process $exe
  Start-Sleep 12
  Check ((& $mine).Count -eq 2) 'it opens, and so does its guard'
  # Another version over it, while it is open
  Check ((Run $Setup $install) -eq 0) 'installs over the one that is open'
  Check ((& $mine).Count -eq 0) 'the open one was closed'
  Start-Process $exe
  Start-Sleep 5
  $old = (& $mine).Id
  Check ($old.Count -eq 2) 'it opens again'
  # As src/update.rs does it
  Check ((Run $Setup ($install + '/REOPEN=1')) -eq 0) 'updates'
  Start-Sleep 8
  $new = (& $mine).Id
  Check ($new.Count -eq 2 -and -not ($new | Where-Object { $_ -in $old })) 'the new one opened by itself'
}
Check ((Run "$Dir\unins000.exe" @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')) -eq 0) 'removes'
# The uninstaller goes on from a copy of itself
for ($i = 0; $i -lt 40 -and (Test-Path $exe); $i++) { Start-Sleep -Milliseconds 500 }
Check (-not (Test-Path $exe)) 'nothing is left'
if (-not $NoOpen) { Check (-not (& $mine)) 'and it is closed' }
