# The next version. Without anything it only shows what is in it, and what is still waiting:
#   ./installer/version.ps1
# With how big it is, or a number, it writes the notes and opens the pull request that publishes it
# when it is merged (.github/workflows/build.yml):
#   ./installer/version.ps1 patch|minor|major|1.2.3 [-Local]
# Everything happens in a folder of its own, from the main of GitHub. -Local stops before sending.
param([string]$Next, [switch]$Local)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
# Neither PowerShell stops when one of these fails
function Git { $out = & git.exe -C $script:at @args; if ($LASTEXITCODE) { throw "git $args" }; $out }
function Gh { $out = & gh.exe @args; if ($LASTEXITCODE) { throw "gh $($args[0..1])" }; $out }
function Read-Text([string]$file) { [IO.File]::ReadAllText($file) }
function Write-Text([string]$file, [string]$text) { [IO.File]::WriteAllText($file, $text, [Text.UTF8Encoding]::new($false)) }

$at = $root
Git fetch --quiet --tags origin main
$repo = ((Git remote get-url origin) -replace '^.*github\.com[:/]' -replace '\.git$')
$last = Git describe --tags --abbrev=0 --match 'v*' origin/main
$new = @(Git rev-list "$last..origin/main")
$ask = 'number,title,labels,mergeCommit,isDraft'
# In two steps: Windows PowerShell gives the whole list as one thing
$merged = (Gh pr list -R $repo --state merged --base main --limit 200 --json $ask) -join "`n" | ConvertFrom-Json
$merged = @($merged | Where-Object { $_.mergeCommit.oid -in $new } | Sort-Object number)
$open = (Gh pr list -R $repo --state open --base main --limit 200 --json $ask) -join "`n" | ConvertFrom-Json

if (-not $Next) {
  "Entra na próxima (na main, desde a $last):"
  if ($merged) { $merged | ForEach-Object { "  #$($_.number) $($_.title)" } } else { "  nenhum PR, e $($new.Count) commits" }
  'Esperando (PRs abertos):'
  if ($open) { $open | ForEach-Object { "  #$($_.number) $($_.title)$(if ($_.isDraft) { ' (rascunho)' })" } } else { '  nenhum' }
  return
}

$n = [int[]]($last.TrimStart('v') -split '\.')
$version = switch -Regex ($Next) {
  '^patch$' { "$($n[0]).$($n[1]).$($n[2] + 1)"; break }
  '^minor$' { "$($n[0]).$($n[1] + 1).0"; break }
  '^major$' { "$($n[0] + 1).0.0"; break }
  '^\d+\.\d+\.\d+$' { $Next; break }
  default { throw "patch, minor, major ou um número como 1.2.3, e não '$Next'" }
}
if ([version]$version -le [version]($last.TrimStart('v'))) { throw "A $version não vem depois da $last" }
if (-not $new) { throw "Nada mudou desde a $last" }

$groups = [ordered]@{ 'Novidades' = @(); 'Correções' = @(); 'Por dentro' = @() }
foreach ($pr in $merged) {
  $labels = @($pr.labels.name)
  $where = if ('enhancement' -in $labels) { 'Novidades' } elseif ('bug' -in $labels) { 'Correções' } else { 'Por dentro' }
  $groups[$where] += "- $($pr.title) ([#$($pr.number)](https://github.com/$repo/pull/$($pr.number)))"
}
$changes = @(foreach ($name in $groups.Keys) { if ($groups[$name]) { "### $name`n`n" + ($groups[$name] -join "`n") } }) -join "`n`n"
if (-not $changes) { $changes = 'Escreva aqui o que mudou.' }

$branch = "versao/$version"
$at = Join-Path ([IO.Path]::GetTempPath()) "metal-versao-$version"
& git.exe -C $root worktree add --quiet -b $branch $at origin/main
if ($LASTEXITCODE) { throw "Já existe o branch $branch? Para recomeçar: git branch -D $branch" }
try {
  # Only the first one of each: the version of metal itself
  $cargo = Read-Text "$at\Cargo.toml"
  Write-Text "$at\Cargo.toml" ([regex]'(?m)^version = "[^"]*"').Replace($cargo, "version = `"$version`"", 1)
  $lock = Read-Text "$at\Cargo.lock"
  Write-Text "$at\Cargo.lock" ([regex]'(?m)(^name = "metal"\r?\nversion = )"[^"]*"').Replace($lock, "`${1}`"$version`"", 1)
  $notes = (Read-Text "$at\docs\notas\modelo.md").Replace('{mudancas}', $changes).Replace('{versao}', $version)
  Write-Text "$at\docs\notas\$version.md" $notes
  Git add Cargo.toml Cargo.lock "docs/notas/$version.md"
  if (@(Git diff --cached --name-only).Count -ne 3) { throw 'O número da versão não mudou no Cargo.toml e no Cargo.lock' }
  Git commit --quiet -m "Metal $version"
  $notes
  if ($Local) { "Pronto no branch $branch, sem enviar"; return }
  Git push --quiet -u origin $branch
  $body = "As notas estão em ``docs/notas/$version.md``: revise antes. **O merge deste PR publica a $version.**"
  # By a file: Windows PowerShell loses the quotes of what it gives to other programs
  $file = "$at\..\metal-versao-$version.md"
  Write-Text $file $body
  Gh pr create -R $repo --base main --head $branch --title "Metal $version" --body-file $file
  Remove-Item $file
} finally {
  & git.exe -C $root worktree remove --force $at
}
