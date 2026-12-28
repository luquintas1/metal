# Installs Metal with the Neovim it offers, checks it, changes the config, installs again and removes.
# Downloads some 250 MB. With an installer made with /DTrial it can run on a computer in use.
param([Parameter(Mandatory)][string]$Setup, [string]$Dir = "$env:TEMP\metal-try-neovim")
$ErrorActionPreference = 'Stop'
$config = "$env:LOCALAPPDATA\metal-nvim"; $data = "$env:LOCALAPPDATA\metal-nvim-data"
if ((Test-Path $config) -or (Test-Path $data) -or (Test-Path $Dir)) { throw "There is one here already: $config, $data or $Dir" }
function Check([bool]$ok, [string]$what) { if ($ok) { "ok      $what" } else { throw "FAILED  $what" } }
function Run([string]$exe, [string[]]$with) {
  $p = Start-Process $exe $with -PassThru
  if (-not $p.WaitForExit(900000)) { throw "FAILED  $exe never ended" }
  $p.ExitCode
}
function Ask([string]$lua) {
  Set-Content "$env:TEMP\metal-ask.lua" "local ok, r = pcall(function() $lua end) io.write(tostring(r)) vim.cmd('qa!')"
  $env:NVIM_APPNAME = 'metal-nvim'
  try { (& "$Dir\neovim\nvim\nvim-win64\bin\nvim.exe" --headless -i NONE -c "luafile $("$env:TEMP\metal-ask.lua".Replace('\', '/'))") -join "`n" } finally { Remove-Item Env:NVIM_APPNAME }
}
$common = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER', "/DIR=`"$Dir`""
$own = "$env:LOCALAPPDATA\nvim"; $before = if (Test-Path $own) { (Get-ChildItem $own -Recurse -File -ErrorAction Ignore | Where-Object FullName -NotMatch 'node_modules' | Get-FileHash).Hash -join '' }

Check ((Run $Setup ($common + '/TASKS=""')) -eq 0) 'installs without it'
Check (-not (Test-Path "$Dir\neovim") -and -not (Test-Path $config)) 'and brings nothing of it'
$time = [Diagnostics.Stopwatch]::StartNew()
Check ((Run $Setup ($common + '/TASKS="neovim"' + "/LOG=`"$env:TEMP\metal-try-neovim.log`"")) -eq 0) "installs with it"
"        in $([int]$time.Elapsed.TotalSeconds) s, $([int]((Get-ChildItem $Dir -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)) MB"
Check ((Get-Content "$Dir\neovim\instalar.log" -Tail 1) -eq 'Pronto') 'everything was prepared'
Check ((Ask 'return vim.v.errmsg == "" and #vim.fn.getcompletion("tokyonight", "color") > 0') -eq 'true') 'Neovim opens without errors, with its plugins'
Check ((Ask "return require('tools').dir").Replace('/', '\') -eq "$Dir\neovim") 'it uses its own programs'
Check ((Test-Path "$Dir\neovim\js-debug\js-debug\src\dapDebugServer.js") -and (Test-Path "$Dir\neovim\codelldb\extension\adapter\codelldb.exe")) 'both debuggers are in place'
Check ((Ask "for _, n in ipairs(require('parsers')) do if not vim.treesitter.language.add(n) or not vim.treesitter.query.get(n, 'highlights') then return n end end return 'all'") -eq 'all') 'every language has colors'
Check ((Ask "vim.cmd.edit(vim.fn.tempname() .. '.ts') vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'const a: number = `"b`"' }) vim.wait(40000, function() return #vim.diagnostic.get(0) > 0 end) return #vim.diagnostic.get(0) > 0") -eq 'true') 'TypeScript shows its errors'
$after = if (Test-Path $own) { (Get-ChildItem $own -Recurse -File -ErrorAction Ignore | Where-Object FullName -NotMatch 'node_modules' | Get-FileHash).Hash -join '' }
Check ($before -eq $after) 'the Neovim that was there is the same'

Add-Content "$config\lua\options.lua" '-- mine'
$time.Restart()
Check ((Run $Setup ($common + '/TASKS="neovim"')) -eq 0) 'installs over it'
"        in $([int]$time.Elapsed.TotalSeconds) s"
Check ((Get-Content "$config\lua\options.lua" -Tail 1) -eq '-- mine') 'what was changed in the config stays'
# As metal does it by itself: Neovim is left alone
Remove-Item "$Dir\neovim\instalar.log", "$Dir\neovim\fzf" -Recurse
Check ((Run $Setup ($common + '/REOPEN=1')) -eq 0) 'metal updates itself'
Check (-not (Test-Path "$Dir\neovim\instalar.log") -and -not (Test-Path "$Dir\neovim\fzf") -and (Test-Path "$Dir\neovim\neovide\neovide.exe")) 'and leaves Neovim as it was'
Check ((Run "$Dir\unins000.exe" @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')) -eq 0) 'removes'
for ($i = 0; $i -lt 60 -and (Test-Path "$Dir\neovim"); $i++) { Start-Sleep -Milliseconds 500 }
Check (-not (Test-Path "$Dir\neovim") -and -not (Test-Path "$data\site")) 'the programs are gone'
Check (Test-Path "$config\init.lua") 'the config stays, since it may have been changed'
Remove-Item $config, $data, "$env:TEMP\metal-ask.lua" -Recurse -Force -ErrorAction Ignore # All of it made by this
