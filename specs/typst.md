# spec: typst module

Two disjoint conversions over one parse: **symbols** (math scope) and
**punctuation** (text scope). They never touch the same bytes.

Engine: the `typst-syntax` crate for structure, plus a verbatim port of typst's
`SmartQuoter` for the quote safety predicate — smartquote resolution is realization-level,
so no CST (tree-sitter or `typst-syntax`) exposes it.

> **`typst-syntax` node kinds.** Math scope is verified against typst-syntax 0.15.0:
> the scope node is `Equation`; forward targets are `MathIdent` (bare names) and
> `MathFieldAccess` (dotted chains — `full_text()` is the lookup key); reverse literal
> glyphs are `MathText` leaves. Text scope (punctuation) is also verified against
> typst-syntax 0.15.0: prose is `Text`; code strings are `Str`, comments are
> `Line`/`BlockComment`, math bodies are `Math`/`MathText` — none `Text`, so those are
> protected for free. The one snag: **raw bodies (`` `…` ``/```` ```…``` ````) also parse
> as `Text`** under a `Raw` parent, so the walk skips any `Raw` subtree. Quotes: ASCII
> `'`/`"` parse as sibling `SmartQuote` nodes, literal curly glyphs live in `Text`, and
> paragraphs split on `Parbreak` (the quote simulation's reset boundary).

## Symbols (math scope)

Name↔glyph inside math only. Under `--pretty`, name→glyph (α, ⋅, →); under `--ascii`,
glyph→name (subject to the reverse policy and confusability deny-list — see
[generator.md](generator.md)).

- Scope: identifier/field nodes **inside a `formula`/equation** node.
  `name.modifier` chains (`dot.triple`, `tack.b.double`) are field-access; the lookup
  key is the node's full dotted source text.
- The map (and the confusability/reverse opinions) come from the generator; the
  module is just "walk math scope, look up node text, splice."

**Reverse safety predicate (padding).** A reverse name is a `MathIdent`; spliced at the
glyph's exact range it fuses with any neighbour that continues an identifier or forms a
call — `$5–10$`→`$5dash10$` (`unknown variable`), `$≤≥$`→`$lt.eqgt.eq$`, `$–.x$`→`$dash.x$`
(a field-access modifier lookup), or `$–(b)$`→`$dash(b)$` (an accent name is callable, so
this applies the `dash` accent to `b` — a silent wrong render). The module pads the name
with a space against a neighbouring source char that satisfies
`is_ascii_alphanumeric() || '.' || '(' || !is_ascii()` (the last covers a convertible-glyph
neighbour that itself becomes letters, e.g. `α–β`).
Math ignores the space in layout, so the render is unchanged. `$`, `_`, `^`, delimiters,
and whitespace fail the predicate and get no space — critically `$`, since a space just
inside `$…$` flips inline to block math (a layout change the PDF-text oracle cannot see,
so a unit assertion guards it).

## Punctuation (text scope)

Rewrite typographic punctuation to its ASCII source. **Output-preserving only where
typst's contextual resolution of the ASCII spelling reproduces the original glyph** —
a blind char-map regresses rendering. Dashes and ellipsis are ASCII in both modes;
**quotes are the exception** (§Quotes) — their ASCII form is context-resolved, so there
is no free ASCII spelling.

Targets (verified against typst 0.15.0):

| Glyph | ASCII | notes |
|-------|-------|-------|
| `“ ” ‘ ’` | `" '` / glyph / `#sym.quote.*` | quotes — context-resolved; see §Quotes |
| `–` | `--` | en dash — dash chunking |
| `—` | `---` | em dash |
| `…` | `...` | ellipsis — safe except right after a `.` |

### Scope (structural)

- **`Text` nodes are content prose**, including nested content blocks (`#box[…]`,
  headings, `#figure(caption: […])`). Math/code/comments are other kinds (above), so
  they are protected for free; only `Raw` needs an explicit subtree skip.
- Glyphs live **embedded mid-`Text`** (a whole prose line is one `Text` node) — this
  is the sub-token rewrite ast-grep structurally could not do (verified), and the
  reason the engine is Rust.

### Dash & ellipsis predicate (local — immediate neighbours)

Rewrite a dash/ellipsis glyph only where its ASCII spelling, given adjacent bytes,
re-renders identically — a stateless per-`Text`-leaf check. (Quotes are *not* local; see
§Quotes.)

- **Dashes chunk greedily 3/2/1** (em `—` while ≥3 hyphens remain, then en `–` for 2,
  hyphen for 1). Take each maximal run of `-`/`–`/`—`, sum its hyphen-weight (1/2/3), and
  re-chunk: the run reduces to that many hyphens iff the chunking reproduces its exact
  glyph sequence. So pure-em `——`→`------` and em-then-en `—–`→`-----` reduce, but
  en-then-em `–—` and a hyphen/en before a longer dash (`-–`, `–-`) have no ASCII
  preimage (a run always chunks em-first) — left as-is under `--pretty`, a **tier-3b**
  error under `--ascii` (see [cli.md](cli.md)). ASCII shorthands (`--`, `---`, `...`)
  parse as sibling `Shorthand` nodes, so a glyph at a leaf edge can merge with an
  adjacent shorthand's hyphens/dots on re-render (`–--` = en+en renders as one run);
  reduce a glyph run only when neither source-adjacent byte is `-`.
- **Math never substitutes dashes** (`$5--10$` → `5−−10`) — protected structurally by
  the text-scope restriction anyway.
- Ellipsis `…`→`...` is safe except when a `.` immediately precedes it: `.…`→`....`
  front-chunks to `….` (ellipsis then period, reordered), so skip it then. A *following*
  dot is safe (`….`→`....` keeps the ellipsis at the front).

## Quotes

Unlike dashes/ellipsis, a quote's ASCII form (`"`/`'`) is **context-resolved** by typst's
smartquote — no free 1:1 shorthand — and that resolver is unreliable (typst#7615: a
misclassified quote corrupts the per-paragraph nesting stack and mis-renders a *later*
quote; triggers: a dumb `'`, `(x)'s`, combining diacritics, leading `'tis`). So safety is
decided by simulating typst's own resolver, and a glyph is straightened only where it is
provably safe.

**Simulation.** A **verbatim port of `SmartQuoter`** (`typst-library/.../smartquote.rs`,
version-locked to 0.15.0 — bugs included, since we must predict typst's *actual* render),
driven as `typst-layout/src/inline/collect.rs` drives it:

- one quoter **per paragraph** (reset at `Parbreak`); state carries across lines and
  nested inline content, never resets mid-paragraph.
- `before` = last non-default-ignorable char of the **rendered** buffer so far, taken from
  what each node *renders to*, not its source spelling: substituted glyphs, `\u{FFFC}` for
  equations/objects, spacing→space, escapes/shorthands→their rendered char, inline raw→its
  body's last char (it is text, not an object); paragraph-start → space.
- **only ASCII `'`/`"` advance the quoter**; a literal glyph is plain text (never touches
  the stack, but is a later quote's `before`).
- **A `#`-call poisons its paragraph.** `#emph[…]` (inline — shares the quoter+stack) and
  `#footnote[…]` (an object — its own paragraph) are one CST shape (`Hash`+`FuncCall`);
  telling them apart needs name resolution (`#let mb = box` aliasing) — out of fence.
  Neither blind choice is safe: sharing the quoter breaks objects, forcing `\u{FFFC}`
  breaks inline blocks. And because an inline call shares the *stack*, its inner quotes can
  flip a *later* quote in the same paragraph (`"a #emph[b"] c” d`) — so guarding only the
  *adjacent* quote is unsound. Canon therefore straightens **nothing** in a paragraph
  containing a call and does not descend into the call's content. Conservative, and
  trivially render-safe (straighten-nothing ⇒ identical render).
- **A `@ref` leaves `before` unknown.** A ref renders its numbering/supplement, whose last
  char depends on document-global state (a number the source never shows) — not locally
  decidable, the same category as `#set text(lang)` and name-resolution. So a smart-quote
  glyph **immediately abutting** a ref is treated as **unsafe**: typst resolves a straight
  `'` against the ref's rendered char and can produce the wrong glyph (`@sec’s` renders an
  apostrophe `’`, but `@sec's` renders a *prime* `′` — the numbering ends in a digit and
  typst's prime-after-number rule fires). This does **not** poison the paragraph: a ref
  doesn't advance the quoter stack, so straightenable glyphs elsewhere are unaffected. (One
  residual gap, pre-existing and narrow: an *existing ASCII* quote glued to a ref still
  advances the simulated quoter on the stale pre-ref `before`, since the ref's real digit is
  unknown — its push/pop can diverge from typst's and mis-decide a later glyph. Canon never
  rewrites ASCII quotes, so only a downstream glyph's decision is at risk, and only when an
  ASCII quote abuts a ref.) A ref renders `[supplement] [number]`: a supplement (`@sec[…]`)
  is ordinary local content, so the walk descends into it *first* (its own quotes resolve
  against the pre-ref context and straighten) and marks `before` opaque only *after* — the
  number renders last, so a quote *following* the whole ref is unsafe regardless of any
  supplement (`@sec[x]’s` still renders the digit then a prime).
- **A bare link is not this hazard.** typst absorbs a following straight quote *into* the
  URL and re-smartquotes it against the URL's own (source-visible) last char, so
  straightening round-trips — verified against the oracle even for a URL ending in a digit
  (`‘http://x.com/1’` → `'http://x.com/1'` still renders `’`, not a prime). So links need no
  special marking; the ordinary simulation handles them. (The `#sym.quote.*` respell would
  *not* survive here — it too gets swallowed into the URL — but straightening never reaches
  that path.)

A glyph is **safe** iff, simulating the *converted* paragraph (existing ASCII quotes and
straightened glyphs advance the quoter, kept-literal glyphs don't), the inserted ASCII
re-renders that exact glyph with no downstream corruption. Safe = exactly where smartquote
is reliable; every #7615 trigger comes out unsafe.

**Per mode.**

- `--pretty` / `--ascii` (behaviour-preserving): the simulation straightens safe glyphs →
  `"`/`'`. Every other glyph is **kept literal** — the deterministic typst#7615 workaround —
  which is the final answer under `--pretty`.
  - `--ascii` then respells every un-straightened glyph as
    **`#sym.quote.{l,r}.{single,double}`** in one context-free pass (`Text` scope, after the
    simulation): exact and render-safe, needing no simulation, so this is where *all*
    `--ascii` respelling happens — reached-but-unsafe glyphs and glyphs the simulation never
    reached alike (inside a poisoned `#`-call or an opaque `Equation`, both skipped wholesale
    by the walk). Attach to a following letter via `#(sym.quote.r.single)` or a `;` terminator
    — a bare `#sym… x` inserts a space; `\u{XXXX}` is last resort. Only a glyph in a code
    string (`Str`) is out of reach — it is *data*, not content, so it has no such form and
    stays tier-3 **3b Irreducible**. `residuals` classifies by scope, so a named glyph in a
    math string (`$"“"$`, `$"≤"$`) reports irreducible, not the misleading "not yet built":
    the 3a/3b split is `in_math && named && !in_string`, since a `quote.*`/symbol name in a
    `Str` is data with no rewrite, unlike the same name in math content (`αβ`, a real 3a).
- `--fix` (opt-in, render-**changing**; see [cli.md](cli.md)): the *same* simulation and
  safe-straighten step as above, merely permitted to change the render on the unsafe residue —
  **not** a simpler blind straighten. Safe → `"`/`'`. On the residue it corrects **only** a
  glyph whose *direction is impossible in its rendered context* (a confident mistake): an
  opening glued to content flips to closing (`“word“`→`“word”`, `it‘s`→`it’s`), and a closing
  double at a boundary *with no open double outstanding* — nothing to close — flips to opening
  (`”word”`'s leading `”`→`“`; a legitimate close like `“a ”` or `“(”`, which does have an open
  to close, is kept). Every
  other residue glyph is **kept literal, exactly as `--pretty`**, because its spelling is
  defensible: a closing single is always an apostrophe (`’tis`, `don’t`), a quote after a digit
  is a prime/quote ambiguity (`5’`), and a glyph after an object, abutting a ref/link, or
  anywhere in a poisoned `#`-call paragraph is not locally decidable. A correction is spelled as
  the literal glyph (`--pretty`) or its `#(sym.quote.*)` respell (`--ascii`, preserving total
  ASCII). Render is corrected *and* stable against typst#7615 — a literal glyph never re-enters
  smartquote. Never a default.

## Testing (oracle: PDF text extraction — **not** HTML export, which typst declares unstable)

- Happy path: prose, nested content (caption), and *unchanged*: code string, raw
  span/block, comment, `$5--10$` math dash-preservation.
- **Breaking cases must be fixtures**: dashes `-–`, `–—`, plus handled edges `….`, `——`.
- Quotes: safe pairs straighten (`“x”`→`"x"`); #7615 triggers stay literal under
  `--pretty` (`’tis`, `(TNT)'s`, `José's` with `e`+U+0301, jwodder `"'Tis … visitor,"`);
  `--ascii` respells them `#sym.quote.*` and round-trips; `--fix` straightens + corrects
  (render *changes* — oracle asserts the corrected render, not equality). A glyph following
  a `@ref` (numbered-heading fixture, bare and supplemented) stays literal; a supplement's
  own quotes still straighten; a glyph abutting a bare link straightens and round-trips.
- Output-preservation assertion: compile before vs after, compare **rendered text**.
- Symbol cases: `$dot$`→`$⋅$`, `$arrow$`→`$→$`, `$tack.b.double$`→`$⫪$`; negative
  `$king$` unchanged; round-trip and deny-list asymmetry.
- Reverse padding: fusion fixtures (`$5–10$`, `$α–β$`, `$≤≥$`, `$–.x$`, `$10–$`, `$–(b)$`) compile
  and render identically under `--ascii`; boundary/block invariant (`$–$`→`$dash$`, no
  space) is a **unit** assertion — the oracle is blind to an inline↔block flip.
