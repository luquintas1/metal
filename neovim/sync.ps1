# Brings the Neovim of the dotfiles here, which is what the installer offers.
#   neovim/sync.ps1          copies it
#   neovim/sync.ps1 -Check   only fails if something is different
param([string]$From = "$PSScriptRoot\..\..", [switch]$Check)
$ErrorActionPreference = 'Stop'
$source = (Resolve-Path "$From\nvim").Path; $to = "$PSScriptRoot\config"
function Read-All([string]$dir) {
  $all = @{}
  if (Test-Path $dir) {
    Get-ChildItem $dir -Recurse -File | Where-Object FullName -NotMatch '\\node_modules\\' | ForEach-Object { $all[$_.FullName.Substring($dir.Length + 1)] = [IO.File]::ReadAllText($_.FullName).Replace("`r`n", "`n") }
  }
  $all
}
$new = Read-All $source; $old = Read-All $to
# The author of the config this one began as
$new['LICENSE'] = [IO.File]::ReadAllText("$From\LICENSE").Replace("`r`n", "`n")
$changed = @($new.Keys | Where-Object { $old[$_] -cne $new[$_] }); $gone = @($old.Keys | Where-Object { -not $new.ContainsKey($_) })
if ($Check) {
  if ($changed -or $gone) { throw "Different from the dotfiles: $(($changed + $gone) -join ', '). Run neovim\sync.ps1" }
  return 'The same as the dotfiles'
}
foreach ($f in $changed) { $null = New-Item -ItemType Directory -Force (Split-Path "$to\$f"); [IO.File]::WriteAllText("$to\$f", $new[$f]) }
foreach ($f in $gone) { Remove-Item "$to\$f" }
"$($changed.Count) copied, $($gone.Count) removed"
