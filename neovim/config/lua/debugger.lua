-- Breakpoints and step by step: Rust by codelldb, Node and the browser by the debugger of VS Code
local dap, view = require('dap'), require('dap-view')
local tools = require('tools').dir .. '/'
view.setup({ winbar = { sections = { 'scopes', 'watches', 'breakpoints', 'threads', 'repl', 'console' }, default_section = 'scopes' }, auto_toggle = true })

dap.adapters.codelldb = { type = 'executable', command = tools .. (vim.uv.fs_stat(tools .. 'codelldb/extension') and 'codelldb/extension' or 'codelldb') .. '/adapter/codelldb.exe' }
for _, kind in ipairs({ 'pwa-node', 'pwa-chrome', 'pwa-msedge' }) do
  dap.adapters[kind] = {
    type = 'server', host = '127.0.0.1', port = '${port}',
    executable = { command = require('servers').node('')[1], args = { tools .. (vim.uv.fs_stat(tools .. 'js-debug/js-debug') and 'js-debug/js-debug' or 'js-debug') .. '/src/dapDebugServer.js', '${port}', '127.0.0.1' }, detached = false }, -- Goes away with Neovim
  }
end

-- Builds with Cargo and gives the program to run
local function cargo(args)
  return function()
    return coroutine.create(function(co)
      local cwd = vim.fs.root(0, 'Cargo.toml')
      if not cwd then
        vim.notify('Nenhum Cargo.toml aqui', vim.log.levels.WARN)
        return coroutine.resume(co, dap.ABORT)
      end
      vim.notify('Compilando...')
      vim.system(vim.list_extend({ 'cargo' }, vim.list_extend(vim.deepcopy(args), { '--message-format=json' })), { cwd = cwd, text = true }, vim.schedule_wrap(function(r)
        local found = {}
        for line in (r.stdout or ''):gmatch('[^\n]+') do
          local ok, m = pcall(vim.json.decode, line, { luanil = { object = true } })
          if ok and m.executable then
            found[#found + 1] = m.executable
          end
        end
        if r.code ~= 0 or #found == 0 then
          vim.notify(r.code ~= 0 and 'Não compilou: ' .. ((r.stderr or ''):match('error[^\n]*') or '') or 'Nenhum programa para rodar', vim.log.levels.ERROR)
          return coroutine.resume(co, dap.ABORT)
        end
        if #found == 1 then
          return coroutine.resume(co, found[1])
        end
        vim.ui.select(found, { prompt = 'Programa', format_item = vim.fs.basename }, function(choice)
          coroutine.resume(co, choice or dap.ABORT)
        end)
      end))
    end)
  end
end

dap.configurations.rust = {
  { name = 'Rodar o programa', type = 'codelldb', request = 'launch', sourceLanguages = { 'rust' }, program = cargo({ 'build' }), cwd = '${workspaceFolder}' },
  { name = 'Rodar os testes', type = 'codelldb', request = 'launch', sourceLanguages = { 'rust' }, program = cargo({ 'test', '--no-run' }), cwd = '${workspaceFolder}', args = { '--test-threads=1' } },
}

local skip = { '<node_internals>/**', '**/node_modules/**' }
local function ask(text, default)
  return function()
    local answer = vim.fn.input(text, default)
    return answer ~= '' and answer or dap.ABORT
  end
end
local web = {
  { name = 'Rodar este arquivo no Node', type = 'pwa-node', request = 'launch', program = '${file}', cwd = '${workspaceFolder}', sourceMaps = true, skipFiles = skip },
  { name = 'Rodar os testes deste arquivo (Vitest)', type = 'pwa-node', request = 'launch', skipFiles = skip, console = 'integratedTerminal', args = { 'run', '--no-file-parallelism', '${file}' },
    program = function()
      for dir in vim.fs.parents(vim.api.nvim_buf_get_name(0)) do
        if vim.uv.fs_stat(dir .. '/node_modules/vitest/vitest.mjs') then
          return dir .. '/node_modules/vitest/vitest.mjs'
        end
      end
      vim.notify('Este projeto não tem Vitest', vim.log.levels.WARN)
      return dap.ABORT
    end,
    cwd = function() return vim.fs.root(0, 'package.json') end },
  { name = 'Entrar em um Node aberto com --inspect', type = 'pwa-node', request = 'attach', port = function() return tonumber(vim.fn.input('Porta: ', '9229')) or dap.ABORT end, cwd = '${workspaceFolder}', skipFiles = skip },
  { name = 'Abrir o site no Chrome', type = 'pwa-chrome', request = 'launch', url = ask('Endereço: ', 'http://localhost:5173'), webRoot = '${workspaceFolder}', skipFiles = skip },
}
for _, t in ipairs({ 'typescript', 'typescriptreact', 'javascript', 'javascriptreact' }) do
  dap.configurations[t] = web
end

for name, sign in pairs({ DapBreakpoint = { '●', 'DiagnosticError' }, DapBreakpointCondition = { '◆', 'DiagnosticWarn' }, DapLogPoint = { '◆', 'DiagnosticInfo' }, DapStopped = { '▶', 'DiagnosticOk' }, DapBreakpointRejected = { '○', 'Comment' } }) do
  vim.fn.sign_define(name, { text = sign[1], texthl = sign[2], linehl = name == 'DapStopped' and 'Visual' or '' })
end
local function map(key, run, desc)
  vim.keymap.set('n', key, run, { desc = desc })
end
map('<F5>', dap.continue, 'Depurar: começar ou continuar')
map('<F9>', dap.toggle_breakpoint, 'Depurar: ponto de parada')
map('<F10>', dap.step_over, 'Depurar: próxima linha')
map('<F11>', dap.step_into, 'Depurar: entrar na função')
map('<S-F11>', dap.step_out, 'Depurar: sair da função')
map('<leader>dd', dap.continue, 'Depurar: começar ou continuar')
map('<leader>db', dap.toggle_breakpoint, 'Depurar: ponto de parada')
map('<leader>dB', function() dap.set_breakpoint(vim.fn.input('Só quando: ')) end, 'Depurar: parar só quando...')
map('<leader>dq', function() dap.terminate() end, 'Depurar: encerrar')
map('<leader>dv', '<cmd>DapViewToggle<CR>', 'Depurar: mostrar ou esconder o painel')
map('<leader>dw', '<cmd>DapViewWatch<CR>', 'Depurar: acompanhar esta variável')
