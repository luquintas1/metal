# Writes the licenses of what the installer brings of Neovim inside itself: the languages, their colors,
# the font and the config this one began as. The programs come from their own makers, with their own.
#   neovim/licenses.ps1 -Nvim path -Plugin path\nvim-treesitter -Out dist\neovim\LICENCAS.txt
param([Parameter(Mandatory)][string]$Nvim, [Parameter(Mandatory)][string]$Plugin, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$lua = [IO.Path]::GetTempFileName() + '.lua'
Set-Content $lua @'
local all, names, seen = dofile(arg[1] .. '/lua/nvim-treesitter/parsers.lua'), dofile(arg[2]), {}
local function add(name)
  if seen[name] or not all[name] then return end
  seen[name] = true
  local i = all[name].install_info
  if i then print(name .. ' ' .. i.url .. ' ' .. (i.revision or 'HEAD')) end
  for _, other in ipairs(all[name].requires or {}) do add(other) end
end
for _, n in ipairs(names) do add(n) end
'@
$list = & $Nvim -l $lua $Plugin "$PSScriptRoot\config\lua\parsers.lua" 2>&1 | ForEach-Object { "$_".Trim() } | Where-Object { $_ }
Remove-Item $lua
if (-not $list) { throw 'No languages' }
$texts = [ordered]@{}
function Add-Text([string]$name, [string]$text) {
  $text = $text.Replace("`r", '').Trim()
  if (-not $texts.Contains($text)) { $texts[$text] = @() }
  if ($texts[$text] -notcontains $name) { $texts[$text] += $name }
}
Add-Text 'Neovim config, from the dotfiles of Richard van der Oost (https://github.com/vanderoost/dotfiles)' ([IO.File]::ReadAllText("$PSScriptRoot\config\LICENSE"))
Add-Text 'nvim-treesitter: the colors of each language (https://github.com/nvim-treesitter/nvim-treesitter)' ([IO.File]::ReadAllText("$Plugin\LICENSE"))
Add-Text 'IBM Plex Mono (https://github.com/IBM/plex)' ([IO.File]::ReadAllText("$PSScriptRoot\fonts\IBMPlexMono-LICENSE.txt"))
$missing = @()
foreach ($l in $list) {
  $name, $url, $revision = $l -split ' '
  $repo = $url -replace '^https://github\.com/', '' -replace '(\.git|/)$', ''
  $text = $null
  foreach ($file in 'LICENSE', 'LICENSE.md', 'LICENSE.txt', 'LICENCE', 'COPYING', 'license') {
    try { $text = (Invoke-WebRequest "https://raw.githubusercontent.com/$repo/$revision/$file" -UseBasicParsing).Content; break } catch { }
  }
  if ($text) { Add-Text "$repo ($url)" $text } else { $missing += "$name ($url)" }
}
if ($missing) { throw "No license found: $($missing -join ', ')" }
$line = '=' * 80
$parts = foreach ($t in $texts.Keys) { "$line`n$($texts[$t] -join "`n")`n`n$t`n" }
[IO.File]::WriteAllText($Out, "What comes with the Neovim of Metal. These are the licenses.`n`n" + ($parts -join "`n"))
"$($list.Count) languages, $($texts.Count) licenses"
