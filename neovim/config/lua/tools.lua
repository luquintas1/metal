-- Where the programs are: ~/tools, by install.ps1, or the folder of Metal, by its installer.
-- Both have Neovide beside Neovim. They go in the PATH, for when it was opened from the Start menu
local M = {}
local home = vim.fs.normalize(vim.env.USERPROFILE or '~')
M.dir = home .. '/tools'
for dir in vim.fs.parents(vim.fs.normalize(vim.v.progpath)) do
  if vim.uv.fs_stat(dir .. '/neovide') then
    M.dir = dir
    break
  end
end

local has = {}
for part in (vim.env.PATH or ''):gmatch('[^;]+') do
  has[vim.fs.normalize(part):lower()] = true
end
local add = {}
local function look(dir, deep)
  local exe, folders = false, {}
  for name, kind in vim.fs.dir(dir) do
    exe = exe or name:match('%.exe$') ~= nil
    if kind == 'directory' then
      folders[#folders + 1] = name
    end
  end
  if exe then
    if not has[dir:lower()] then
      add[#add + 1] = dir
    end
  elseif deep > 0 then -- An archive may bring its files inside a folder
    for _, name in ipairs(folders) do
      look(dir .. '/' .. name, deep - 1)
    end
  end
end
for _, name in ipairs({ 'bin', 'node', 'ripgrep', 'fd', 'fzf', 'usql', 'chafa' }) do
  look(M.dir .. '/' .. name, 1)
end
-- Only when there is no other git
if vim.uv.fs_stat(M.dir .. '/git/cmd/git.exe') and vim.fn.executable('git') == 0 then
  add[#add + 1] = M.dir .. '/git/cmd'
end
-- The debugger of Rust needs Visual C++, and brings it here
for _, dir in ipairs({ '/codelldb/lldb/bin', '/codelldb/extension/lldb/bin' }) do
  if vim.uv.fs_stat(M.dir .. dir) then
    add[#add + 1] = M.dir .. dir
  end
end
if #add > 0 then
  -- After what the person already has
  vim.env.PATH = (vim.env.PATH or ''):gsub(';+$', '') .. ';' .. table.concat(add, ';'):gsub('/', '\\')
end

return M
