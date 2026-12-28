-- Only where a package.json asks for Tailwind
return {
  cmd = require('servers').node('@tailwindcss/language-server/bin/tailwindcss-language-server', '--stdio'),
  filetypes = { 'html', 'css', 'scss', 'less', 'typescriptreact', 'javascriptreact', 'typescript', 'javascript', 'php', 'vue', 'svelte' },
  root_dir = function(buf, on_dir)
    local dir = require('servers').package(buf, function(json)
      for _, list in ipairs({ json.dependencies or {}, json.devDependencies or {} }) do
        if list.tailwindcss or list['@tailwindcss/vite'] or list['@tailwindcss/postcss'] then
          return true
        end
      end
    end)
    if dir then
      on_dir(dir)
    end
  end,
  settings = { tailwindCSS = { classAttributes = { 'class', 'className', 'class:list', 'ngClass' }, classFunctions = { 'cn', 'clsx', 'cva', 'cx', 'tw', 'twMerge' }, validate = true } },
}
