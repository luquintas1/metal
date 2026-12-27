-- Prettier on save, only in the projects that already use it, with their version and their config
local M = {}
local types = {}
for _, t in ipairs({ 'typescript', 'typescriptreact', 'javascript', 'javascriptreact', 'json', 'jsonc', 'css', 'scss', 'less', 'html', 'markdown', 'yaml', 'graphql', 'vue' }) do
  types[t] = true
end
local configs = {
  '.prettierrc', '.prettierrc.json', '.prettierrc.yml', '.prettierrc.yaml', '.prettierrc.json5', '.prettierrc.toml',
  '.prettierrc.js', '.prettierrc.cjs', '.prettierrc.mjs', '.prettierrc.ts', 'prettier.config.js', 'prettier.config.cjs', 'prettier.config.mjs', 'prettier.config.ts',
}

-- The program and the folder it runs in, where .prettierignore is
function M.find(buf)
  if not types[vim.bo[buf].filetype] or vim.bo[buf].buftype ~= '' then
    return
  end
  local root = vim.fs.root(buf, { configs }) or require('servers').package(buf, function(json)
    return json.prettier or (json.devDependencies or {}).prettier or (json.dependencies or {}).prettier
  end)
  for _, dir in ipairs(root and vim.list_extend({ root }, vim.iter(vim.fs.parents(root)):totable()) or {}) do
    for _, script in ipairs({ '/node_modules/prettier/bin/prettier.cjs', '/node_modules/prettier/bin-prettier.js' }) do
      if vim.uv.fs_stat(dir .. script) then
        return dir .. script, root
      end
    end
  end
end

function M.format(buf)
  local script, root = M.find(buf)
  if not script then
    return false
  end
  local before = table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), '\n') .. '\n'
  local cmd = { 'node', script, '--stdin-filepath', vim.api.nvim_buf_get_name(buf) }
  local ok, r = pcall(function()
    return vim.system(cmd, { stdin = before, cwd = root }):wait(5000)
  end)
  if not ok or r.code ~= 0 then
    local why = ok and vim.trim(r.stderr or ''):match('[^\n]*') or tostring(r)
    vim.notify('Prettier: ' .. (why ~= '' and why or 'demorou demais'), vim.log.levels.WARN)
    return true
  end
  local after = r.stdout:gsub('\r\n', '\n')
  if after == before or after == '' then
    return true
  end
  -- Only the lines that change, from the last to the first, so that the cursor and the marks stay
  local new = vim.split(after:gsub('\n$', ''), '\n')
  local hunks = vim.text.diff(before, after, { result_type = 'indices', linematch = 60 })
  for i = #hunks, 1, -1 do
    local a, n, b, m = unpack(hunks[i])
    local from = n == 0 and a or a - 1
    vim.api.nvim_buf_set_lines(buf, from, from + n, false, vim.list_slice(new, b, b + m - 1))
  end
  return true
end

return M
