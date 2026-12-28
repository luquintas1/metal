# Makes dist\neovim: the config, and the colors of each language already compiled, since who installs
# may not have a compiler. Needs Visual C++ and git.
#   neovim/build.ps1 [-Nvim path] [-TreeSitter path]     without them, brings the ones the installer uses
param([string]$Nvim, [string]$TreeSitter)
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$root = Split-Path $PSScriptRoot; $out = "$root\dist\neovim"
$tmp = Join-Path ([IO.Path]::GetTempPath()) "metal-neovim-$PID"
$null = New-Item -ItemType Directory -Force $tmp
function Get-Tool([string]$url, [string]$sha, [string]$exe) {
  $zip = "$tmp\$(Split-Path $url -Leaf)"
  Invoke-WebRequest $url -OutFile $zip -UseBasicParsing
  if ((Get-FileHash $zip).Hash -ne $sha) { throw "$url is not what it was" }
  Expand-Archive $zip "$zip.d"
  (Get-ChildItem "$zip.d" -Recurse -Filter $exe | Select-Object -First 1).FullName
}
$before = Get-ChildItem Env: | Where-Object Name -in 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'PATH', 'CFLAGS', 'NVIM_APPNAME'
try {
  if (-not $Nvim) {
    # The same as in installer\neovim.iss
    $line = Select-String "$root\installer\neovim.iss" -Pattern '"(https://\S+/nvim-win64\.zip)", "(\w{64})"'
    $Nvim = Get-Tool $line.Matches[0].Groups[1].Value $line.Matches[0].Groups[2].Value 'nvim.exe'
  }
  if (-not $TreeSitter) {
    $TreeSitter = Get-Tool 'https://github.com/tree-sitter/tree-sitter/releases/download/v0.27.3/tree-sitter-cli-windows-x64.zip' 'abe93e6f8c3ba46a35bea7abdb13c214c8c4699c9d38cfed5980c7c29b624081' 'tree-sitter.exe'
  }
  $null = New-Item -ItemType Directory -Force "$tmp\config"
  Copy-Item "$PSScriptRoot\config" "$tmp\config\nvim" -Recurse
  $env:XDG_CONFIG_HOME = "$tmp\config"; $env:XDG_DATA_HOME = "$tmp\data"; $env:XDG_STATE_HOME = "$tmp\state"; $env:XDG_CACHE_HOME = "$tmp\cache"; $env:NVIM_APPNAME = 'nvim'
  $env:PATH = "$(Split-Path $TreeSitter);$env:PATH"
  $env:CFLAGS = '/MT' # So that they work where Visual C++ was never installed
  Set-Content "$tmp\go.lua" @'
local names = require('parsers')
local flags = vim.env.CFLAGS
local function build(list)
  require('nvim-treesitter').install(list, { max_jobs = 4 }):wait(1500000)
end
build(vim.tbl_filter(function(n) return n ~= 'gitcommit' end, names))
vim.env.CFLAGS = flags .. ' /Od' -- The compiler takes 5 minutes to optimize this one, and 3 seconds without it
build({ 'gitcommit' })
for _, n in ipairs(names) do
  if vim.fn.filereadable(vim.fn.stdpath('data') .. '/site/parser/' .. n .. '.so') == 0 then
    io.stderr:write('Missing parser: ' .. n .. '\n')
    vim.cmd('cquit')
  end
end
vim.cmd('qa!')
'@
  $ErrorActionPreference = 'Continue' # What Neovim says goes to stderr, and isn't an error
  & $Nvim --headless -i NONE -c "luafile $("$tmp\go.lua".Replace('\', '/'))" 2>&1 | ForEach-Object { "$_" } | Where-Object { $_ -match 'error|Missing' }
  if ($LASTEXITCODE) { throw 'The languages did not compile' }
  $ErrorActionPreference = 'Stop'
  $site = Get-ChildItem "$tmp\data" -Recurse -Directory -Filter site | Select-Object -First 1
  if (Test-Path $out) { Remove-Item $out -Recurse -Force }
  $null = New-Item -ItemType Directory -Force "$out\site\queries", "$out\site\parser", "$out\site\parser-info"
  Copy-Item "$PSScriptRoot\config" "$out\config" -Recurse
  Copy-Item "$($site.FullName)\parser\*.so" "$out\site\parser"
  Copy-Item "$($site.FullName)\parser-info\*" "$out\site\parser-info"
  # They are links to the plugin
  Get-ChildItem "$($site.FullName)\queries" | ForEach-Object { $null = New-Item -ItemType Directory "$out\site\queries\$($_.Name)"; Copy-Item "$($_.FullName)\*" "$out\site\queries\$($_.Name)" }
  foreach ($so in Get-ChildItem "$out\site\parser") {
    if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($so.FullName)) -match '(?i)vcruntime|ucrtbase|api-ms-win-crt') { throw "$($so.Name) needs Visual C++ installed" }
  }
  & "$PSScriptRoot\licenses.ps1" -Nvim $Nvim -Plugin "$($site.FullName)\pack\core\opt\nvim-treesitter" -Out "$out\LICENCAS.txt"
  "$((Get-ChildItem "$out\site\parser").Count) languages, $([math]::Round((Get-ChildItem $out -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)) MB"
} finally {
  foreach ($n in 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'CFLAGS', 'NVIM_APPNAME') { Remove-Item "Env:$n" -ErrorAction Ignore }
  foreach ($e in $before) { Set-Item "Env:$($e.Name)" $e.Value }
  # The links first, so that nothing is removed through them
  Get-ChildItem $tmp -Recurse -Force -Attributes ReparsePoint -ErrorAction Ignore | ForEach-Object { $_.Delete() }
  Remove-Item $tmp -Recurse -Force -ErrorAction Ignore
}
