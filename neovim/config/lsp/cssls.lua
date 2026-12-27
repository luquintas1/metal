return {
  cmd = require('servers').node('vscode-langservers-extracted/bin/vscode-css-language-server', '--stdio'),
  filetypes = { 'css', 'scss', 'less' },
  root_markers = { 'package.json', '.git' },
  init_options = { provideFormatter = false },
  -- Tailwind has rules of its own, such as @apply and @theme
  settings = { css = { lint = { unknownAtRules = 'ignore' } }, scss = { lint = { unknownAtRules = 'ignore' } }, less = { lint = { unknownAtRules = 'ignore' } } },
}
