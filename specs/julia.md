# spec: julia module

Julia's membership in `canon` is **operators only**. Two related julia features are
deliberately *out* (see bottom).

Engine: tree-sitter-julia crate.

## Operators (in scope)

ASCII↔unicode operator equivalences that are **1:1 token-interchangeable** with no
binding and no scope — the same local-syntactic swap as typst/latex symbols:

`≤`↔`<=`, `≥`↔`>=`, `≠`↔`!=`, `∈`↔`in`, `≡`↔`===`, … (curated; see
[generator.md](generator.md)).

- `--pretty`: unicode operator (semantic glyph, reads well).
- `--ascii`: ASCII form — subject to the tier contract below.
- Scope: operator tokens in code (parser scope excludes strings/comments for free).

## `--ascii` tiers (the hard part)

`--ascii` guarantees total ASCII or a precise error (see [cli.md](cli.md)). Two
julia-specific hazards make some rewrites structural or impossible:

1. **Comparison chaining.** `a ∉ b == c` parses as a *chained* comparison
   `(a ∉ b) && (b == c)`. A naive `!(a in b) == c` is `(!(a in b)) == c` — different.
   Detect chained-comparison context; parenthesize to preserve it, or refuse.
2. **Broadcast dot.** `.≤`→`.<=` is fine (token swap carries the dot). But `∈`/`in`
   has *no* infix ASCII broadcast form: `a .∈ b` cannot become `a .in b` (`in` is a
   keyword, not a dottable operator) — only `in.(a, b)`, a larger structural change.
   So broadcast **demotes** even the tier-1 `∈`→`in` swap. Inspect for a leading dot.

Note: **`!in` is not a valid Julia infix operator** — the ASCII form of `∉` is
`!(a in b)`, or `.!(a .∈ b)` under broadcast (which loops back to hazard 2).

| Tier | Case | Action |
|------|------|--------|
| 1 | 1:1 ASCII token (`≤`→`<=`, scalar `∈`→`in`), incl. dotted token-swaps | rewrite |
| 2 | provably-safe structural (`∉`→`!(a in b)`; scalar, not chained, not broadcast) | rewrite |
| 3a | broadcast `.∉`/`.∈`, chained-comparison `∉` — safe rewrite exists, not built | **error: NotImplementedYet** |
| 3b | no output-preserving ASCII form (none currently expected in julia; reserved) | **error: Irreducible** |

Tier-2 is a growing frontier: each 3a case migrates in once its rewrite is proven
safe (precedence-correct, broadcast-correct). Never emit a fragile rewrite.

## Out of scope (fence says no)

- **Variable `α↔alpha`** — a *bound identifier*, so conversion is a scoped **rename**:
  needs all-references + collision detection + cross-file/global scope, and is
  *ambiguous* (`alpha = 3` — greek letter, or a variable named alpha? syntax can't
  tell; in typst math `alpha` is unambiguous). Fails local-syntactic. → LSP rename
  (`cclsp`), not `canon`. This is *why* typst/latex letters are in and julia letters
  are not: those are symbol literals, `α` is a bound name.
- **`inline↔function` toggle** — no deterministic canonical form (overload
  consistency, intent, upcoming edits), so it cannot be a sweep. A cursor point-op →
  nvim-lua/vim.treesitter. See `PLAN-julia-fndef-toggle.md` (nvim config).

## Testing

`cargo test`: tier-1 round-trips (`≤`↔`<=`, scalar `∈`↔`in`), dotted token-swaps
(`.≤`↔`.<=`), tier-2 (`∉`→`!(a in b)` scalar), and tier-3 **errors** for broadcast
`.∉` and chained `a ∉ b == c`. Confirm strings/comments untouched.
