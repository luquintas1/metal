-- Each name here is a file in the lsp/ folder
vim.lsp.enable({
  'rust_analyzer',
  'vtsls',
  'eslint',
  'tailwindcss',
  'cssls',
  'html',
  'jsonls',
  'intelephense',
})

-- Enable auto-completion when an LSP server attaches to the buffer
vim.api.nvim_create_autocmd('LspAttach', {
  callback = function(ev)
    local client = assert(vim.lsp.get_client_by_id(ev.data.client_id))

    vim.keymap.set('n', 'gd', vim.lsp.buf.definition, { buffer = ev.buf, desc = 'Ir para onde isto é definido' })
    vim.keymap.set('n', '<leader>th', function()
      vim.lsp.inlay_hint.enable(not vim.lsp.inlay_hint.is_enabled({ bufnr = ev.buf }), { bufnr = ev.buf })
    end, { buffer = ev.buf, desc = 'Dicas de tipos no código' })
    if client:supports_method('textDocument/inlayHint') then
      vim.lsp.inlay_hint.enable(true, { bufnr = ev.buf })
    end

    if client:supports_method('textDocument/completion') then
      local provider = assert(client.server_capabilities.completionProvider)
      local chars = provider.triggerCharacters or {}

      for c in ('ABCDEFGHIJKLMNOPQRSTUVWXYZ_abcdefghijklmnopqrstuvwxyz'):gmatch('.') do
        if not vim.list_contains(chars, c) then
          table.insert(chars, c)
        end
      end

      provider.triggerCharacters = chars
      vim.lsp.completion.enable(true, client.id, ev.buf, { autotrigger = true })
    end
  end,
})

-- Run the LSP server's "organize imports" code action synchronously (if it has one)
local function organize_imports(client, bufnr)
  -- Only ask servers that have an organize-imports action
  local provider = client.server_capabilities.codeActionProvider
  local kinds = type(provider) == 'table' and provider.codeActionKinds or {}
  local supported = vim.iter(kinds):any(function(kind)
    return vim.startswith(kind, 'source.organizeImports')
  end)
  if not supported then
    return
  end

  local params = {
    textDocument = vim.lsp.util.make_text_document_params(bufnr),
    range = {
      start = { line = 0, character = 0 },
      ['end'] = { line = vim.api.nvim_buf_line_count(bufnr), character = 0 },
    },
    context = { only = { 'source.organizeImports' }, diagnostics = {} },
  }
  local response = client:request_sync('textDocument/codeAction', params, 1000, bufnr)

  for _, action in ipairs(response and response.result or {}) do
    -- Some servers (like ruff) only send the edit when asked to "resolve" the action
    if not action.edit then
      local resolved = client:request_sync('codeAction/resolve', action, 1000, bufnr)
      action = resolved and resolved.result or action
    end
    if action.edit then
      vim.lsp.util.apply_workspace_edit(action.edit, client.offset_encoding)
    end
  end
end

-- The servers that may change a file on save. The others would rewrite whole files of
-- projects that never asked for it: there, only Prettier does, where the project has it
local formats = { rust_analyzer = true }
vim.keymap.set('n', '<leader>tf', function()
  vim.g.no_format = not vim.g.no_format
  vim.notify(vim.g.no_format and 'Formatar ao salvar: desligado' or 'Formatar ao salvar: ligado')
end, { desc = 'Formatar ao salvar, ou não' })

-- Organize imports + format on save
vim.api.nvim_create_autocmd('BufWritePre', {
  group = vim.api.nvim_create_augroup('my.lsp.format', {}),
  callback = function(ev)
    if vim.g.no_format or require('prettier').format(ev.buf) then
      return
    end
    local function clients(method)
      return vim.tbl_filter(function(client)
        return formats[client.name]
      end, vim.lsp.get_clients({ bufnr = ev.buf, method = method }))
    end

    for _, client in ipairs(clients('textDocument/codeAction')) do
      organize_imports(client, ev.buf)
    end
    if #clients('textDocument/formatting') > 0 then
      vim.lsp.buf.format({ bufnr = ev.buf, timeout_ms = 3000, filter = function(client)
        return formats[client.name]
      end })
    end
  end,
})

-- Diagnostics
vim.diagnostic.config({
  signs = { text = { ERROR = '●', WARN = '●', INFO = '●', HINT = '●' } },
  jump = {
    on_jump = function(_, bufnr) -- Show the diagnostic modal when jumping with ]d / [d
      vim.diagnostic.open_float({ bufnr = bufnr, scope = 'cursor', focus = false })
    end,
  },
})
