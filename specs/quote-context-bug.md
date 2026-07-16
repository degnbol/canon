# Bug: quote pass models context from source spelling, not the rendered stream (behaviour-preservation regressions)

The typst **quote** pass (`src/typst.rs` `quotes`/`QuoteWalk`) straightens literal
smart-quote glyphs to ASCII only where a `SmartQuoter` simulation proves the render
round-trips. The simulation needs, for each quote, the correct `before` char — the last
non-default-ignorable char of the *rendered* buffer so far — and the correct quoter
*stack*. The walk derives both from source spelling in three places, so it simulates on a
false context and **changes the render** — violating the fence that lets canon run on
save/pre-commit.

Three confirmed regressions (renders via `typst compile` + `pdftotext`):

| source | canon `--pretty` output | render before → after |
|--------|------------------------|-----------------------|
| `word#footnote[’tis]` | `word#footnote['tis]` | `word¹’tis` → `word¹‘tis` (apostrophe → opening) |
| `` `5`’ `` | `` `5`' `` | `5’` → `5′` (apostrophe → prime) |
| `“~”` | `"~"` | `“”` → `““` (closing → opening) |

## Root cause

In `QuoteWalk::walk`:

1. **The `_` catch-all recurses into everything and shares the paragraph quoter.** But
   `#footnote[…]`, `#box[…]`, `#figure(caption: […])`, etc. realise as their own *object*:
   an independent `SmartQuoter`, contributing `\u{FFFC}` to the *outer* `before`. The walk
   instead simulates their inner quotes against the outer `before`/stack. In the footnote
   case it sees outer `before='d'` (alphabetic → apostrophe branch → straightens), while
   typst resolves the footnote as a fresh paragraph where a leading `'` *opens*. A
   `Parbreak` *inside* such a block also wrongly resets the outer quoter (the `boundary()`
   call fires on the nested `Parbreak`).

2. **`Raw` is mapped to `\u{FFFC}` (object).** Inline raw (`` `…` ``) realises to *text*,
   so its last char is the real `before` (`5` → numeric → prime). It is not an object.
   The single `Equation | Raw => \u{FFFC}` arm is correct for `Equation` (equations are
   always objects) but wrong for inline raw.

3. **`Escape`/`Shorthand` set `before` to the last *source* byte, not the rendered char**
   (`self.src[node.range()].chars().next_back()`). The markup shorthand `~` renders to a
   NBSP (`U+00A0`, whitespace) but is recorded as `'~'` (non-whitespace), so a following
   closing quote is modelled as *closing* when it in fact *opens* (`“~”` straightened to
   `"~"` re-opens the trailing glyph). `-?` renders a soft hyphen (`U+00AD`,
   default-ignorable — should leave `before` untouched) but records `'?'`; a `\u{…}` escape
   records `}` rather than the escaped codepoint. The dash/ellipsis shorthands
   (`--`,`---`,`...`,`-`+digit) round-trip only because their rendered glyph happens to
   share the quote-branch classification of their last source byte — luck, not correctness.

The doc comment on `walk` already *claims* "Math, raw, and code values are objects: they
contribute `\u{FFFC}`" — that describes intended behaviour the code does not implement
(code values aren't handled at all; raw is mishandled). Realign it with the fix.

## Why (1) is not a local patch — fence tension

`#emph[…]`/`#strong[…]`/`#text[…]` *flow inline* (share the quoter); `#footnote[…]`/
`#box[…]`/`#figure[…]` are *objects*. Both are `FuncCall` in the CST — **canon cannot
tell them apart locally.** A hardcoded builtin lexicon would be defeated by `#let mb = box`
aliasing, which is name-resolution → outside the fence (see PLAN.md "Identity & fence").
So there is no purely-local rule that classifies correctly, and neither blind choice is
safe: sharing (current) breaks objects; forcing `\u{FFFC}` breaks inline blocks that end
in a digit (`#emph[5]’` would straighten to a prime) or start with an opening single after
an outer letter (`word#emph[‘q’]`).

Worse, an inline `FuncCall` shares the quoter *stack*, not just `before`: a quote inside
`#emph[…]` pushes/pops the outer paragraph's stack (verified — `"a #emph[b"] c` closes the
outer open-double from *inside* the emph). So merely *not descending* to dodge the object
case drops that stack effect and can flip a quote **later** in the same paragraph. E.g.
`"a #emph[b"] c” d` renders `“a b” c” d`, but skipping the emph loses the popping `"`,
leaving canon's stack open, so it "proves" the trailing `”→"` safe and emits
`"a #emph[b"] c" d` → `“a b” c“ d` (closing became opening). The fix therefore cannot merely
guard the quote *adjacent* to the call.

## Recommended fix (in-fence, conservative)

Every node's contribution to `before`/the stack must come from what it *renders to*, not
its source spelling; where a node's rendered contribution is unknowable locally, straighten
nothing that depends on it. Concretely:

- **`Escape`/`Shorthand`: use the rendered char.** Cast to `ast::Escape`/`ast::Shorthand`
  and take `.get()` (typst-syntax 0.15.0 `ast.rs:616,649`; markup-shorthand table
  `ast.rs:639`), then apply the same default-ignorable rule as `text()` — update `before`
  only for a non-ignorable char (so `~`→NBSP sets `before` to whitespace, `-?`→soft hyphen
  leaves it untouched). Fixes regression 3 and makes the dash/ellipsis shorthands correct by
  construction, not luck.
- **Inline raw** (`ast::Raw::block() == false`): set `before` to the last
  non-default-ignorable char of the raw *body* (`ast::Raw::lines()`), don't descend/convert
  inside. Fixes regression 2. **Block raw** (`.block() == true`): paragraph `boundary()`.
- **`Equation` → `\u{FFFC}`: keep** (correct — always an object).
- **Code-driven content (`FuncCall`, and code expressions generally): poison the
  paragraph.** Do not descend into their content blocks, and mark the current paragraph so
  `flush`/`decide` straighten **nothing** in it (every glyph kept literal under `--pretty`,
  respelled `#(sym.quote.*)` under `--ascii`). Guarding only the *adjacent* quote is unsound
  (fence-tension above): an inline `FuncCall` shares the quoter stack, and its skipped inner
  quotes flip a later quote. Forward-only poison is also insufficient — `walk` skipping the
  call records a wrong `before`/`target` for *every* token after it, so an earlier
  straightening loses its witness too. Whole-paragraph poison is trivially render-safe
  (straighten-nothing ⇒ identical render) and is the conservative price of not classifying
  `FuncCall`s. Fixes regression 1 (the footnote's inner `’` is never tokenized).
- **Markup emphasis (`Strong`/`Emph` nodes, i.e. `*..*` / `_.._`): keep sharing** the
  quoter — unambiguously inline, already correct; does not poison.

## Also do (found alongside)

- **Missing spec-mandated oracle fixtures** (`specs/typst.md` §Testing): the tests use
  *precomposed* `é` (U+00E9, the alphabetic *safe* case), not the #7615 trigger. Add
  *decomposed* `José's` (`Jose\u{301}’s`), `(TNT)'s`, and the jwodder case
  `"'Tis some visitor,"` to `tests/typst_oracle.rs`, plus the footnote / box / inline-raw
  regression cases above. The logic already handles the decomposed-`é`/`(TNT)'s` triggers
  correctly (kept literal) — this is a coverage gap, not a second bug. Add the
  `Escape`/`Shorthand` regression cases too: `“~”`, a `-?` soft-hyphen case, a `\u{…}`
  escape before a quote (the suite has no shorthand-before-quote coverage — why regression 3
  slipped through).
- Realign the overstated `walk` doc comment (above) with the landed behaviour.

## Verified sound — do not re-review

A code review confirmed these are correct; the bugs are isolated to how `walk` models
rendered context (`before` and the quoter stack), not the machinery it feeds:

- **`SmartQuoter` port** (`src/smartquote.rs` vs upstream 0.15.0): `quote`/`top`/`push`/
  `pop` byte-faithful modulo the intended `&str`→`char` + hardcoded-English deviations.
- **`decide` fixpoint**: terminates (one `true`→`false` per iteration) and cannot panic
  (the `.expect()` on the ASCII-token branch is unreachable — a mismatch there implies an
  earlier straightened glyph). Note: the `before`-bugs cause wrong *decisions*, not panics,
  since `walk` and `decide` share the same recorded context.
- **Tier-3**: under `--ascii` every glyph is covered by an edit (straighten or respell),
  so `residuals` never mis-flags a quote.
- **Edit disjointness**: quote edits touch only curly-quote bytes in `Text`; no overlap
  with symbol/punct edits.
