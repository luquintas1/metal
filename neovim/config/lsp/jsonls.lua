return {
  cmd = require('servers').node('vscode-langservers-extracted/bin/vscode-json-language-server', '--stdio'),
  filetypes = { 'json', 'jsonc' },
  root_markers = { 'package.json', '.git' },
  init_options = { provideFormatter = false },

}
