-- Run by the installer, after the programs are in place:
--   nvim -l prepare.lua <folder with the programs>
-- Brings the config, the languages, the servers and the plugins. It can run again: it only does what is missing
local base = vim.fs.normalize(assert(arg[1], 'where?'))
local app = 'metal-nvim' -- Apart from the Neovim the person may already have
local locals = vim.fs.normalize(vim.env.LOCALAPPDATA)
local config, data = locals .. '/' .. app, locals .. '/' .. app .. '-data'
local log = assert(io.open(base .. '/instalar.log', 'w'))
local function say(text)
  log:write(text .. '\n')
  log:flush()
  print(text)
end

local function read(path)
  local file = io.open(path, 'rb')
  if not file then
    return nil
  end
  local text = file:read('*a')
  file:close()
  return text
end
local function write(path, text)
  vim.fn.mkdir(vim.fs.dirname(path), 'p')
  local file = assert(io.open(path, 'wb'))
  file:write(text)
  file:close()
end
local function files(dir)
  local out = {}
  for name, kind in vim.fs.dir(dir, { depth = 20 }) do
    if kind == 'file' then
      out[#out + 1] = name
    end
  end
  table.sort(out)
  return out
end

-- What the person changed stays as it is: the new one goes beside it, as .novo
local function bring_config()
  local list = config .. '/.metal.json'
  local ok, before = pcall(vim.json.decode, read(list) or '{}')
  before = ok and before or {}
  local now = {}
  for _, name in ipairs(files(base .. '/config')) do
    local new, own = read(base .. '/config/' .. name), read(config .. '/' .. name)
    now[name] = vim.fn.sha256(new)
    if name == 'nvim-pack-lock.json' or not own or own == new or vim.fn.sha256(own) == before[name] then
      if own ~= new then
        write(config .. '/' .. name, new)
      end
      vim.uv.fs_unlink(config .. '/' .. name .. '.novo')
    elseif now[name] ~= before[name] then
      write(config .. '/' .. name .. '.novo', new)
      say('Mudado por você, o novo ficou em ' .. name .. '.novo')
    end
  end
  for name, hash in pairs(before) do -- What no longer comes
    local own = not now[name] and read(config .. '/' .. name)
    if own and vim.fn.sha256(own) == hash then
      vim.uv.fs_unlink(config .. '/' .. name)
    end
  end
  write(list, vim.json.encode(now))
end

local function run(cmd, options)
  local r = vim.system(cmd, vim.tbl_extend('force', { text = true, timeout = 600000 }, options or {})):wait()
  log:write((r.stdout or '') .. (r.stderr or '') .. '\n')
  return r.code == 0, r
end

local function bring_servers(tools)
  local lock = read(base .. '/config/servers/package-lock.json')
  local dir, done = tools.dir .. '/servers', tools.dir .. '/servers/.pronto'
  if read(done) == vim.fn.sha256(lock) then
    return
  end
  vim.uv.fs_unlink(done)
  for _, name in ipairs({ 'package.json', 'package-lock.json' }) do
    write(dir .. '/' .. name, read(base .. '/config/servers/' .. name))
  end
  local npm = vim.fn.glob(tools.dir .. '/node/*/node_modules/npm/bin/npm-cli.js')
  assert(npm ~= '', 'Node não está em ' .. tools.dir)
  local node = vim.fs.normalize(npm):gsub('/node_modules/npm/.*', '/node.exe')
  -- No script of a package runs, and the versions are the ones of the lock file
  assert(run({ node, npm, 'ci', '--ignore-scripts', '--no-audit', '--no-fund' }, { cwd = dir }), 'npm ci')
  write(done, vim.fn.sha256(lock))
end

-- The installer opens a .tar.gz only halfway: Windows has a tar for the rest
local function open_debugger(tools)
  local dir = tools.dir .. '/js-debug'
  for _, tar in ipairs(vim.fn.glob(dir .. '/*.tar', true, true)) do
    assert(run({ vim.env.SystemRoot .. '/System32/tar.exe', '-xf', tar, '-C', dir }), 'tar')
    vim.uv.fs_unlink(tar)
  end
  assert(vim.uv.fs_stat(dir .. '/js-debug/src/dapDebugServer.js'), 'O depurador de JavaScript não está em ' .. dir)
end

local function bring_plugins()
  local env = { NVIM_APPNAME = app }
  local ok, r = run({ vim.v.progpath, '--headless', '-i', 'NONE', '-c', 'qa!' }, { env = env })
  local lock = vim.json.decode(read(config .. '/nvim-pack-lock.json'))
  local missing = {}
  for name in pairs(lock.plugins) do
    if not vim.uv.fs_stat(data .. '/site/pack/core/opt/' .. name) then
      missing[#missing + 1] = name
    end
  end
  assert(ok and #missing == 0, 'Plugins: ' .. table.concat(missing, ', ') .. ' ' .. (r.stderr or ''))
  -- Once more, now with everything there: nothing may go wrong
  local check = "lua if vim.v.errmsg ~= '' or not vim.treesitter.language.add('tsx') then io.stderr:write(vim.v.errmsg) vim.cmd('cquit') end"
  assert(run({ vim.v.progpath, '--headless', '-i', 'NONE', '-c', check, '-c', 'qa!' }, { env = env }), 'O Neovim abriu com erro')
end

local steps = {
  { 'Configuração', bring_config },
  { 'Linguagens', function()
    for _, name in ipairs(files(base .. '/site')) do
      write(data .. '/site/' .. name, read(base .. '/site/' .. name))
    end
  end },
  { 'Depurador', function()
    open_debugger(dofile(base .. '/config/lua/tools.lua'))
  end },
  { 'Servidores de linguagem', function()
    bring_servers(dofile(base .. '/config/lua/tools.lua'))
  end },
  { 'Plugins', bring_plugins },
}
local failed = false
for _, step in ipairs(steps) do
  say(step[1] .. '...')
  local ok, why = pcall(step[2])
  if not ok then
    failed = true
    say('FALHOU: ' .. tostring(why))
  end
end
say(failed and 'Incompleto' or 'Pronto')
log:close()
os.exit(failed and 1 or 0)
