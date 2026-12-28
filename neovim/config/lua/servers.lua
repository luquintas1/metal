-- The language servers, run by the node that came with them
local M = {}
local tools = require('tools').dir
M.dir = tools .. '/servers/node_modules/'
local own = vim.fn.glob(tools .. '/node/node.exe') .. vim.fn.glob(tools .. '/node/*/node.exe')

function M.node(script, ...)
  return { own ~= '' and vim.fs.normalize(own) or 'node', M.dir .. script, ... }
end

-- The nearest folder up from the file whose package.json passes
function M.package(buf, test)
  local name = vim.api.nvim_buf_get_name(buf)
  for dir in vim.fs.parents(name) do
    local file = io.open(dir .. '/package.json', 'r')
    if file then
      local ok, json = pcall(vim.json.decode, file:read('*a'))
      file:close()
      if ok and type(json) == 'table' and test(json, dir) then
        return dir
      end
    end
  end
end

return M
