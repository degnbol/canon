# PLAN: `canon` — a source-form canonicalizer

`canon` is a curated, **behaviour-preserving** source-form canonicalizer: it moves
source between equivalent spellings (symbol name↔glyph, smart↔ASCII punctuation,
ASCII↔unicode operators) toward a chosen form, verified safe by each language's
authoritative parser (and renderer where realization matters). It is invoked as an
action/formatter, not configured as rules.

## Status

*Agents: keep this a current-state doc, not a changelog. As you finish a Pending
item, move it to Built as a one-line pointer to its spec and delete the rationale —
the specs and commit history hold the detail.*

Consolidates and **supersedes** four earlier plans (now deleted):
`PLAN-astfix.md`, `PLAN-astfix-latex.md`, `PLAN-typst-punct.md`, and
`astfix-value-less-parents.md`. The `astfix` ast-grep wrapper is replaced entirely
(see [specs/migration.md](specs/migration.md)).

**Built:** the generator (`rules.py` → `symbols-typst.json`), the shared crate (CLI
modes/output, edit-splice, extension dispatch, `--ascii` atomic-fail), the typst
**symbol** sweep (math scope, both directions), typst **punctuation** for dashes and
ellipsis (text scope, both modes), and typst **quotes** for `--pretty`/`--ascii` (verbatim
`SmartQuoter` port in `src/smartquote.rs`, per-paragraph simulation, straighten-where-safe
with a fixpoint decision, `#(sym.quote.*)` respell under `--ascii`), all with tests
including a PDF oracle. The quote pass models rendered context, poisons `#`-call
paragraphs, treats a glyph abutting a `@ref` as unsafe, and (under `--ascii`) respells
every glyph the simulation didn't straighten — full semantics, plus a known narrow gap (an
existing ASCII quote glued to a ref), in [specs/typst.md](specs/typst.md) §Quotes (commits
`0160c77`, `e552afb`). The opt-in **`--fix`** pass (render-*changing*) then corrects the
residue's direction-impossible glyphs and keeps the ambiguous ones literal — spec
[specs/typst.md](specs/typst.md) §Quotes. **Pending:** latex and julia modules (incl.
julia tier-2/3); latex/julia map generation; and the migration (ast-grep removal, nvim
repoint, install/completion).

**Versions — track current.** Built against typst-syntax **0.15.0** (also the test-oracle
CLI); not pinned — bump per typst release. Lockstep constraint: the quote predicate is a
verbatim port of typst's `SmartQuoter`, re-checked against upstream on each bump. Port
source, the re-check procedure, and the typst#7615 rationale: `src/smartquote.rs`.

**Sibling, not part of `canon`:** the Julia `inline↔function` toggle lives in the
nvim config (`PLAN-julia-fndef-toggle.md`) — it is a cursor point-op with no
canonical form, so it fails the sweep model (see Decision log #6).

## Identity & fence

Every conversion `canon` performs satisfies **all three**:

1. **Behaviour-preserving** — rendered output (typst) or program semantics (julia,
   latex) is provably identical before and after; only the *source spelling* changes.
2. **Local-syntactic** — decidable from a node plus its immediate context (and the
   renderer where needed); **no dataflow/scope/name-resolution analysis**.
3. **Notation/form-level** — spelling and local syntactic form, not layout.

This fence is the whole identity. It is what licenses the tool to run
**automatically and safely** — on save, pre-commit, or to deterministically correct
agentic writes. Admitting one conversion that violates it forfeits that property for
the entire tool. `--fix` is the single, explicit opt-in that steps outside the fence
(render-changing quote normalization); gating it keeps default `canon` inside.

The fence also *adjudicates* membership without new judgement (see Decision log):
e.g. julia operators are in (token-equivalent, no scope), julia variable
`α↔alpha` is out (bound identifier → needs scope analysis → LSP rename).

## Non-goals

- **Not ast-grep** — not a generic pattern engine you configure; a curated set of
  correctness-verified conversions invoked by name. (ast-grep the binary is kept,
  independently, for ad-hoc use — see migration spec.)
- **Not a linter** — no diagnostics; it rewrites.
- **Not layout** — typstyle/JuliaFormatter own whitespace and wrapping; `canon`
  never touches layout, so it composes with them rather than fighting them.
- **Not a refactorer** — no renames, no cross-scope edits (that is LSP territory).

## Architecture

One Rust binary, per-language modules dispatched by file extension. A module is a
`(parser, scope, conversion-set)` triple over shared infrastructure (mode-parsing,
edit-splice by descending byte offset, preview/apply/stdin, tests).

| ext | module | engine | conversions |
|-----|--------|--------|-------------|
| `.typ` | typst | `typst-syntax` 0.15.0 + a verbatim port of typst's `SmartQuoter` (the quote predicate; a standalone state machine, not the layout stack) | symbols (math scope) + punctuation (text scope) |
| `.tex` | latex | tree-sitter-latex crate | symbols (math scope) |
| `.jl` | julia | tree-sitter-julia crate | operators (ASCII↔unicode) |

ast-grep is **deleted as an engine**: the greek/symbol transform it performed was a
pure lexicon lookup (≈2300 templated YAML rules — 1164 forward + 1117 reverse, all
the same `kind`+`regex`+`fix` template = a hashmap wearing a parser). The same walk in Rust — "walk nodes in scope, look up text, splice" — does
it with the authoritative parser and no codegen-to-YAML. Details:
[specs/migration.md](specs/migration.md).

## Interaction model

Two orthogonal axes. See [specs/cli.md](specs/cli.md) for the full contract.

**Mode** (what transform) — the modes differ *only* on the semantic-glyph axis:

- `--pretty` **(default)** — semantic glyphs as unicode (α, ≤, ∈), *all*
  typographic punctuation as ASCII. Optimises source for reading/editing.
- `--ascii` — everything ASCII (symbol *names*, ASCII punctuation). For portability.
  **Total ASCII or a precise error — never a partial write** (see cli spec, tiers).

No `--reverse`: these are named *intents*, not directions, and they are not true
inverses.

**Output** (where the result goes) — composes with mode:

- preview (unified diff) **(default)** — human ad-hoc; writes nothing.
- `--stdin-filepath FILE` — read stdin, write stdout (conform formatter, pipes);
  the path is used for language detection only.
- `-w` / `--write` — in place (pre-commit, agentic-write correction).

**`--fix`** (opt-in) — permits render-*changing* normalization for conversions with no
behaviour-preserving form (currently quotes; typst#7615). Off by default. See
[specs/cli.md](specs/cli.md).

## Decision log (resolved — do not re-litigate)

1. **One binary, not per-language binaries.** The shared surface (mode-parsing,
   edit-splice, preview/apply, tests, nvim shim) dwarfs the per-language part.
2. **Rust on authoritative parsers, not ast-grep.** ast-grep cannot do sub-token
   `text` rewriting (verified — punct needs it) and adds a second parser + YAML
   codegen for what is a hashmap lookup. typst punct additionally needs the *typst
   library's* realization layer, which no CST (tree-sitter or `typst-syntax`) exposes.
3. **`--pretty`/`--ascii` intent modes, P2 charset rule.** Unicode-in-source is
   reserved for *semantic* glyphs (symbols/operators); *typographic* punctuation has
   no source-reading benefit and is ASCII in both modes. So the modes differ only in
   symbols. No `--reverse`.
4. **`--ascii` is total-or-error, atomic.** A "portable" file with stray unicode (or
   silently broken logic) defeats the purpose. Tiered token→structural→error; errors
   split **3a NotImplementedYet** (a safe rewrite exists, not built yet — e.g. julia
   broadcast `.∉`, chained-comparison `∉`) vs **3b Irreducible** (no
   output-preserving ASCII form exists — e.g. typst en-then-em `–—`; permanent).
5. **julia operators in, julia variable rename out.** `≤/∈/≠` ↔ `<=/in/!=` are 1:1
   token equivalents (local, no scope) → in. `α↔alpha` is a bound-identifier rename
   (all references + collisions + cross-file scope + ambiguity) → fails the fence →
   LSP (`cclsp`), not `canon`.
6. **inline↔func toggle → nvim-lua, not `canon`.** It has *no deterministic
   canonical form* (overload consistency, intent), so it can't be a sweep; it's a
   cursor point-op that vim.treesitter serves natively (parser + cursor + undo free),
   with no non-editor consumer. See `PLAN-julia-fndef-toggle.md`.
7. **Default mode `--pretty`; default output preview; write is explicit (`-w`).**
   Safe by default; automated consumers pass flags anyway.
8. **latex compile-context assumptions: unicode-math engine, `math-style ≠ literal`,
   amssymb loaded.** Forward `\alpha`→α only compiles under unicode-math + XeTeX/luaLaTeX
   (not pdflatex), and is render-preserving under every `math-style` except `literal`
   (which takes codepoints as-typed, diverging macro from literal). Reverse `--ascii`
   emits de-facto names, some amssymb-only (`\blacksquare`). canon can't detect any of
   these from local syntax, so it assumes them — the standing setup here — and does not
   warn (no-linter non-goal). It ships both directions and replaces the `tex/unicode`
   pandoc workflow. The user-facing greek macros are *not* in `unicode-math-table.tex`
   (it names greek by codepoint-explicit `\mup*`/`\mit*`); they are strip-`mup` + the
   shared confusability deny-list. Reverse names are picked programmatically across
   latex/typst/julia (de-facto, validated; authoritative fallback). See
   [specs/latex.md](specs/latex.md), [specs/generator.md](specs/generator.md).
9. **Deprecation: never *emit* a deprecated name; don't *detect* deprecated input.**
   Forward accepts deprecated input spellings like any other (eval source is
   authoritative — a user who typed `tack.b.double` still gets ⫪; no filter). Reverse
   must never produce a deprecated name — but via the existing `pick`(fewest-dots)/
   `DEMOTE` machinery, not a deprecation detector: fewest-dots already prefers
   `tack.bb` (1 dot) over `tack.b.double` (2); where it wouldn't, add that name to
   `DEMOTE` individually. No dedicated deprecation code. See
   [specs/generator.md](specs/generator.md).
10. **Quotes are the exception to #3's ASCII-punctuation rule.** A quote's ASCII form is
    context-resolved by typst's (unreliable — typst#7615) smartquote, so its
    behaviour-preserving spelling is the glyph (`--pretty`) or `#sym.quote.*` (`--ascii`),
    not `"`/`'`. Clean `"`/`'` only where a ported `SmartQuoter` sim proves it re-renders
    identically. See [specs/typst.md](specs/typst.md).
11. **`--fix` for render-changing quote normalization.** Fixing a mis-directed quote
    *changes* the render, so it lives behind an explicit opt-in flag, never the default —
    keeping plain `canon` safe to run automatically. See [specs/cli.md](specs/cli.md).

## Spec index

- [specs/cli.md](specs/cli.md) — modes, output axis, flags, the `--ascii` tier
  contract, atomic-fail, defaults.
- [specs/generator.md](specs/generator.md) — the symbol-map generator (typst-eval
  introspection; `DENY_FWD`/`pick`/`DEMOTE` opinion tables; map format).
- [specs/typst.md](specs/typst.md) — typst module: symbol sweep + punctuation
  normaliser (safety predicate, breaking cases, PDF oracle).
- [specs/latex.md](specs/latex.md) — latex module: symbol sweep;
  `unicode-math-table.tex` source; retires the pandoc filter.
- [specs/julia.md](specs/julia.md) — julia operator module + the `--ascii` tiers
  (broadcast, comparison chaining); what is excluded and why.
- [specs/migration.md](specs/migration.md) — `astfix`→`canon` inventory, dir layout,
  nvim repoint, testing, build/install.
