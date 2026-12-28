-- Cargo commands, only available in Rust buffers
local function cargo(...)
  local cmd = { 'cargo', ... }
  return function()
    vim.cmd('silent! wall')
    local cwd = vim.fs.root(0, 'Cargo.toml')
    if not cwd then
      return vim.notify('No Cargo.toml found', vim.log.levels.WARN)
    end
    vim.cmd('botright 15new')
    vim.fn.jobstart(cmd, { term = true, cwd = cwd })
    vim.cmd.startinsert()
  end
end

vim.api.nvim_create_autocmd('FileType', {
  pattern = 'rust',
  callback = function(ev)
    local function nmap(l, r, desc)
      vim.keymap.set('n', l, r, { buffer = ev.buf, desc = desc })
    end
    nmap('<leader>rr', cargo('run'), 'Cargo: rodar')
    nmap('<leader>rt', cargo('test'), 'Cargo: testar')
    nmap('<leader>rc', cargo('clippy'), 'Cargo: conferir com o Clippy')
    nmap('<leader>rb', cargo('build'), 'Cargo: compilar')
  end,
})

-- Leave terminal mode with a double Esc
vim.keymap.set('t', '<Esc><Esc>', '<C-\\><C-n>', { desc = 'Sair do modo terminal' })
