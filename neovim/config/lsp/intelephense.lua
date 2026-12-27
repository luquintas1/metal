-- PHP
return {
  cmd = require('servers').node('intelephense/lib/intelephense.js', '--stdio'),
  filetypes = { 'php' },
  root_markers = { 'composer.json', '.git' },
  init_options = { storagePath = vim.fs.normalize(vim.fn.stdpath('cache')) .. '/intelephense' },
  settings = {
    intelephense = {
      telemetry = { enabled = false },
      format = { enable = false }, -- An old file would come out all changed
      files = { maxSize = 2000000, associations = { '*.php', '*.phtml' } },
    },
  },
}
