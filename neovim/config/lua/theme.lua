-- Tokyo Night colors the code. The background, the letters and the accent are the ones of Metal
local metal = require('metal')

-- For when the files of Metal are missing
metal.fallback = { bg = '#1a1b26', panel = '#16161e', raised = '#292e42', line = '#2f3549', ink = '#c0caf5', muted = '#a9b1d6', faint = '#7f87ad', accent = '#ff9e64', light = false, font = 'IBM Plex Mono', text = 100, radius = 16 }

local function apply(p)
  vim.o.background = p.light and 'light' or 'dark'
  require('tokyonight').setup({
    style = 'night',
    light_style = 'day',
    transparent = not vim.g.neovide, -- Neovide has its own transparency
    styles = { floats = vim.g.neovide and 'dark' or 'transparent', sidebars = vim.g.neovide and 'dark' or 'transparent' },
    cache = false, -- It would keep the colors of before
    on_colors = function(c)
      c.bg, c.bg_dark, c.bg_dark1 = p.bg, p.panel, p.panel
      c.bg_float, c.bg_popup, c.bg_sidebar, c.bg_statusline = p.panel, p.panel, p.panel, p.panel
      c.bg_highlight, c.bg_visual, c.bg_search = p.raised, metal.mix(p.bg, p.accent, 0.3), metal.mix(p.bg, p.accent, 0.4)
      c.fg, c.fg_dark, c.fg_float, c.fg_sidebar = p.ink, p.muted, p.ink, p.muted
      c.fg_gutter, c.comment, c.border, c.border_highlight = metal.mix(p.bg, p.faint, 0.6), p.faint, p.line, p.accent
    end,
    on_highlights = function(hl)
      for _, name in ipairs({ 'FloatBorder', 'TelescopeBorder', 'TelescopePromptBorder', 'WhichKeyBorder' }) do
        hl[name] = { fg = p.accent, bg = vim.g.neovide and p.panel or 'NONE' }
      end
      for _, name in ipairs({ 'FloatTitle', 'TelescopePromptTitle', 'CursorLineNr', 'WinSeparator', 'TelescopeMatching', 'NvimTreeFolderIcon', 'NvimTreeRootFolder', 'Directory' }) do
        hl[name] = { fg = p.accent, bold = true }
      end
      hl.Cursor = { fg = p.bg, bg = p.accent }
      hl.PmenuSel = { bg = p.raised, fg = p.accent, bold = true }
    end,
  })
  vim.cmd.colorscheme('tokyonight')
  if vim.g.neovide then
    require('neovide').look(p)
  end
end

metal.now = metal.load()
apply(metal.now or metal.fallback)

metal.watch(function(p)
  apply(p)
  if metal.tmux(p) and vim.fn.executable('tmux') == 1 then
    vim.system({ 'tmux', 'source-file', metal.dotfiles .. '/tmux/metal.conf' }) -- Fails when tmux isn't open, which is fine
  end
end)
