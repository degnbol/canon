# spec: symbol-map generator

Generates the per-language symbol maps `canon` embeds. **Manual regen**, output
checked in. Ported from the old `rules.py`: keep its opinion tables and (for typst)
switch the data source to authoritative introspection; **replace YAML emission with a
single map**.

## Principle

Glyph data is *mechanical* and each language has an authoritative source — derive it,
don't hand-maintain it. The only hand-maintained content is two **editorial
opinions** (typst): visual-confusability and reverse canonical-name choice.

## Output & embedding

- Emit a **checked-in data file** (JSON) per language; the binary embeds it via
  `include_str!` (or a generated `.rs`).
- **Not** a `build.rs` that shells out to `typst` — that would make `typst` a hard
  dependency of every `cargo build`. Generation is a separate, deliberate step whose
  output is committed (as `rules/*.yml` were).
- Generator stays **Python** for now (least churn; reuses existing logic). A Rust
  `xtask` is a someday one-language nicety, not now.

## typst data source (two `typst eval` introspections — verified against typst 0.15.0, 2026-07-15)

Replaces the codex-text fetch + `parse()` + `decode()` entirely. `dictionary(sym)`
has **299 entries, of which 2 are modules** (`control`, `gender`), not symbols. Both
calls **must** `filter(p => type(p.at(1)) == symbol)` first — otherwise the Defaults
call *aborts* (`str()` on a module is a hard error) and the Variants call emits junk
(`("control", "<module control>")`).

- **Variants:**
  `dictionary(sym).pairs().filter(p => type(p.at(1))==symbol).map(p => (p.at(0), repr(p.at(1))))`
  → a `repr` per name in one of **three** shapes the parser must all handle:
  - single glyph — `symbol("α")` (alpha)
  - tuples only — `symbol(("op","⋅"), ("basic","."), …)` (dot)
  - **bare default + tuples** — `symbol("∧", ("big","⋀"), …)` (and, xor, Omega, …):
    a leading bare glyph *then* modifier tuples. This is the common case; a
    parser written for "single-glyph OR all-tuples" mishandles it.

  Parse into `name`/`name.modifier` → glyph.
- **Defaults:** the same filtered pairs with `str(p.at(1))` → the bare/default glyph
  per name. Needed because the default is **not** the first repr entry (`dots` reprs
  `h.c` first but defaults to `h`) and is not text-reconstructable. (No symbol in
  0.15.0 has an empty default — the old "chess `king`" example does not exist in
  `sym`. Keep an empty-string ⇒ no-bare-rule guard only as defensive, not for any
  known case.)
- **Residual decode:** `repr` escapes combining marks *and variation selectors* as
  `\u{XXXX}`: `dot.triple`→`\u{20db}` (combining mark — decode and keep) but
  `zero`→`0\u{fe0e}` (variation selector U+FE00–FE0F). The old `decode()`
  deliberately **dropped** VS so reverse rules match a bare glyph node; a naive
  `\u{}`→`chr` decoder would instead *embed* them (forward `zero`→`0␣VS`), diverging
  from the old output and breaking reverse matching. So decode `\u{}` **but strip
  U+FE00–FE0F**. Drop `\vs{}` and the rest of the old `decode()`.

**Value-less parents fall out for free:** bare `dot`→⋅, `arrow`→→, `dots`→…,
`tack`→⊢ are just names Typst resolves; no special path. (`ast`/`dash`/`tilde` denied
by the confusability list; nested `tack.bb`→⫪ resolved by Typst, not a heuristic. The
"~73 additions" figure comes from the old codex generator — re-confirm against the
regenerated map diff.)

Dead code to drop from the old generator: `SYM_URL`/`urllib` fetch, codex `parse()`,
most of `decode()`, any default-resolution logic, value-less-parent special-casing.

**Deprecation is NOT dead code — and the eval source cannot see it.** typst 0.15.0
still deprecates spellings (`tack.b.double` warns "use `tack.bb`"), but
`dictionary(sym)` exposes deprecated and current modifiers **identically** — both
`("b.double","⫪")` and `("bb","⫪")` appear in `sym.tack`'s repr with no flag.

**Policy — never *emit* a deprecated name, but don't add code to *detect* them:**
- **Forward** accepts deprecated input spellings like any other — no filter; the eval
  source is authoritative (a user who typed `tack.b.double` still gets ⫪). The old
  `@deprecated`/`if not e[2]` filter stays dropped.
- **Reverse** must not produce a deprecated name, handled by the *existing*
  `pick`(fewest-dots)/`DEMOTE` machinery — not a deprecation detector. Fewest-dots
  already prefers `tack.bb` (1 dot) over `tack.b.double` (2); where it wouldn't, add
  that name to `DEMOTE` individually, same as any other suboptimal pick.

Do not cite a deprecated symbol as the forward correctness showcase (use `tack.bb`).

## typst opinion tables (kept, hand-maintained)

- **`DENY_FWD` + keep-list** (visual confusability): refuse `Alpha`→Α, `minus`→−,
  `dash`→–, `ast`→∗, omicron→o; keep α ι ρ σ υ ν γ and `times`→×. Forward emission
  skips `len(glyph)==1 and glyph in DENY_FWD`.
- **`pick`/`DEMOTE`** (reverse canonical name): reverse is many-to-one (∅ ←
  {emptyset, nothing}; ∞ ← {infinity, oo}; ⊕ ← {plus.o, xor}; ≡ → eq.triple not
  equiv). Choose the best spelling to reverse *to*. `pick()` prefers fewest
  dot-modifiers, so bare parents (zero dots) win → **bare names are included in
  reverse** (⋅→`dot`, →→`arrow`), the consistent choice; carve out individually via
  `DEMOTE` only if a specific bare name reads worse than its dotted default.

## latex / julia sources

- **latex:** `unicode-math-table.tex` (texlive:
  `…/texmf-dist/tex/latex/unicode-math/unicode-math-table.tex`) — the table
  `unicode-math` itself uses, so `\alpha`↔α matches what xelatex/lualatex render.
  (Julia's `latex_symbols.jl` is an alternative; the typst codex is *wrong* here.)
- **julia:** operator equivalences (`≤`↔`<=`, `≥`↔`>=`, `≠`↔`!=`, `∈`↔`in`,
  `≡`↔`===`, …) — a small curated set; only operators with a clean ASCII **token**
  are tier-1. See [julia.md](julia.md) for tier-2/3 handling.

## Testing

Offline unit tests on the repr-parser must cover **all three shapes** and the
hazards: `symbol("α")` (single), `symbol(("op","⋅"),…)` (tuples),
`symbol("∧",("big","⋀"))` (bare default + tuples); a module entry
(`("control", module)`) is filtered out; a VS glyph (`symbol("0\u{fe0e}",…)`) decodes
with U+FE0E stripped. Plus `pick`/`DEMOTE`. Regenerate, then review the map diff (no
spurious entries; re-confirm the addition count).
