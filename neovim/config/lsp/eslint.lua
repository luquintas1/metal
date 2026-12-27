-- The ESLint of the project, only where there is a config for it
local flat = { 'eslint.config.js', 'eslint.config.mjs', 'eslint.config.cjs', 'eslint.config.ts', 'eslint.config.mts' }
local old = { '.eslintrc', '.eslintrc.js', '.eslintrc.cjs', '.eslintrc.json', '.eslintrc.yml', '.eslintrc.yaml' }
return {
  cmd = require('servers').node('vscode-langservers-extracted/bin/vscode-eslint-language-server', '--stdio'),
  filetypes = { 'typescript', 'typescriptreact', 'javascript', 'javascriptreact', 'vue', 'svelte' },
  root_dir = function(buf, on_dir)
    local dir = vim.fs.root(buf, { vim.list_extend(vim.deepcopy(flat), old) })
    if dir then
      on_dir(dir)
    end
  end,
  settings = {
    validate = 'on',
    packageManager = nil,
    useESLintClass = false,
    experimental = { useFlatConfig = false },
    codeActionOnSave = { enable = false, mode = 'all' },
    format = false,
    quiet = false,
    onIgnoredFiles = 'off',
    rulesCustomizations = {},
    run = 'onType',
    problems = { shortenToSingleLine = false },
    nodePath = '',
    workingDirectory = { mode = 'auto' },
    codeAction = { disableRuleComment = { enable = true, location = 'separateLine' }, showDocumentation = { enable = true } },
  },
  before_init = function(_, config)
    local root = config.root_dir
    if root then
      config.settings.workspaceFolder = { uri = vim.uri_from_fname(root), name = vim.fs.basename(root) }
    end
  end,
  handlers = {
    ['eslint/openDoc'] = function(_, result)
      if result then
        vim.ui.open(result.url)
      end
      return {}
    end,
    ['eslint/confirmESLintExecution'] = function()
      return 4 -- Approved
    end,
    ['eslint/probeFailed'] = function()
      return {}
    end,
    ['eslint/noLibrary'] = function()
      vim.notify_once('ESLint: o projeto tem config, mas faltam as dependências (npm/pnpm install)', vim.log.levels.WARN)
      return {}
    end,
  },
}
