#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# ///
"""Generate the typst symbol map that `canon` embeds.

Introspects the running `typst` binary for the `#sym.*` lexicon (name↔glyph) and
emits one checked-in JSON map with `forward` (name→glyph, minus the confusability
deny-list) and `reverse` (glyph→canonical name, deduped) tables.

Two `typst eval` introspections over `dictionary(sym)` (verified typst 0.15.0):
  variants  repr(sym.<name>)  → the modifier tuples (`.big`, `.b.double`, …)
  defaults  str(sym.<name>)   → the bare/default glyph (not the first repr entry)

Run with no args to regenerate `symbols-typst.json` (needs `typst` on PATH); run
with `test` to self-check the pure parsing/dedup logic offline.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

OUT = Path(__file__).parent / "symbols_typst.json"

# --- Forward deny-list -------------------------------------------------------
# Codepoints confusable with a printable-ASCII char (Unicode confusables.txt ∩
# ASCII): forward converting them is churn or ambiguity, not readability. This is
# the NET deny set (basis minus keep-list) hard-coded at design time — confusables
# .txt is NOT a build dependency. Keep-list (confusable but kept, so NOT below):
# lowercase greek alpha iota rho sigma upsilon nu gamma, and times (×) — all
# distinct in a real math font and heavily used.
DENY_FWD = set(
    "ΑΒΕΖΗΙΚΜΝΟΡΤΥΧ"  # greek ASCII-twin capitals -> A B E Z H I K M N O P T Y X
    "ο"               # lowercase omicron -> o
    "−"          # minus -> -
    "‒–—"  # figure/en/em dash -> -
    "∼"          # tilde ∼ -> ~
    "∗"          # ast ∗ -> *
    "∕⁄"    # division/fraction slash -> /
    "∖"          # setminus ∖ -> \
    "′"          # prime ′ -> '  (typst renders math ' as prime)
    "∶"          # ratio ∶ -> :
)

# --- Reverse dedup -----------------------------------------------------------
# When several names map to one glyph, a demoted name loses to any non-demoted
# alternative. Each entry matches itself and dotted children (`equiv` -> `equiv.not`).
# Winners are implicit (the surviving name). See PLAN's decision log.
DEMOTE = {
    "nothing",        # emptyset wins (∅ and its .rev/.bar/.circle/.arrow.* family)
    "infinity",       # oo wins
    "gradient",       # nabla wins (∇ is nabla; gradient is a use)
    "convolve",       # ast.op wins
    "xor",            # plus.o wins (math ⊕ = oplus, not xor)
    "dot.double",     # diaer wins
    "circle.stroked.tiny",   # compose wins
    "circle.filled.small",   # bullet.op wins
    "arrow.r.bar", "arrow.l.bar",            # mapsto / mapsfrom win
    "arrow.r.long.bar", "arrow.l.long.bar",  # mapsto.long / mapsfrom.long win
    "tack.b", "tack.t",   # top / bot win
    "equiv",          # eq.triple wins (≡ as definition)
    "cc.nd",          # eq.o wins (cc.nd is creative-commons, wrong domain)
    "angzarr",        # angle.azimuth wins (angzarr is an HTML-entity name)
    "yuan",           # yen wins
    "venus", "mars",  # female / male win (kept for experiment/mouse notation)
    "male.female",    # female.male wins
}


def demoted(name):
    """True if name should lose any collision with a non-demoted alternative."""
    return any(name == p or name.startswith(p + ".") for p in DEMOTE)


def pick(names):
    """Choose the canonical name for one glyph from its synonyms. Priority:
    non-demoted, then fewest dot-modifiers (styling variants), then lexicographic."""
    pool = [n for n in names if not demoted(n)] or names
    return min(pool, key=lambda n: (n.count("."), n))


def decode(value):
    r"""Decode a typst-repr glyph token to its literal glyph: \u{XXXX} -> char and
    string-escapes (\" \\) -> the bare char (repr quotes glyphs like `quote.double`
    as `"\""`). Variation selectors (U+FE00–FE0F) are dropped whether they arrive as
    \u{fe0e} or literal — they are rendering hints, and a VS would stop the reverse
    rule matching a bare glyph node (forward `zero`->`0`, not `0`+VS). Combining marks
    (\u{20db}) are kept. Everything else is literal."""
    out = re.sub(
        r"\\u\{([0-9A-Fa-f]+)\}|\\(.)",
        lambda m: chr(int(m[1], 16)) if m[1] else m[2],
        value,
    )
    return "".join(c for c in out if not 0xFE00 <= ord(c) <= 0xFE0F)


TUPLE = re.compile(r'\("([^"]+)",\s*"((?:[^"\\]|\\.)*)"\)')


def parse_repr(repr_str):
    r"""Yield (modifier, glyph) for each modifier tuple in a `symbol(...)` repr.

    Handles all three repr shapes: single glyph `symbol("α")` (no tuples), tuples-only
    `symbol(("op","⋅"),…)`, and bare-default-then-tuples `symbol("∧",("big","⋀"),…)`.
    The leading bare glyph (shapes 1 & 3) is a plain string literal, not a tuple, so
    it is skipped here — the bare default comes authoritatively from str() instead
    (e.g. `dots` reprs `h.c` first but defaults to the `h` glyph …)."""
    for mod, glyph in TUPLE.findall(repr_str):
        yield mod, decode(glyph)


def typst_eval(expr):
    """Evaluate a typst code expression, returning the decoded JSON value."""
    out = subprocess.run(
        ["typst", "eval", "--format", "json", expr],
        capture_output=True, text=True, check=True,
    ).stdout
    return json.loads(out)


def symbols():
    """Introspect `typst` for every `sym.*` entry, yielding (fullname, glyph).

    Emits the bare `name` (default glyph via str) plus one `name.modifier` per repr
    tuple. Both queries filter to `type == symbol` first — `dictionary(sym)` also
    holds 2 modules (`control`, `gender`) that would otherwise abort str() / emit junk."""
    base = "dictionary(sym).pairs().filter(p => type(p.at(1)) == symbol)"
    defaults = typst_eval(f"{base}.map(p => (p.at(0), str(p.at(1))))")
    variants = typst_eval(f"{base}.map(p => (p.at(0), repr(p.at(1))))")
    for name, glyph in defaults:
        glyph = decode(glyph)
        if glyph:  # defensive: no known 0.15.0 symbol has an empty default
            yield name, glyph
    for name, repr_str in variants:
        for mod, glyph in parse_repr(repr_str):
            yield f"{name}.{mod}", glyph


def build_maps(entries):
    """Build the forward and reverse tables from (fullname, glyph) entries.

    Forward name→glyph drops single-char glyphs on the confusability deny-list.
    Reverse glyph→name keeps only single non-ASCII glyphs (ASCII is already portable;
    multi-codepoint forms don't match a single node) and dedups synonyms via pick()."""
    forward, by_glyph = {}, {}
    for name, glyph in entries:
        if not (len(glyph) == 1 and glyph in DENY_FWD):
            forward[name] = glyph
        if len(glyph) == 1 and not 0x20 <= ord(glyph) <= 0x7E:
            by_glyph.setdefault(glyph, []).append(name)
    reverse = {glyph: pick(names) for glyph, names in by_glyph.items()}
    return forward, reverse


def generate():
    """Regenerate the checked-in map; return a summary line."""
    forward, reverse = build_maps(symbols())
    OUT.write_text(json.dumps(
        {"forward": forward, "reverse": reverse},
        ensure_ascii=False, indent=0, sort_keys=True,
    ) + "\n")
    return f"forward: {len(forward)} names, reverse: {len(reverse)} glyphs"


def test():
    """Offline self-check of the pure parsing/dedup logic."""
    assert decode(r"\u{2205}") == "∅"
    assert decode(r"0\u{fe0e}") == "0"          # variation selector dropped
    assert decode(r"\u{20db}") == "⃛"      # combining mark kept
    assert decode("0︎") == "0"             # literal VS dropped too
    assert decode(r"\"") == '"'                 # repr string-escape unescaped
    assert decode(r"\\") == "\\"                # escaped backslash -> one backslash
    assert decode("(") == "("

    assert list(parse_repr('symbol("α")')) == []                      # single glyph
    assert list(parse_repr('symbol(("op", "⋅"), ("basic", "."))')) == [
        ("op", "⋅"), ("basic", ".")]                                  # tuples only
    assert list(parse_repr('symbol("∧", ("big", "⋀"))')) == [
        ("big", "⋀")]                                                 # bare + tuples
    assert list(parse_repr('symbol("0\\u{fe0e}", ("slashed", "0\\u{fe00}"))')) == [
        ("slashed", "0")]                                             # VS in modifier

    # dedup: demote beats modifier-count beats lexicographic
    assert pick(["emptyset", "nothing"]) == "emptyset"
    assert pick(["infinity", "oo"]) == "oo"
    assert pick(["equiv", "eq.triple"]) == "eq.triple"
    assert pick(["equiv.not", "eq.triple.not"]) == "eq.triple.not"
    assert pick(["union", "union.serif"]) == "union"
    assert pick(["nothing.rev", "emptyset.rev"]) == "emptyset.rev"

    # forward deny / reverse dedup end to end
    forward, reverse = build_maps([
        ("lt.eq", "≤"), ("Alpha", "Α"), ("alpha", "α"),
        ("emptyset", "∅"), ("nothing", "∅"),
    ])
    assert forward == {"lt.eq": "≤", "alpha": "α", "emptyset": "∅", "nothing": "∅"}
    assert "Alpha" not in forward           # Α denied
    assert reverse["∅"] == "emptyset"       # nothing demoted
    print("ok")


if __name__ == "__main__":
    if sys.argv[1:] == ["test"]:
        test()
    else:
        print(generate(), file=sys.stderr)
