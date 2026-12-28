vim.pack.add({
  'https://github.com/stevearc/oil.nvim',
  'https://github.com/nvim-treesitter/nvim-treesitter',
  'https://github.com/folke/tokyonight.nvim',
  'https://github.com/nvim-telescope/telescope.nvim',
  'https://github.com/nvim-lua/plenary.nvim', -- Required for Telescope (for now)
  'https://github.com/lewis6991/gitsigns.nvim',
  'https://github.com/folke/which-key.nvim', -- Shows the available keys while you learn
  'https://github.com/nvim-tree/nvim-tree.lua',
  'https://github.com/nvim-tree/nvim-web-devicons', -- File icons
  'https://github.com/NeogitOrg/neogit',
  { src = 'https://github.com/dlyongemallo/diffview-plus.nvim', name = 'diffview.nvim' }, -- The original stopped in 2024
  'https://github.com/windwp/nvim-autopairs',
  'https://github.com/folke/flash.nvim',
  'https://github.com/MeanderingProgrammer/render-markdown.nvim',
  'https://github.com/mfussenegger/nvim-dap',
  'https://github.com/igorlfs/nvim-dap-view',
  'https://github.com/Wansmer/treesj',
  'https://github.com/abecodes/tabout.nvim',
  'https://github.com/mawkler/modicator.nvim',
  'https://github.com/rachartier/tiny-cmdline.nvim',
  'https://github.com/kevinhwang91/nvim-hlslens',
  'https://github.com/chrisgrieser/nvim-chainsaw',
}, { confirm = false })

-- Oil
require('oil').setup({
  delete_to_trash = true,
  skip_confirm_for_simple_edits = true,
  keymaps = { ['<C-s>'] = false },
})
vim.keymap.set('n', '-', '<cmd>Oil<CR>', { desc = 'Abrir a pasta deste arquivo' })

-- Treesitter (install.ps1 has the list of parsers and compiles them)
vim.api.nvim_create_autocmd('FileType', {
  callback = function()
    pcall(vim.treesitter.start)
  end,
})

-- Colors: the ones of Metal, live
require('theme')

-- Telescope
local builtin = require('telescope.builtin')
vim.keymap.set('n', '<leader><leader>', builtin.buffers, { desc = 'Arquivos abertos' })
vim.keymap.set('n', '<leader>sf', builtin.find_files, { desc = 'Buscar arquivo' })
vim.keymap.set('n', '<leader>sg', builtin.live_grep, { desc = 'Buscar no código' })
vim.keymap.set('n', '<leader>sh', builtin.help_tags, { desc = 'Buscar no manual' })
vim.keymap.set('n', '<leader>sk', builtin.keymaps, { desc = 'Buscar atalho' })
vim.keymap.set('n', '<leader>sd', builtin.diagnostics, { desc = 'Buscar erros' })
vim.keymap.set('n', '<leader>ss', builtin.lsp_document_symbols, { desc = 'Buscar função ou classe neste arquivo' })

-- Gitsigns
local gitsigns = require('gitsigns')
gitsigns.setup({
  on_attach = function(bufnr)
    local function nmap(l, r, desc)
      vim.keymap.set('n', l, r, { buffer = bufnr, desc = desc })
    end

    nmap(
      '<leader>gq',
      gitsigns.setqflist,
      'Git: listar as mudanças deste arquivo'
    )
    nmap('<leader>gQ', function()
      gitsigns.setqflist('all')
    end, 'Git: listar todas as mudanças')
    nmap('<leader>gh', gitsigns.preview_hunk, 'Git: ver a mudança desta linha')
    nmap('<leader>gb', gitsigns.blame_line, 'Git: quem escreveu esta linha')
    nmap('<leader>gs', gitsigns.stage_hunk, 'Git: preparar este trecho, ou desfazer')
    nmap('<leader>gr', gitsigns.reset_hunk, 'Git: descartar este trecho')
    vim.keymap.set('x', '<leader>gs', function()
      gitsigns.stage_hunk({ vim.fn.line('.'), vim.fn.line('v') })
    end, { buffer = bufnr, desc = 'Git: preparar estas linhas' })
    for key, way in pairs({ [']c'] = 'next', ['[c'] = 'prev' }) do
      nmap(key, function()
        if vim.wo.diff then
          vim.cmd.normal({ key, bang = true })
        else
          gitsigns.nav_hunk(way)
        end
      end, way == 'next' and 'Git: próxima mudança' or 'Git: mudança anterior')
    end
  end,
})

-- File tree (Oil stays in charge of opening folders)
require('nvim-tree').setup({
  hijack_netrw = false,
  hijack_directories = { enable = false },
  view = { width = 32 },
  renderer = { group_empty = true },
  filters = { custom = { '^\\.git$', '^target$' } },
})
vim.keymap.set('n', '<leader>e', '<cmd>NvimTreeFindFileToggle<CR>', { desc = 'Árvore de arquivos' })

-- Neogit
require('neogit').setup({ graph_style = 'unicode', integrations = { diffview = true } })
vim.keymap.set('n', '<leader>gg', '<cmd>Neogit<CR>', { desc = 'Git: tela principal (commit, push, branch)' })

-- Autopairs
local npairs = require('nvim-autopairs')
npairs.setup({ map_cr = false }) -- Enter is mapped below
vim.keymap.set('i', '<CR>', function()
  local close_menu = vim.fn.pumvisible() == 1 and npairs.esc('<C-e>') or ''
  return close_menu .. npairs.autopairs_cr()
end, {
  expr = true,
  replace_keycodes = false,
  desc = "Linha nova, com recuo entre chaves",
})

-- Flash: press s, type what you see, then the label
require('flash').setup({ modes = { char = { enabled = false } } })
vim.keymap.set({ 'n', 'x', 'o' }, 's', function()
  require('flash').jump()
end, { desc = 'Pular para o que está na tela' })

-- Markdown as it is meant to be read. The line of the cursor shows what is written
require('render-markdown').setup({
  sign = { enabled = false },
  heading = { width = 'block', min_width = 40, right_pad = 2 },
  code = { width = 'block', min_width = 40, right_pad = 2 },
  pipe_table = { preset = 'round' },
})
vim.keymap.set('n', '<leader>tm', '<cmd>RenderMarkdown toggle<CR>', { desc = 'Markdown formatado ou não' })
vim.api.nvim_create_autocmd('FileType', {
  pattern = 'markdown',
  callback = function()
    vim.opt_local.linebreak = true -- Long lines wrap between words
    vim.opt_local.list = false
  end,
})

-- Which-key
require('which-key').setup({ preset = 'helix', icons = { mappings = false } })
require('which-key').add({
  { '<leader>s', group = 'Buscar' },
  { '<leader>g', group = 'Git' },
  { '<leader>r', group = 'Rust' },
  { '<leader>t', group = 'Ligar e desligar' },
  { '<leader>a', group = 'IA' },
  { '<leader>b', group = 'Banco' },
  { '<leader>d', group = 'Depurar' },
  { '<leader>l', group = 'Logs' },
  { '<leader>p', group = 'Projeto' },
  { '<leader>v', group = 'Ver diagrama' },
})
