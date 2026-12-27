-- Each project comes back as it was left: the files, the splits and the place in each one
local M = {}
local dir = vim.fs.normalize(vim.fn.stdpath('state')) .. '/sessions/'
vim.o.sessionoptions = 'buffers,curdir,folds,tabpages,winsize'
local current -- The project of this Neovim

local function project(path)
  path = vim.fs.normalize(path or vim.fn.getcwd())
  return vim.fs.normalize(vim.fs.root(path, '.git') or path)
end

local function file(path)
  return dir .. path:lower():gsub('[^%w%-_.]', '%%') .. '.vim'
end

function M.has(path)
  return vim.uv.fs_stat(file(project(path))) ~= nil
end

local function real(buf)
  return vim.bo[buf].buflisted and vim.bo[buf].buftype == '' and vim.api.nvim_buf_get_name(buf) ~= '' and not vim.b[buf].no_session
end

function M.save()
  local path = current or project()
  if path == vim.fs.normalize(vim.env.USERPROFILE or '~') then
    return -- The home folder isn't a project
  end
  local any = false
  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    local name = vim.fs.normalize(vim.api.nvim_buf_get_name(buf))
    any = any or (real(buf) and vim.startswith(name:lower(), path:lower() .. '/'))
  end
  if not any then
    return -- Nothing of the project was opened: what was saved before is worth more
  end
  -- Only files come back: not the tree, the terminals, the diffs
  for _, win in ipairs(vim.api.nvim_list_wins()) do
    if vim.api.nvim_win_is_valid(win) and not real(vim.api.nvim_win_get_buf(win)) then
      pcall(vim.api.nvim_win_close, win, true)
    end
  end
  vim.fn.mkdir(dir, 'p')
  local out = file(path)
  local ok = pcall(vim.cmd, 'mksession! ' .. vim.fn.fnameescape(out .. '.new'))
  if ok then
    vim.uv.fs_rename(out .. '.new', out)
  end
end

function M.load(path)
  path = project(path)
  vim.cmd.cd(vim.fn.fnameescape(path))
  current = path
  local from = file(path)
  if not vim.uv.fs_stat(from) then
    return false
  end
  local ok, why = pcall(vim.cmd, 'silent source ' .. vim.fn.fnameescape(from))
  if not ok then
    vim.notify('Sessão: ' .. tostring(why):match('[^\n]*'), vim.log.levels.WARN)
  end
  -- A file that is gone would come back as an empty one
  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    local name = vim.api.nvim_buf_get_name(buf)
    if real(buf) and not vim.bo[buf].modified and not vim.uv.fs_stat(name) then
      pcall(vim.api.nvim_buf_delete, buf, {})
    end
  end
  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    if real(buf) then
      return true
    end
  end
  return false
end

function M.forget()
  vim.uv.fs_unlink(file(current or project()))
  current = nil
  vim.g.no_session = true
  vim.notify('Este projeto abre vazio da próxima vez')
end

vim.api.nvim_create_autocmd('VimLeavePre', { callback = function()
  if #vim.api.nvim_list_uis() > 0 and not vim.g.no_session and (current or vim.fn.argc() == 0) then
    M.save()
  end
end })
vim.keymap.set('n', '<leader>pr', function()
  if not M.load() then
    vim.notify('Nada guardado deste projeto ainda')
  end
end, { desc = 'Projeto: voltar de onde parou' })
vim.keymap.set('n', '<leader>pf', M.forget, { desc = 'Projeto: esquecer o que estava aberto' })

return M
