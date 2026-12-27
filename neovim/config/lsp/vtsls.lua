-- TypeScript and JavaScript. The TypeScript of the project is used when it has one
local hints = {
  parameterNames = { enabled = 'literals' },
  functionLikeReturnTypes = { enabled = false },
  variableTypes = { enabled = false },
}
local language = {
  inlayHints = hints,
  updateImportsOnFileMove = { enabled = 'always' },
  tsserver = { maxTsServerMemory = 4096 },
}
return {
  cmd = require('servers').node('@vtsls/language-server/bin/vtsls.js', '--stdio'),
  filetypes = { 'typescript', 'typescriptreact', 'javascript', 'javascriptreact' },
  -- The lock file first, so that every package of a monorepo shares one server
  root_markers = { { 'pnpm-lock.yaml', 'package-lock.json', 'yarn.lock', 'bun.lock' }, 'package.json', '.git' },
  settings = {
    vtsls = { autoUseWorkspaceTsdk = true, experimental = { completion = { enableServerSideFuzzyMatch = true, entriesLimit = 200 } } },
    typescript = language,
    javascript = language,
  },
}
