# spec: latex module

Symbol name↔glyph inside math only — the direct analogue of typst's symbol sweep.
**Retires the pandoc-filter approach** in `config/nvim/tex/unicode/`.

Engine: tree-sitter-latex crate. (No authoritative `latex-syntax` crate exists;
tree-sitter is the pragmatic parser. LaTeX needs *no* punctuation module — source
`--`/quotes don't auto-render to typographic glyphs the way typst's do, so punctuation
is not a concern here.)

## Conversion

- `--pretty`: `\alpha`→α, `\leq`→≤, inside math only.
- `--ascii`: the reverse (α→`\alpha`, ≤→`\leq`).

Forward emits the **BMP glyph** (α = U+03B1), never the math-alphanumeric mathchar
(U+1D6FC italic block) — the BMP form is readable source and renders identically (see
math-style assumption). Two compile-context assumptions canon cannot decide from local
syntax, both resolved:

> **Engine = unicode-math + XeTeX/luaLaTeX.** Forward `\alpha`→α is behaviour-preserving
> *only* under a unicode-math + XeTeX/luaLaTeX compile path; under pdflatex the `α`
> source breaks the build. canon assumes the unicode-math path — the standing setup here
> (tectonic + XeTeX + unicode-math, `pickers.lua:171-181`) — and ships *both* directions,
> replacing the existing `tex/unicode` bidirectional workflow. No engine detection;
> forward on a pdflatex-only document is the user's responsibility (reverse `--ascii` is
> always safe regardless of engine).

> **`math-style ≠ literal`.** Under `math-style` = `TeX` (default), `ISO`, `french`, or
> `upright`, a macro and its literal BMP glyph co-vary and render **identically**, so
> `\alpha`↔α is behaviour-preserving (verified by pixel-comparison across all four
> styles, for lowercase, uppercase, and every variant greek). The sole exception is
> `math-style=literal`, which disables alphabet remapping so a literal renders upright
> while `\alpha` keeps its italic mathchar. canon assumes not-`literal`; that mode is an
> explicit opt-out of glyph remapping, so a name↔glyph canonicalizer contradicts its
> intent anyway.

> **amssymb loaded.** Reverse (`--ascii`) emits the de-facto command name, and some
> (`\blacksquare`, `\square`) are defined by amssymb, not bare unicode-math (`\lll`,
> `\therefore`, `\varnothing` *are* in bare unicode-math). canon assumes amssymb is
> loaded and validates reverse names against unicode-math + amssymb (see
> [generator.md](generator.md)). It does **not** detect or warn when amssymb is absent —
> same responsibility model as the engine assumption, and consistent with the no-linter
> non-goal; a preamble scan would be fragile (`\RequirePackage`, class-loaded,
> `mathtools`) anyway.

- Scope: `command_name` tokens (forward) and literal math glyphs (reverse) inside
  `inline_formula` / `displayed_equation` / `math_environment`. Preamble and prose
  `\alpha` untouched. Verify these node kinds against the pinned `tree-sitter-latex`
  crate before relying on them.
- Reverse padding: a bare `\alpha` abutting a following identifier char fuses into an
  undefined `\alphax`, so pad it (`αx`→`\alpha x`) — the same neighbour-fusion guard as
  the typst reverse sweep.
- Data source, greek derivation, deny-list, reverse policy: `unicode-math-table.tex` via
  the generator — see [generator.md](generator.md).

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
