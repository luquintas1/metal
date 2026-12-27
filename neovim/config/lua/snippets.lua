-- Type the word, then press Ctrl-J. Tab jumps to the next field.
local snippets = {
  rust = {
    ['main'] = 'fn main() {\n\t$0\n}',
    ['fn'] = 'fn $1($2) {\n\t$0\n}',
    ['derive'] = '#[derive(${1:Debug, Clone})]',
    ['tests'] = '#[cfg(test)]\nmod tests {\n\tuse super::*;\n\n\t#[test]\n\tfn $1() {\n\t\t$0\n\t}\n}',
    ['impl'] = 'impl $1 {\n\t$0\n}',
    ['match'] = 'match $1 {\n\t$2 => $0,\n}',
  },
}

vim.keymap.set('i', '<C-j>', function()
  local col = vim.fn.col('.') - 1
  local word = vim.api.nvim_get_current_line():sub(1, col):match('[%w_]+$')
  local body = word and (snippets[vim.bo.filetype] or {})[word]

  if not body then
    return
  end

  if type(body) == 'function' then
    body = body()
  end

  local line = vim.fn.line('.') - 1
  vim.api.nvim_buf_set_text(0, line, col - #word, line, col, {})
  vim.snippet.expand(body)
end, { desc = 'Abrir o snippet' })
