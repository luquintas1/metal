return {
  cmd = require('servers').node('vscode-langservers-extracted/bin/vscode-html-language-server', '--stdio'),
  filetypes = { 'html' },
  root_markers = { 'package.json', '.git' },
  init_options = { provideFormatter = false },

}
