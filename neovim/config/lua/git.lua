-- Git beyond Neogit: hunks, side by side, history, conflicts and the pull requests of GitHub
local M = {}
local function map(mode, key, run, desc)
  vim.keymap.set(mode, key, run, { desc = desc })
end

require('diffview').setup({
  enhanced_diff_hl = true,
  view = { merge_tool = { layout = 'diff3_mixed', disable_diagnostics = true } },
  keymaps = { view = { { 'n', 'q', '<cmd>DiffviewClose<CR>', { desc = 'Fechar' } } }, file_panel = { { 'n', 'q', '<cmd>DiffviewClose<CR>', { desc = 'Fechar' } } }, file_history_panel = { { 'n', 'q', '<cmd>DiffviewClose<CR>', { desc = 'Fechar' } } } },
})
map('n', '<leader>gd', '<cmd>DiffviewOpen<CR>', 'Git: diferenças lado a lado e conflitos')
map('n', '<leader>gl', '<cmd>DiffviewFileHistory %<CR>', 'Git: histórico deste arquivo')
map('x', '<leader>gl', ":'<,'>DiffviewFileHistory<CR>", 'Git: histórico destas linhas')
map('n', '<leader>gL', '<cmd>DiffviewFileHistory<CR>', 'Git: histórico do projeto')

-- The pull requests, by the gh that is already signed in
local function gh(args, done)
  vim.system(vim.list_extend({ 'gh' }, args), { text = true, cwd = vim.fn.getcwd(), timeout = 20000 }, vim.schedule_wrap(function(r)
    if r.code ~= 0 then
      return vim.notify('gh: ' .. vim.trim(r.stderr or ''):match('[^\n]*'), vim.log.levels.WARN)
    end
    done(r.stdout)
  end))
end

local function show_diff(pr)
  gh({ 'pr', 'diff', tostring(pr.number) }, function(text)
    vim.cmd.tabnew()
    local buf = vim.api.nvim_get_current_buf()
    vim.api.nvim_buf_set_lines(buf, 0, -1, false, vim.split((text:gsub('\r', '')), '\n'))
    vim.bo[buf].buftype, vim.bo[buf].bufhidden, vim.bo[buf].modifiable, vim.bo[buf].filetype = 'nofile', 'wipe', false, 'diff'
    pcall(vim.api.nvim_buf_set_name, buf, ('PR %d: %s'):format(pr.number, pr.title))
    vim.keymap.set('n', 'q', '<cmd>tabclose<CR>', { buffer = buf })
  end)
end

function M.prs()
  gh({ 'pr', 'list', '--limit', '60', '--json', 'number,title,author,headRefName,isDraft,url,body,reviewDecision' }, function(text)
    local list = vim.json.decode(text, { luanil = { object = true } })
    if #list == 0 then
      return vim.notify('Nenhum PR aberto')
    end
    local actions, state = require('telescope.actions'), require('telescope.actions.state')
    require('telescope.pickers').new({}, {
      prompt_title = 'PRs  ·  Enter diff  ·  Ctrl-O navegador  ·  Ctrl-Y trazer para cá',
      finder = require('telescope.finders').new_table({ results = list, entry_maker = function(pr)
        local mark = pr.isDraft and '\u{f040}' or pr.reviewDecision == 'APPROVED' and '\u{f00c}' or '\u{e728}'
        local line = ('%s  #%d  %s  · %s'):format(mark, pr.number, pr.title, pr.author.login)
        return { value = pr, display = line, ordinal = line .. ' ' .. pr.headRefName }
      end }),
      sorter = require('telescope.config').values.generic_sorter({}),
      previewer = require('telescope.previewers').new_buffer_previewer({ title = 'Descrição', define_preview = function(self, entry)
        local pr = entry.value
        local lines = { '# ' .. pr.title, '', '`' .. pr.headRefName .. '`', '' }
        vim.list_extend(lines, vim.split(((pr.body or ''):gsub('\r', '')), '\n'))
        vim.api.nvim_buf_set_lines(self.state.bufnr, 0, -1, false, lines)
        vim.bo[self.state.bufnr].filetype = 'markdown'
        vim.wo[self.state.winid].wrap = true
      end }),
      attach_mappings = function(prompt, keymap)
        local function with(run)
          return function()
            local entry = state.get_selected_entry()
            actions.close(prompt)
            if entry then
              run(entry.value)
            end
          end
        end
        actions.select_default:replace(with(show_diff))
        keymap({ 'i', 'n' }, '<C-o>', with(function(pr) vim.ui.open(pr.url) end))
        keymap({ 'i', 'n' }, '<C-y>', with(function(pr)
          -- git itself refuses when it would lose something
          gh({ 'pr', 'checkout', tostring(pr.number) }, function()
            vim.cmd.checktime()
            vim.notify('Agora em ' .. pr.headRefName)
          end)
        end))
        return true
      end,
    }):find()
  end)
end
map('n', '<leader>gp', M.prs, 'Git: PRs do GitHub')

return M
