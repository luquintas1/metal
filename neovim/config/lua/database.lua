-- Queries to the database of the project, by usql. The address comes from the project's .env each
-- time and is never kept. What changes data asks first, and a database elsewhere is read-only until then
local M = {}
local chosen = {} -- By project
local result

local function root()
  return vim.b.database_root or vim.fs.normalize(vim.fs.root(0, '.git') or vim.fn.getcwd())
end

local function read(path)
  local out, file = {}, io.open(path, 'r')
  for line in file and file:lines() or function() end do
    local key, value = line:match('^%s*([%w_]+)%s*=%s*(.-)%s*$')
    if key then
      out[key] = value:match('^"(.-)"') or value:match("^'(.-)'") or value:gsub('%s+#.*$', '')
    end
  end
  if file then
    file:close()
  end
  return out
end

local function escape(text)
  return (text:gsub('[^%w%-_.~]', function(c)
    return ('%%%02X'):format(c:byte())
  end))
end

local kinds = { postgres = 'postgres', postgresql = 'postgres', mysql = 'mysql', mariadb = 'mysql', sqlserver = 'sqlserver', mssql = 'sqlserver', sqlsrv = 'sqlserver', pgsql = 'postgres', sqlite = 'sqlite', file = 'sqlite' }
local here = { localhost = true, ['127.0.0.1'] = true, ['::1'] = true, ['host.docker.internal'] = true, [''] = true }

local function connection(name, url)
  local scheme, rest = url:match('^(%a[%w+]*):/?/?(.+)$')
  local kind = scheme and kinds[scheme:lower()]
  if not kind then
    return
  end
  if kind == 'sqlite' then
    return { name = name, kind = kind, url = 'sqlite:' .. rest, host = '', place = rest, isLocal = true }
  end
  local base, query = rest:match('^([^?]*)%??(.*)$')
  local server, db = base:match('^([^/]*)/?(.*)$')
  local host = (server:match('.*@(.*)$') or server):gsub(':%d+$', '')
  local keep = {}
  for part in query:gmatch('[^&]+') do -- The others are of Prisma and the like
    if part:match('^sslmode=') or part:match('^[Tt]rust') or part:match('^encrypt=') then
      keep[#keep + 1] = part
    end
  end
  if kind == 'postgres' and here[host] and not query:match('sslmode=') then
    keep[#keep + 1] = 'sslmode=disable'
  end
  return {
    name = name, kind = kind, host = host, isLocal = here[host] or false, place = host .. '/' .. db,
    url = kind .. '://' .. base .. (#keep > 0 and '?' .. table.concat(keep, '&') or ''),
  }
end

function M.connections(dir)
  local out, seen = {}, {}
  local files = {}
  for _, pattern in ipairs({ '/.env*', '/*/.env*', '/apps/*/.env*', '/packages/*/.env*', '/services/*/.env*' }) do
    for _, f in ipairs(vim.fn.glob(dir .. pattern, true, true)) do
      if not f:match('example') and not f:match('sample') and not f:match('node_modules') then
        files[#files + 1] = vim.fs.normalize(f)
      end
    end
  end
  for _, path in ipairs(files) do
    local env, from = read(path), vim.fs.relpath(dir, path) or path
    local function add(c)
      if c and not seen[c.url] then
        seen[c.url] = true
        c.from = from
        out[#out + 1] = c
      end
    end
    for _, key in ipairs(vim.fn.sort(vim.tbl_keys(env))) do
      if key:match('UR[LI]$') or key:match('DSN$') then
        add(connection(key, env[key]))
      end
    end
    local kind = kinds[(env.DB_CONNECTION or env.DB_DRIVER or ''):lower()]
    if kind and kind ~= 'sqlite' and env.DB_HOST then
      local trust = kind == 'sqlserver' and (env.DB_TRUST_SERVER_CERTIFICATE or ''):lower()
      add(connection('DB_*', ('%s://%s:%s@%s%s/%s%s'):format(kind, escape(env.DB_USERNAME or env.DB_USER or ''), escape(env.DB_PASSWORD or ''), env.DB_HOST,
        env.DB_PORT and env.DB_PORT ~= '' and ':' .. env.DB_PORT or '', env.DB_DATABASE or env.DB_NAME or '',
        (trust == 'true' or trust == '1' or trust == 'yes') and '?TrustServerCertificate=true' or '')))
    end
  end
  return out
end

function M.choose(done)
  local dir = root()
  local list = M.connections(dir)
  if #list == 0 then
    return vim.notify('Nenhum banco nos .env deste projeto', vim.log.levels.WARN)
  end
  vim.ui.select(list, { prompt = 'Banco', format_item = function(c)
    return ('%s  %s  ·  %s (%s)%s'):format(c.isLocal and '\u{f1c0}' or '\u{f0ac}', c.place, c.name, c.from, c.isLocal and '' or '  ·  fora daqui')
  end }, function(c)
    if c then
      chosen[dir] = c
      if done then
        done(c)
      end
    end
  end)
end

local function with(run)
  local c = chosen[root()]
  if c then
    return run(c)
  end
  M.choose(run)
end

-- Only what surely just reads goes without a question
local function reads(sql)
  local text = sql:gsub('%-%-[^\n]*', ' '):gsub('/%*.-%*/', ' '):gsub("'[^']*'", "''"):lower()
  for part in text:gmatch('[^;]+') do
    local first = part:match('^[%s(]*(%a+)')
    if first and not ({ select = 1, show = 1, explain = 1, with = 1, describe = 1, desc = 1, values = 1, table = 1 })[first] then
      return false
    end
    for _, word in ipairs({ 'insert', 'update', 'delete', 'merge', 'drop', 'alter', 'create', 'truncate', 'into', 'exec', 'execute', 'call', 'grant', 'revoke', 'replace' }) do
      if (' ' .. part .. ' '):find('[^%w_."%[]' .. word .. '[^%w_("%]]') then
        return false
      end
    end
  end
  return true
end
M.reads = reads

local function show(lines)
  if not (result and vim.api.nvim_buf_is_valid(result)) then
    result = vim.api.nvim_create_buf(false, true)
    vim.bo[result].filetype = 'dbout'
    vim.keymap.set('n', 'q', '<cmd>close<CR>', { buffer = result })
  end
  vim.bo[result].modifiable = true
  vim.api.nvim_buf_set_lines(result, 0, -1, false, lines)
  vim.bo[result].modifiable = false
  local win = vim.fn.bufwinid(result)
  if win == -1 then
    win = vim.api.nvim_open_win(result, false, { split = 'below', win = 0, height = math.floor(vim.o.lines * 0.4) })
    for name, value in pairs({ wrap = false, number = false, relativenumber = false, signcolumn = 'no', list = false }) do
      vim.api.nvim_set_option_value(name, value, { scope = 'local', win = win })
    end
  end
  vim.api.nvim_win_set_cursor(win, { 1, 0 })
end

local function send(c, script, done)
  local began = vim.uv.hrtime()
  -- By stdin, so that the password isn't in the list of processes
  local input = ('\\connect %s\n\\pset pager off\n\\pset linestyle unicode\n%s\n'):format(c.url, script)
  local ok = pcall(vim.system, { 'usql', '--no-init', '--quiet', '--no-password' }, { stdin = input, text = true, timeout = 60000 }, vim.schedule_wrap(function(r)
    local text = ((r.stdout or '') .. (r.stderr or '')):gsub('\r', ''):gsub(vim.pesc(c.url), c.place)
    done(vim.split((text:gsub('^\n+', ''):gsub('%s+$', '')), '\n'), (vim.uv.hrtime() - began) / 1e9, r)
  end))
  if not ok then
    vim.notify('usql não encontrado: rode o install.ps1', vim.log.levels.WARN)
  end
end
M.send = send

function M.run(sql)
  sql = vim.trim(sql)
  if sql == '' then
    return
  end
  if ('\n' .. sql):find('\n%s*\\') then
    return vim.notify('Comandos com \\ não rodam por aqui, só SQL', vim.log.levels.WARN)
  end
  with(function(c)
    local safe = reads(sql)
    if not safe and vim.fn.confirm(('Isto pode mudar dados em %s%s. Rodar?'):format(c.place, c.isLocal and '' or ' (FORA DAQUI)'), '&Rodar\n&Cancelar', 2) ~= 1 then
      return
    end
    local script = sql:gsub('[;%s]+$', '') .. ';'
    if safe and c.kind == 'postgres' then
      script = 'SET SESSION CHARACTERISTICS AS TRANSACTION READ ONLY;\n' .. script
    end
    show({ c.place, '', 'rodando...' })
    send(c, script, function(lines, time)
      if safe and lines[1] == 'SET' then
        table.remove(lines, 1)
      end
      show(vim.list_extend({ ('%s  ·  %.2f s'):format(c.place, time), '' }, lines))
    end)
  end)
end

-- What is around the cursor, up to the empty lines or the ;
function M.here()
  local lines, at = vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.api.nvim_win_get_cursor(0)[1]
  local from, to = at, at
  while from > 1 and lines[from - 1]:match('%S') and not lines[from - 1]:match(';%s*$') do
    from = from - 1
  end
  while to < #lines and not lines[to]:match(';%s*$') and lines[to + 1]:match('%S') do
    to = to + 1
  end
  M.run(table.concat(vim.list_slice(lines, from, to), '\n'))
end

local queries = {
  postgres = "SELECT table_schema || '.' || table_name FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog', 'information_schema') ORDER BY 1",
  sqlserver = "SELECT table_schema + '.' + table_name FROM information_schema.tables ORDER BY 1",
  mysql = 'SELECT table_name FROM information_schema.tables WHERE table_schema = database() ORDER BY 1',
  sqlite = "SELECT name FROM sqlite_master WHERE type IN ('table', 'view') ORDER BY 1",
}

function M.tables()
  with(function(c)
    send(c, '\\pset format unaligned\n\\pset tuples_only on\n' .. queries[c.kind] .. ';', function(lines, _, r)
      local names = vim.tbl_filter(function(l)
        return l:match('^[%w_$.%-]+$')
      end, lines)
      if #names == 0 then
        return show(vim.list_extend({ c.place, '' }, r.code == 0 and lines[1] == '' and { 'Nenhuma tabela' } or lines))
      end
      vim.ui.select(names, { prompt = 'Tabela' }, function(name)
        if name then
          M.run(c.kind == 'sqlserver' and ('SELECT TOP 100 * FROM %s'):format(name) or ('SELECT * FROM %s LIMIT 100'):format(name))
        end
      end)
    end)
  end)
end

function M.open()
  local dir = vim.fs.normalize(vim.fn.stdpath('data')) .. '/queries/'
  vim.fn.mkdir(dir, 'p')
  vim.cmd.edit(vim.fn.fnameescape(dir .. vim.fs.basename(root()) .. '.sql'))
end

local function map(key, run, desc)
  vim.keymap.set('n', key, run, { desc = desc })
end
map('<leader>bb', function()
  local dir = root()
  M.open()
  vim.b.database_root = dir
end, 'Banco: consultas deste projeto')
map('<leader>bc', function() M.choose() end, 'Banco: escolher a conexão')
map('<leader>bt', M.tables, 'Banco: tabelas')
map('<leader>bq', M.here, 'Banco: rodar a consulta sob o cursor')
vim.keymap.set('x', '<leader>bq', function()
  local lines = vim.fn.getregion(vim.fn.getpos('v'), vim.fn.getpos('.'), { type = vim.fn.mode() })
  vim.api.nvim_feedkeys(vim.keycode('<Esc>'), 'nx', false)
  M.run(table.concat(lines, '\n'))
end, { desc = 'Banco: rodar a seleção' })
vim.api.nvim_create_autocmd('FileType', { pattern = 'sql', callback = function(ev)
  vim.keymap.set('n', '<CR>', M.here, { buffer = ev.buf, desc = 'Rodar esta consulta' })
end })

return M
