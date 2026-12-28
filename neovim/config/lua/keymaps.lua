vim.g.mapleader = ' '

vim.keymap.set('n', '<C-S>', '<cmd>wall<CR>', { desc = 'Salvar tudo' })
vim.keymap.set('n', '<Esc>', '<cmd>nohlsearch<CR>', { desc = 'Apagar o destaque da busca' })

vim.keymap.set('n', 'J', 'mzJ`z', { desc = 'Juntar com a linha de baixo' })

vim.keymap.set('n', 'c*', '*Ncgn', { desc = 'Trocar a palavra, e . repete na próxima' })

vim.keymap.set('v', 'J', ":m '>+1<CR>gv=gv", { desc = 'Mover as linhas para baixo' })
vim.keymap.set('v', 'K', ":m '<-2<CR>gv=gv", { desc = 'Mover as linhas para cima' })

vim.keymap.set('n', '<leader>m', '<cmd>make<CR>', { desc = 'Rodar o make' })
