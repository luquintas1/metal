-- Only in Neovide, the window of its own for Neovim. The colors come from theme.lua
local M = {}

-- The cursor stretches to where it goes, and leaves dust behind
vim.g.neovide_cursor_animation_length = 0.13
vim.g.neovide_cursor_short_animation_length = 0.04
vim.g.neovide_cursor_trail_size = 0.8
vim.g.neovide_cursor_vfx_mode = 'pixiedust'
vim.g.neovide_cursor_vfx_particle_density = 0.8
vim.g.neovide_cursor_vfx_particle_lifetime = 0.6
vim.g.neovide_cursor_smooth_blink = true
vim.opt.guicursor = 'n-v-c-sm:block-Cursor,i-ci-ve:ver25-Cursor,r-cr-o:hor20-Cursor'

vim.g.neovide_scroll_animation_length = 0.2
vim.g.neovide_position_animation_length = 0.15
vim.g.neovide_refresh_rate = 144
vim.g.neovide_hide_mouse_when_typing = true
vim.g.neovide_remember_window_size = true

for _, side in ipairs({ 'top', 'bottom', 'left', 'right' }) do
  vim.g['neovide_padding_' .. side] = 12
end

-- Glass, over what is inside the window. Windows doesn't let it blur what is behind
vim.g.neovide_opacity = 1 -- Only the background lets light through: the letters and the island stay whole
vim.g.neovide_normal_opacity = 0.9
vim.g.neovide_floating_blur_amount_x = 4.0
vim.g.neovide_floating_blur_amount_y = 4.0
vim.g.neovide_floating_shadow = true
vim.o.winblend = 15
vim.o.pumblend = 15

-- As in the terminal: paste, and the size of the letters
vim.keymap.set({ 'i', 'c' }, '<C-S-v>', '<C-r>+', { desc = 'Colar' })
vim.keymap.set('t', '<C-S-v>', '<C-\\><C-n>"+pi', { desc = 'Colar' })
local function zoom(by)
  return function()
    vim.g.neovide_scale_factor = by == 0 and 1 or math.min(3, math.max(0.5, (vim.g.neovide_scale_factor or 1) + by))
  end
end
vim.keymap.set('n', '<C-=>', zoom(0.1), { desc = 'Letras maiores' })
vim.keymap.set('n', '<C-->', zoom(-0.1), { desc = 'Letras menores' })
vim.keymap.set('n', '<C-0>', zoom(0), { desc = 'Letras no tamanho normal' })

-- Metal can use any font, but code needs letters of the same width
local function font(name)
  for _, word in ipairs({ 'mono', 'code', 'consol', 'courier', 'nerd', 'term' }) do
    if name:lower():find(word, 1, true) then
      return name
    end
  end
  return 'IBM Plex Mono'
end

function M.look(p)
  vim.g.neovide_title_background_color = p.bg
  vim.g.neovide_title_text_color = p.accent
  vim.g.neovide_corner_preference = p.radius == 0 and 'do_not_round' or 'round' -- Only Windows 11
  vim.g.neovide_floating_corner_radius = math.min(p.radius / 40, 0.5)
  -- The Nerd Font has the icons
  vim.o.guifont = ('%s,JetBrainsMono Nerd Font,Symbols Nerd Font Mono:h%.1f'):format(font(p.font), 11 * p.text / 100)
end

return M
