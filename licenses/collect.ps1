# Writes the licenses of everything inside metal.exe in one file, for the installer.
#   licenses/collect.ps1 -Out dist/THIRD-PARTY.txt
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$all = cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc --manifest-path "$root\Cargo.toml" | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'cargo metadata failed' }

# Only what goes in the program, and not what is only used to build it
$nodes = @{}; foreach ($n in $all.resolve.nodes) { $nodes[$n.id] = $n }
$seen = @{}; $next = [Collections.Generic.Queue[string]]::new(); $next.Enqueue($all.resolve.root)
while ($next.Count) {
  $id = $next.Dequeue()
  if ($seen[$id]) { continue }
  $seen[$id] = $true
  foreach ($d in $nodes[$id].deps) { if ($d.dep_kinds.kind -contains $null) { $next.Enqueue($d.pkg) } }
}

$texts = [ordered]@{}; $missing = @()
foreach ($p in $all.packages | Where-Object { $seen[$_.id] -and $_.id -ne $all.resolve.root } | Sort-Object name) {
  $dir = Split-Path $p.manifest_path
  $files = @(Get-ChildItem $dir -File | Where-Object Name -Match '^(LICEN[SC]E|COPYING|NOTICE|UNLICENSE)')
  # Those of a workspace keep it at the top
  for ($up = $dir; -not $files -and $p.source -like 'git+*' -and $up -match '\\checkouts\\[^\\]+\\[^\\]+\\'; ) {
    $up = Split-Path $up
    $files = @(Get-ChildItem $up -File | Where-Object Name -Match '^(LICEN[SC]E|THIRD_PARTY)')
  }
  $name = "$($p.name) $($p.version) ($($p.license)) $($p.repository)"
  if (-not $files) { $missing += $name; continue }
  $text = ($files | ForEach-Object { [IO.File]::ReadAllText($_.FullName).Replace("`r", '').Trim() }) -join "`n`n"
  if (-not $texts.Contains($text)) { $texts[$text] = @() }
  $texts[$text] += $name
}
$line = '=' * 80
$parts = @("Metal is made with the work of many others. These are their licenses.`n")
$parts += "$line`n$([IO.File]::ReadAllText("$PSScriptRoot\fonts.txt").Replace("`r", '').Trim())`n"
foreach ($t in $texts.Keys) { $parts += "$line`n$($texts[$t] -join "`n")`n`n$t`n" }
if ($missing) { $parts += "$line`nThese name their license, and do not bring its text:`n`n$($missing -join "`n")`n" }
$null = New-Item -ItemType Directory -Force (Split-Path $Out)
[IO.File]::WriteAllText((Join-Path (Resolve-Path (Split-Path $Out)) (Split-Path $Out -Leaf)), ($parts -join "`n"))
"$($seen.Count - 1) packages, $($texts.Count) different texts, $($missing.Count) without one"
$missing
