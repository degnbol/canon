# spec: julia module

Julia's membership in `canon` is **operators only**. Two related julia features are
deliberately *out* (see bottom).

Engine: tree-sitter-julia crate.

## Operators (in scope)

ASCII↔unicode operator equivalences, the same local-syntactic swap as typst/latex
symbols:

`≤`↔`<=`, `≥`↔`>=`, `≠`↔`!=`, `∈`↔`in`, `≡`↔`===`, … (curated; see
[generator.md](generator.md)).

Each tier-1 pair is the **same `Base` function object** — `≤ === <=`, `∈ === in`
(verified) — so the swap is a pure name change to one binding: overload-proof by
construction (redefining `<=` redefines `≤`; canon cannot pick the wrong method).

- `--pretty`: unicode operator (semantic glyph, reads well).
- `--ascii`: ASCII form — subject to the tier contract below.
- Scope: operator tokens in code (parser scope excludes strings/comments for free).

**Assumptions (Decision #8 shape — assumed, not detected; no-linter non-goal).**
1. *Standard `Base` operators, not re-bound.* A file that `import`s and overrides one
   of these operators away from its `Base` meaning is out of scope — canon assumes the
   `Base` semantics and does not detect the override. (Only tier-2's `∉` rewrite can
   actually break under this; tier-1's same-object swap cannot.)
2. *Runtime semantics, not AST spelling.* canon preserves what the program computes,
   like typst/latex preserve rendered output. It does **not** promise to preserve the
   operator's parsed symbol: `:(a ≤ b)` and `:(a <= b)` are distinct `Expr`s, so a macro
   that pattern-matches operator *spelling* (or renders it, e.g. `@assert`'s message) can
   observe the swap. That reflection surface is outside the fence.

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
| 2 | structural (`∉`→`!(a in b)`; scalar, not chained, not broadcast) | rewrite |
| 3a | broadcast `.∉`/`.∈`, chained-comparison `∉`, prefix/partial `∉(…)` — safe rewrite exists, not built | **error: NotImplementedYet** |
| 3b | no output-preserving ASCII form (none currently expected in julia; reserved) | **error: Irreducible** |

Tier-2 substitutes a *different* function composition (`∉` → `!` ∘ `in`), so unlike a
tier-1 same-object swap it is behaviour-preserving only under Assumption 1 (`∉` is
`Base.∉`, i.e. `!(x in itr)`); an independently-overridden `∉` would diverge, which
canon does not detect. The chaining/broadcast guards, by contrast, defend against
*runtime* breakage that holds regardless of overloading (`a ∉ b == c` chains; `.∈` has
no infix ASCII form) — those are hard refusals, not assumptions.

Tier-2 is a growing frontier: each 3a case migrates in once its rewrite is proven
safe (precedence-correct, broadcast-correct). Never emit a fragile rewrite.

## Out of scope (fence says no)

- **Greek in variable/function names** (`alpha_0` → `α_0`, maths-as-code) — an
  *opinionated rename* of a bound identifier, not a token swap: all references +
  collision detection + cross-file/global scope, and ambiguous (`alpha = 3` — the letter,
  or a name?). Fails local-syntactic → LSP territory (`cclsp`), not `canon`. This is *why*
  typst/latex letters are in and julia letters are not: those are symbol literals, `α`
  here is a bound name.
- **`inline↔function` toggle** — no deterministic canonical form (overload
  consistency, intent, upcoming edits), so it cannot be a sweep. A cursor point-op →
  nvim-lua/vim.treesitter. See `PLAN-julia-fndef-toggle.md` (nvim config).

## Testing

`cargo test`: tier-1 round-trips (`≤`↔`<=`, scalar `∈`↔`in`), dotted token-swaps
(`.≤`↔`.<=`), prefix/partial calls (`∈(a, b)`→`in(a, b)`, `∈(s)`→`in(s)`), for-binding
(`for i ∈ x`↔`for i in x`), tier-2 (`∉`→`!(a in b)` scalar), and tier-3 **errors** for
broadcast `.∉`, chained `a ∉ b == c`, and prefix `∉(…)`. Confirm strings/comments
untouched and an out-of-fence greek identifier reports Irreducible.
