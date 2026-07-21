#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# ///
r"""Generate the latex symbol map (symbols-latex.json) that `canon` embeds.

Forward (name→glyph) and reverse (glyph→canonical name) for math-mode symbols and
greek, derived from three authoritative sources (see specs/generator.md):

  unicode-math-table.tex  the symbol table unicode-math declares from (primaries,
                          classes, and — via the `\mup<name>` greek entries — the
                          BMP greek codepoints); located with `kpsewhich`.
  latex_symbols.jl        the Julia REPL completion lexicon = the de-facto latex
                          command names for each glyph (`\circ`, `\simeq`, `\to`);
                          dumped by invoking `julia`.
  symbols_typst.json      typst's reverse names, used only to break reverse ties.

Reverse names are chosen programmatically (no per-symbol table): a candidate name
must be *defined* under the assumed preamble (unicode-math + amssymb), checked in one
`lualatex` batch run — this is what drops Julia-only names (`\verymuchless`).

Run with no args to regenerate `symbols-latex.json` (needs `kpsewhich`, `julia`,
`lualatex` on PATH); run with `test` to self-check the pure logic offline.
"""
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE))
from symbols_typst import DENY_FWD  # shared glyph set; resolved via sys.path above  # pyright: ignore[reportMissingImports]

OUT = HERE / "symbols_latex.json"

# Symbol classes whose primary name is a user-facing command. Excludes `mathalpha`
# (the math-alphabet char-macros — `\mbf*`/`\mit*`/…; greek is derived from `\mup*`
# separately) and the accent classes (combining marks, not standalone glyphs).
SYMBOL_CLASSES = {
    "mathrel", "mathbin", "mathord", "mathop",
    "mathopen", "mathclose", "mathpunct", "mathfence",
}

ROW = re.compile(r'\\UnicodeMathSymbol\{"([0-9A-F]+)\}\{\\(\S+)\s*\}\{\\(\w+)\}\{([^}]*)\}')
LETTERS = re.compile(r"^[A-Za-z]+$")


def parse_table(text):
    r"""Yield (codepoint:int, name:str, class:str) for each `\UnicodeMathSymbol` line.

    name is the command without its backslash or trailing padding; class is the
    unicode-math math class (`mathrel`, `mathalpha`, …) without its backslash."""
    for cp, name, cls, _desc in ROW.findall(text):
        yield int(cp, 16), name, cls


def greek_users(rows):
    r"""Map each greek *user* macro to its BMP glyph, derived from the `\mup<name>`
    entries in the greek block (U+0370–03FF). Stripping `mup` yields the l3-defined
    user spelling (`\mupalpha`→`alpha`→α); the entry's own codepoint is the upright
    BMP glyph to emit. `rows` is (codepoint, name, class) triples."""
    out = {}
    for cp, name, _cls in rows:
        if name.startswith("mup") and 0x370 <= cp <= 0x3FF:
            out[name[3:]] = chr(cp)
    return out


def symbol_primaries(rows):
    """Map each non-ASCII glyph to its authoritative primary command name, for the
    user-facing symbol classes only. `rows` is (codepoint, name, class) triples.
    Multi-entry glyphs keep the first (table order = codepoint order)."""
    out = {}
    for cp, name, cls in rows:
        g = chr(cp)
        if cls in SYMBOL_CLASSES and cp > 0x7E and g not in out:
            out[g] = name
    return out


def julia_symbols():
    r"""Dump the Julia REPL latex-completion lexicon as {name: glyph} (name without
    its backslash), keeping only single non-ASCII glyphs with all-letter command
    names — the clean math-symbol commands (drops emoji `\:cat:`, `\^2`, accents)."""
    src = 'import REPL; for (k,v) in REPL.REPLCompletions.latex_symbols; println(k, "\\t", v); end'
    out = subprocess.run(
        ["julia", "--startup-file=no", "-e", src],
        capture_output=True, text=True, check=True,
    ).stdout
    result = {}
    for line in out.splitlines():
        name, _, glyph = line.partition("\t")
        name = name.lstrip("\\")
        if len(glyph) == 1 and not glyph.isascii() and LETTERS.match(name):
            result[name] = glyph
    return result


def defined(names):
    r"""Return the subset of `names` (bare command words) defined under the assumed
    preamble (unicode-math + amssymb). Checked with one `lualatex` run: the greek
    l3 loops define `\Alpha`/`\omicron` only inside the document body, so the checks
    must run after `\begin{document}`, not in the preamble."""
    names = sorted(set(names))
    with tempfile.TemporaryDirectory() as d:
        tex = Path(d) / "chk.tex"
        checks = "\n".join(rf"\chk{{\{n}}}{{{n}}}" for n in names)
        tex.write_text(
            r"\documentclass{article}"
            r"\usepackage{unicode-math}\usepackage{amssymb}"
            r"\newwrite\o\begin{document}\immediate\openout\o=out.txt"
            r"\def\chk#1#2{\ifdefined#1\immediate\write\o{#2}\fi}"
            "\n" + checks + r"\immediate\closeout\o\stop" + "\n"
        )
        subprocess.run(
            ["lualatex", "--interaction=nonstopmode", tex.name],
            cwd=d, capture_output=True, check=False,
        )
        return set((Path(d) / "out.txt").read_text().split())


def pick_reverse(glyph, defacto, primary, typst_name, table_names):
    """Choose the canonical reverse command name (no backslash) for one non-greek
    glyph, per the four-tier cross-language policy (specs/generator.md).

    glyph: the character. defacto: its defined de-facto command names (from Julia).
    primary: its unicode-math authoritative primary, or None. typst_name: typst's
    reverse name for the glyph, or None. table_names: every command in the table
    (any class), for a deterministic de-facto tie-break. Returns None if nameless."""
    all_defacto = set(defacto) | ({primary} if primary in defacto else set())
    if typst_name in defacto:                       # 1. cross-language agreement
        return typst_name
    if primary and primary in all_defacto:          # 2. primary is itself user-facing
        return primary
    if defacto:                                     # 3. primary is STIX-internal
        return min(defacto, key=lambda n: (n not in table_names, len(n), n))
    return primary                                  # 4. nothing else survived


def build_maps(rows, julia, typst_reverse, is_defined):
    r"""Build forward (name→glyph) and reverse (glyph→name) latex maps. All command
    names carry their backslash (the literal source spelling `canon` splices).

    rows: table (codepoint, name, class) triples. julia: {name: glyph} de-facto
    lexicon. typst_reverse: {glyph: name} from the typst map. is_defined: predicate,
    True if a bare command word is defined under the assumed preamble."""
    greek = greek_users(rows)
    primaries = symbol_primaries(rows)
    table_names = {name for _cp, name, _cls in rows}
    julia_by_glyph = {}
    for name, g in julia.items():
        julia_by_glyph.setdefault(g, set()).add(name)

    forward = {}
    for name, g in greek.items():
        if g not in DENY_FWD:
            forward["\\" + name] = g
    for g, name in primaries.items():
        if g not in DENY_FWD:
            forward["\\" + name] = g
    for name, g in julia.items():                   # de-facto aliases (`\to`, `\le`)
        if is_defined(name) and g not in DENY_FWD:
            forward["\\" + name] = g

    reverse = {}
    for name, g in greek.items():                   # greek reverse is always available
        reverse[g] = "\\" + name
    greek_glyphs = set(greek.values())
    for g in set(primaries) | set(julia_by_glyph):
        if g in greek_glyphs:
            continue
        defacto = {n for n in julia_by_glyph.get(g, ()) if is_defined(n)}
        chosen = pick_reverse(g, defacto, primaries.get(g), typst_reverse.get(g), table_names)
        if chosen:
            reverse[g] = "\\" + chosen
    return forward, reverse


def generate():
    """Regenerate the checked-in map from live sources; return a summary line."""
    table = subprocess.run(
        ["kpsewhich", "unicode-math-table.tex"],
        capture_output=True, text=True, check=True,
    ).stdout.strip()
    rows = list(parse_table(Path(table).read_text()))
    julia = julia_symbols()
    typst_reverse = json.loads((HERE / "symbols-typst.json").read_text())["reverse"]

    candidates = set(julia) | {n for _cp, n, _c in rows} | set(greek_users(rows))
    live = defined(candidates)
    forward, reverse = build_maps(rows, julia, typst_reverse, live.__contains__)

    OUT.write_text(json.dumps(
        {"forward": forward, "reverse": reverse},
        ensure_ascii=False, indent=0, sort_keys=True,
    ) + "\n")
    return f"forward: {len(forward)} names, reverse: {len(reverse)} glyphs"


def test():
    """Offline self-check of the pure parsing/derivation/pick logic."""
    rows = list(parse_table(
        r'\UnicodeMathSymbol{"003B1}{\mupalpha  }{\mathalpha}{small alpha, greek}'"\n"
        r'\UnicodeMathSymbol{"00391}{\mupAlpha  }{\mathalpha}{capital alpha, greek}'"\n"
        r'\UnicodeMathSymbol{"02264}{\leq       }{\mathrel}{less-equal}'"\n"
        r'\UnicodeMathSymbol{"02205}{\varnothing}{\mathord}{circle, slash}'"\n"
        r'\UnicodeMathSymbol{"1D6FC}{\mitalpha  }{\mathalpha}{italic alpha}'"\n"
    ))
    assert greek_users(rows) == {"alpha": "α", "Alpha": "Α"}   # BMP only, mup-stripped
    assert symbol_primaries(rows) == {"≤": "leq", "∅": "varnothing"}

    # four-tier reverse pick
    tbl = {"varnothing", "rightarrow", "mdlgblksquare", "lll"}
    assert pick_reverse("∅", {"emptyset", "varnothing"}, "varnothing", "emptyset", tbl) == "emptyset"
    assert pick_reverse("→", {"rightarrow", "to"}, "rightarrow", "arrow", tbl) == "rightarrow"
    assert pick_reverse("■", {"blacksquare"}, "mdlgblksquare", "blk", tbl) == "blacksquare"
    assert pick_reverse("⋘", set(), "lll", None, tbl) == "lll"     # julia name dropped
    assert pick_reverse("∘", {"circ", "circA"}, "vysmwhtcircle", "compose", tbl | {"circ"}) == "circ"

    # end-to-end: greek deny asymmetry, julia alias, STIX-internal reverse
    fwd, rev = build_maps(
        rows,
        {"alpha": "α", "to": "→", "circ": "∘", "verymuchless": "⋘"},
        {"∘": "compose", "∅": "emptyset"},
        {"alpha", "to", "circ", "leq", "varnothing", "Alpha"}.__contains__,  # verymuchless undefined
    )
    assert fwd["\\alpha"] == "α" and "\\Alpha" not in fwd       # capital Α denied forward
    assert fwd["\\to"] == "→"                                   # julia alias admitted
    assert rev["α"] == "\\alpha" and rev["Α"] == "\\Alpha"      # reverse always available
    assert rev["∘"] == "\\circ"                                 # STIX primary → de-facto
    print("ok")


if __name__ == "__main__":
    if sys.argv[1:] == ["test"]:
        test()
    else:
        print(generate(), file=sys.stderr)
