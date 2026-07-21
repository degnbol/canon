# spec: CLI surface & contract

Two orthogonal axes: **mode** (what transform) × **output** (where it goes). All six
combinations are meaningful.

## Modes

- `--pretty` **(default)** — semantic glyphs unicode; all punctuation ASCII.
- `--ascii` — everything ASCII; **total-or-error** (see below).

Modes differ *only* on the semantic-glyph axis (symbols/operators glyph-vs-name);
punctuation is ASCII in both. No `--reverse`.

## `--fix` (opt-in, render-changing)

Every mode above is **behaviour-preserving** — canon changes source spelling, never the
rendered output, which is what licenses running it automatically (on-save, pre-commit).
`--fix` relaxes that for conversions with no behaviour-preserving form — currently
**quotes**, where typst's smartquote is unreliable (typst#7615). It runs the *same*
`SmartQuoter` simulation and safe-straighten step as `--pretty`/`--ascii` (straighten where
safe), merely permitted to emit a render-*changing* correct glyph on the unsafe residue
(e.g. fixing a mis-directed `“word“`) — not a simpler blind straighten. Off by default; the
only part of canon that isn't behaviour-preserving. Composes with mode and output. See
[typst.md](typst.md) §Quotes for the exact correction rule (only direction-impossible glyphs;
apostrophe/prime/object/ref residue stays literal). `main.rs` wires `--fix` alongside
`--ascii`/`-w`/`--stdin-filepath` (`--pretty` is the default; the flag exists only to
override an earlier `--ascii` — last mode flag wins via clap `overrides_with`).

## Output axis

| Output | Invocation | Consumer |
|--------|-----------|----------|
| preview (unified diff) | `canon FILE` **(default)** | human ad-hoc; writes nothing |
| stdin→stdout | `canon --stdin-filepath FILE < buf` | conform formatter, shell pipes |
| in place | `canon -w FILE` | pre-commit, agentic-write correction |

- **`--stdin-filepath` supplies the path for language detection only** (content comes
  from stdin). Mirrors prettier/ruff. Conform passes both buffer and `$FILENAME`.
- **Default output is preview; `-w`/`--write` is explicit.** Safe by default; a bare
  `canon FILE` never mutates on contact. Automated paths pass `-w`/`--stdin-filepath`.

## `--ascii` contract: total-or-error, atomic

`--ascii` guarantees a fully-ASCII result **or** it fails loudly. Best-effort would
void the "portable/shareable" purpose. Tiered:

| Tier | Case | Action |
|------|------|--------|
| 1 | 1:1 ASCII token exists (`≤`→`<=`, scalar `∈`→`in`), incl. dotted token-swaps (`.≤`→`.<=`) | rewrite |
| 2 | structural rewrite provably safe (scalar `∉`→`!(a in b)`, not chained, not broadcast) | rewrite |
| 3 | no safe form | **error, non-zero exit, listing exact site(s)** |

Tier-3 splits by user-actionability:

- **3a NotImplementedYet** — a behaviour-preserving rewrite exists in principle,
  `canon` doesn't do it yet (julia broadcast `.∉`, chained-comparison `∉`). Message:
  "not yet supported"; a growing frontier that migrates into tier-2. User hand-fixes
  once or waits.
- **3b Irreducible** — no output-preserving ASCII form exists at all (typst
  en-then-em `–—`: `-----` re-chunks em-first → wrong order). Message: "no
  output-preserving ASCII form exists"; permanent. Conflating with 3a would tell the
  user to wait for a fix that never comes.

**Atomic-fail.** On any tier-3 site: `-w` leaves the file **untouched**;
stdin→stdout emits **nothing** (original stays in the editor); preview shows the
would-be diff *and* lists tier-3 sites. All exit non-zero. A half-converted file
that is neither valid-old nor valid-new is forbidden.

`--pretty` has no total-or-error obligation (it targets a readable form, not a
guarantee); it applies what it safely can.

## Flags summary

```
canon FILE                        # --pretty, preview (diff)
canon --ascii FILE                # --ascii, preview
canon -w FILE                     # --pretty, in place
canon --ascii -w FILE             # --ascii, in place (atomic)
canon --stdin-filepath FILE < b   # stdin→stdout (conform); mode flags apply
canon --fix -w FILE               # + render-changing quote normalization
canon --ascii --pretty FILE       # --pretty (last mode flag wins; overrides a wrapper's --ascii)
```

Under `--ascii`, a quote glyph reaches tier-3 only as string *data*: any other glyph has an
exact ASCII respelling (`#sym.quote.*`), applied as a tier-2 rewrite. This holds even for
glyphs the safety simulation never reaches — inside a `#`-call's content or an equation — a
separate context-free pass respells them (see [typst.md](typst.md)). Only a glyph inside a
code string (`Str`) is data, not content, so it has no such respelling and correctly
atomic-fails.

Language dispatch is by extension (from `FILE` or `--stdin-filepath`); an unknown
extension is a clean error.
