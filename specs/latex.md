# spec: latex module

Symbol name↔glyph inside math only — the direct analogue of typst's symbol sweep.
**Retires the pandoc-filter approach** in `config/nvim/tex/unicode/`.

Engine: tree-sitter-latex crate. (No authoritative `latex-syntax` crate exists;
tree-sitter is the pragmatic parser. LaTeX needs *no* punctuation module — source
`--`/quotes don't auto-render to typographic glyphs the way typst's do, so punctuation
is not a concern here.)

## Conversion

- `--pretty`: `\alpha`→α, inside math only.
- `--ascii`: α→`\alpha`.

> **Engine assumption (resolved).** Forward `\alpha`→α is behaviour-preserving *only*
> under a unicode-math + XeTeX/luaLaTeX compile path; under pdflatex the `α` source
> breaks the build, and `canon` cannot detect the engine from local syntax.
> **Decision:** canon assumes the unicode-math path — which is the standing setup here
> (tectonic + XeTeX + unicode-math, `pickers.lua:171-181`) — and ships *both*
> directions, replacing the existing `tex/unicode` bidirectional workflow. No engine
> detection; forward on a pdflatex-only document is the user's responsibility (reverse
> `--ascii` is always safe regardless of engine). Revisit only if a non-unicode-math
> latex document ever needs canon.
- Scope: `command_name` tokens inside `inline_formula` / `displayed_equation` /
  `math_environment` (confirmed node kinds). Preamble and prose `\alpha` untouched.
- Data source + deny-list + reverse policy: `unicode-math-table.tex` via the
  generator — see [generator.md](generator.md).

Surgical by construction: only `command_name` tokens inside math nodes change — no
preamble loss, no whitespace/delimiter changes. This is why whole-buffer is safe
here, unlike the pandoc filter (which discarded the preamble, forcing the old
per-env-selection workflow).

## Removal of the pandoc filter

- `git rm -r config/nvim/tex/unicode/` (two ~4 MB vendored Haskell binaries, `*.sh`,
  README, install.sh). Removes the pandoc dependency and ~8 MB of binaries.
- Drop its entry from any install orchestrator (grep first).
- The refs to repoint are in `ftplugin/tex.lua` (the `<plug>Latex2Unicode`/
  `Unicode2Latex` maps at ~49–60 and `<LocalLeader>u` at 278 — see nvim wiring
  below). (`pickers.lua:171-181` is the *compile-path* comment — unicode-math under
  tectonic/XeTeX — unrelated to the pandoc removal; leave it.)

## nvim wiring (replaces current keymaps)

Current `ftplugin/tex.lua` (~49–66, 278–279): `<LocalLeader>u`/`U` →
`<Plug>Latex2Unicode`/`Unicode2Latex` over the vimtex `a$` selection, plus `]4`+`lu`
register/macros to walk env-by-env. Collapses to:

- `<LocalLeader>u` → canonicalize buffer (names→glyphs) — `require("canon").run()`.
- `<LocalLeader>U` → the reverse (`--ascii` symbols) — `require("canon").run("ascii")`.
- Delete the `<Plug>` maps, register/macro setup, and the `]4`/`<leader>lu` whichkey
  entries tied to per-env navigation.

Whole-buffer fits (unicode is a wholesale "fail-safe" per the old README). If
selective per-env conversion ever matters, that is a treesitter/range editor path,
not `canon` — but it is out of scope.

## Testing

Mirrors typst symbol cases in `cargo test`: `\alpha`→α inside
`$…$`/`\[…\]`/equation envs only; preamble + prose `\alpha` untouched; round-trip +
deny-list asymmetry.
