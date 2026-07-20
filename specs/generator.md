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
  `…/texmf-dist/tex/latex/unicode-math/unicode-math-table.tex`), the symbol table
  `unicode-math` declares from. Lines are
  `\UnicodeMathSymbol{"<hexcp>}{\<name>}{\<class>}{<desc>}`. Two categories:
  - **Symbols** (relations/operators/arrows/misc): bare user-facing names —
    `\leq`→≤, `\in`→∈, `\rightarrow`→→. Use directly; drop ASCII-glyph entries
    (`\mathplus`→+ etc., no readability gain) and the confusability deny-list.
  - **Greek:** the table names greek by codepoint-explicit macros, **not** the
    user-facing spelling — `\mupalpha`→U+03B1 (upright), `\mitalpha`→U+1D6FC (italic);
    **there is no bare `\alpha` in the table** (it is an l3-defined alias to
    `\mit<name>`). Derive the user macros by stripping `mup` from the 56 `\mup<name>`
    entries (all greek, U+0370–03FF — verified, zero Latin), each → its **BMP upright**
    codepoint. Every greek user macro is defined (`\Alpha`/`\Omicron`/`\omicron`
    included, via l3 loops — `grep` of the `.sty` misses them; `\ifdefined` confirms),
    so there are **no definedness exceptions** — the only editorial layer is the
    confusability deny-list. Do **not** derive from the `\mit*`/math-alphanumeric
    (U+1D400–1D7FF) entries; those are never emitted as source.

  Reverse (glyph→name) is chosen **programmatically** from three name sources — no
  hand-curated per-symbol table:
  - **de-facto** — names `latex_symbols.jl` (Julia REPL) gives for the glyph. Julia
    adopted LaTeX's lexicon, so these are the common latex/julia spellings (`\circ`,
    `\simeq`, `\bullet`, `\blacksquare`). It also contains a few Julia-only names.
  - **authoritative** — the table's field-2 primary; always a valid unicode-math command
    but often a STIX-internal name no one types (`\vysmwhtcircle`, `\sime`,
    `\mdlgblksquare`).
  - **typst** — the reverse name from `symbols-typst.json`, used to break ties.

  Candidate set = the de-facto names **defined under the assumed preamble** (unicode-math
  + amssymb — see latex.md) ∪ the authoritative primary. Pick, in order:
  1. a candidate **typst also uses** (cross-language agreement) — decides ∅→`\emptyset`
     (not `\varnothing`), …→`\dots` (not `\ldots`), •→`\bullet`;
  2. else the **authoritative primary if it is itself a de-facto (user-facing) name** —
     →→`\rightarrow`, ≤→`\leq`, ≠→`\ne` (long/short is whatever unicode-math designates;
     we don't normalise it);
  3. else a **de-facto name** (authoritative is STIX-internal here) — ∘→`\circ`, ■→
     `\blacksquare`, ≃→`\simeq`;
  4. else fall back to the **authoritative primary** (nothing else survived) — ⋘→`\lll`,
     because Julia's `\verymuchless` is undefined and drops out at the filter.

  The definedness filter drops Julia-only names; the typst check is the cross-language
  tiebreaker; authoritative is the free baseline for the long tail. typst names rarely
  match a latex name (its descriptive-dotted scheme diverges: `compose`, `tilde.eq`), so
  step 1 fires only for proper-noun symbols — exactly the cases where all three languages
  do share a term. **Greek is separate**: its user name is the strip-`mup` alias
  (α→`\alpha`, cross-language by construction), never the `\mup*`/`\mit*` character-macro.

  Forward (name→glyph) accepts the primary **and** its aliases, so `\to`, `\circ`, `\le`
  all canonicalize. The table's description carries some `/`-aliases but misses many
  (`\circ` is absent), so derive the full alias set by lualatex introspection (resolve
  each candidate macro to its character + primary) or seed from `latex_symbols.jl`.

- **Confusability deny-list (shared with typst `DENY_FWD`):** the same visual-twin set
  applies to latex greek — skip forward `Alpha`→Α, `omicron`→ο, and the greek ASCII-twin
  capitals; keep the distinctive letters. This is where "omicron" is excluded — a
  deny-list entry, not a special-cased alias.

  `latex_symbols.jl` (used above as a forward-alias seed) agrees with unicode-math on
  codepoints, greek variants included — verified; the "codex is wrong" hazard is a
  *typst* problem, not Julia's.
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
