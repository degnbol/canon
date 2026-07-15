# spec: `astfix` → `canon` migration

## Directory layout

- **`config/canon/`** (new) — the Rust crate + generator + completion + install.
  `PLAN.md`, `specs/`, `Cargo.toml`, `src/`, `rules.py` (generator), generated map
  data (checked in), `_canon` (zsh completion), `install.sh`.
- **`config/ast-grep/`** (**kept**) — trimmed to just the ast-grep *binary* install +
  native `_ast-grep` completion regeneration. ast-grep the tool stays installed for
  ad-hoc use; it is no longer a dependency of `canon`. It currently has no config of
  its own to keep (sgconfig was astfix-only); a minimal `customLanguages` config can
  be added later if wanted.

## Artifact fate

| Artifact (in `config/ast-grep/`) | Fate |
|---|---|
| `astfix.zsh` (wrapper) | **Delete** — canon is a native binary; no rule files/sgconfig to locate. |
| `sgconfig.yml` | **Delete** — ast-grep parser registration; canon links parsers directly. |
| `typst.so` symlink | **Delete** (this tool) — canon uses the `typst-syntax` crate. nvim's own `typst.so` for editing is separate, untouched. |
| `rules/typ/*.yml` (2281 rules) | **Delete** — replaced by one generated, embedded map. |
| `rules.py` | **Port → `config/canon/`** — keep opinion tables; switch typst source to `typst eval` introspection (folds in the old value-less-parents plan); emit a map, not YAML. See [generator.md](generator.md). |
| `_astfix` | **Rewrite → `config/canon/_canon`** — interface changed wholesale. |
| `test.sh` | **Replace with `cargo test`** (+ optional thin e2e for the CLI surface). |
| `install.sh` | **Split**: ast-grep binary + `_ast-grep` regen stay in `config/ast-grep/install.sh`; a new `config/canon/install.sh` builds/installs canon + symlinks `_canon`. |

## Build / install (`config/canon/install.sh`)

- Build + install: `cargo install --path .` → `~/.local/bin/canon` (dotfiles
  convention: user-authored tool, symlink-or-install a binary onto PATH).
- Symlink `_canon` into `zsh/completion/fpath/`.
- Run the generator only if the map isn't already checked in (it is → normally a
  no-op; the generator needs the `typst` binary present).
- **No `update.sh` hook.** canon changes come from *us* editing + recompiling, so the
  rebuild is implicit in the edit. `cargo install-update -a` covers published crates
  only anyway; do not add a line for a `--path` install.

## nvim repoint

Currently built (references astfix): `lua/astfix.lua`, `plugin/astfix.lua`,
`ftplugin/typst.lua`, plus the `agentic.nvim` permission entry.

- `lua/astfix.lua` → `lua/canon.lua`: same temp-file dance, shell `canon` instead of
  `astfix`; build argv for mode (`--pretty`/`--ascii`) + `-w`; whole buffer, single
  undo step. (Or use `--stdin-filepath` to avoid the temp file — decide at build.)
- `plugin/astfix.lua` → `plugin/canon.lua`: `:AstFix` → `:Canon` (global command,
  `nargs="?"`, completion over **modes** — `pretty`/`ascii` — not rule names. canon
  has no `--list`/rules; `lua/canon.lua` `complete()` returns the mode list.)
- `ftplugin/typst.lua`: `<leader>tf` → `require("canon").run()`.
- `ftplugin/tex.lua`: add `<LocalLeader>u`/`U` → canon (see [latex.md](latex.md));
  remove the pandoc `<Plug>` maps/macros.
- No astfix permission entry exists in `agentic.nvim` (the astfix maps just shell
  the binary). There *is* an `ast-grep` permission entry (`permissions.json:68`),
  which stays with the kept ast-grep binary. If agents should be able to run `canon`,
  add a `canon` permission entry — but that's a build-time choice, not a repoint.
- The Julia toggle is **separate** — nvim-lua/vim.treesitter, does not shell canon
  (`PLAN-julia-fndef-toggle.md`).

## Hook surfaces (open — decide at build)

The agentic-write correction surface has a known race (a `PostToolUse` hook that
rewrites the file right after `Write`/`Edit` desyncs the agent — its next edit is
anchored to pre-normalised bytes). Options: normalise at `Stop`/end-of-turn,
warn-only at `PostToolUse`, or rely on git pre-commit. Plus git-hook behaviour
(auto-fix + re-stage vs check + reject) and mechanism (plain `.git/hooks`,
pre-commit, or lefthook). Not blocking for the core tool.
