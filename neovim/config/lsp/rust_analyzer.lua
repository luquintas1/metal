return {
  cmd = { 'rust-analyzer' },
  filetypes = { 'rust' },
  -- Cargo.lock first, so every crate of a workspace shares one server
  root_markers = { 'Cargo.lock', 'Cargo.toml', 'rust-project.json', '.git' },
  settings = {
    ['rust-analyzer'] = {
      check = { command = 'clippy' }, -- Clippy lints on save instead of plain cargo check
      cargo = { targetDir = true }, -- Own target dir, so it never blocks your cargo run
      procMacro = { enable = true },
    },
  },
}
