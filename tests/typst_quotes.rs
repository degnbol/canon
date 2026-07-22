//! Quotes (text scope) — straighten literal smart-quote glyphs to ASCII where a
//! `SmartQuoter` simulation proves the render round-trips; keep literal (`--pretty`) or
//! respell `#(sym.quote.*)` (`--ascii`) where it wouldn't (typst#7615). Render-equality
//! of every case is asserted by the oracle; these pin the exact source rewrites.
use canon::{typst::convert, Mode};

fn pretty(src: &str) -> String {
    convert(src, Mode::Pretty, false).output
}
fn ascii(src: &str) -> String {
    convert(src, Mode::Ascii, false).output
}
/// `--fix` (render-changing) composed with each mode.
fn fix_pretty(src: &str) -> String {
    convert(src, Mode::Pretty, true).output
}
fn fix_ascii(src: &str) -> String {
    convert(src, Mode::Ascii, true).output
}

#[test]
fn safe_glyphs_straighten() {
    assert_eq!(pretty("“x” and ‘y’"), r#""x" and 'y'"#);
    // nested pairs round-trip — the quoter re-opens/closes correctly
    assert_eq!(pretty("“He said ‘hi’” ok"), r#""He said 'hi'" ok"#);
    // a closing-single after a letter re-renders as the same apostrophe glyph
    assert_eq!(pretty("don’t"), "don't");
    assert_eq!(pretty("José’s"), "José's");
}

#[test]
fn unsafe_glyphs_kept_literal_under_pretty() {
    // leading apostrophe: `'tis` would re-open (‘tis), corrupting the render
    assert_eq!(pretty("’tis"), "’tis");
    // an apostrophe glyph after a digit would straighten to a prime (5′), not 5’
    assert_eq!(pretty("5’ and “q”"), "5’ and \"q\"");
}

#[test]
fn existing_ascii_quotes_untouched() {
    // canon never rewrites ASCII quotes in either mode — they are already the target form
    assert_eq!(pretty(r#""x" and 'y'"#), r#""x" and 'y'"#);
    assert_eq!(ascii(r#""x" and 'y'"#), r#""x" and 'y'"#);
}

#[test]
fn ascii_respells_unsafe_glyphs_never_tier3() {
    let conv = convert("’tis", Mode::Ascii, false);
    assert_eq!(conv.output, "#(sym.quote.r.single)tis");
    assert!(conv.tier3.is_empty(), "respelled quotes must not be tier-3");
    // safe glyphs still straighten under --ascii
    assert_eq!(ascii("“x”"), r#""x""#);
    // mixed: safe pair straightens, unsafe apostrophe respells
    assert_eq!(ascii("“ok” ’tis"), r#""ok" #(sym.quote.r.single)tis"#);
}

#[test]
fn respell_covers_all_four_glyphs() {
    // each glyph in a context where straightening would mis-render, so all four respell.
    // (a lone opening quote is *safe* — `"`/`'` open by default — so the unsafe contexts
    // are: leading/prime apostrophe, an open-single after a letter, a lone close, and an
    // open-double forced to close by a preceding open.)
    assert_eq!(ascii("’tis"), "#(sym.quote.r.single)tis");
    assert_eq!(ascii("a‘"), "a#(sym.quote.l.single)");
    assert_eq!(ascii("”"), "#(sym.quote.r.double)");
    assert_eq!(ascii(r#""x“"#), r#""x#(sym.quote.l.double)"#);
}

#[test]
fn ascii_respells_glyphs_inside_poisoned_calls() {
    // The simulation poisons a call's paragraph and never descends, so glyphs *inside* the
    // call are unreached by the straighten/respell decision. Under --ascii a context-free
    // respell pass still makes them ASCII (exact `#(sym.quote.*)`), so they never
    // atomic-fail as tier-3.
    let conv = convert("text #box[‘q’] end", Mode::Ascii, false);
    assert_eq!(
        conv.output,
        "text #box[#(sym.quote.l.single)q#(sym.quote.r.single)] end"
    );
    assert!(
        conv.tier3.is_empty(),
        "in-call glyphs must respell, not tier-3"
    );
    // a leading apostrophe inside a footnote respells too (kept literal under --pretty)
    assert_eq!(
        ascii("word#footnote[’tis]"),
        "word#footnote[#(sym.quote.r.single)tis]"
    );
    // --pretty keeps in-call glyphs literal (no total-ASCII obligation)
    assert_eq!(pretty("text #box[‘q’] end"), "text #box[‘q’] end");
    // a glyph in a *code string* is data, not content — the Text-scoped pass skips it, so
    // it correctly stays tier-3 (no context-free respelling of string contents).
    let string_data = convert(r#"#box("’x")"#, Mode::Ascii, false);
    assert!(
        !string_data.tier3.is_empty(),
        "string-data glyph has no respelling"
    );
}

#[test]
fn ascii_respells_glyphs_inside_equations() {
    // The quote walk treats an equation as an opaque object and never descends, so a glyph
    // in a math content block is unreached — the residual pass respells it under --ascii.
    let conv = convert("$ #text[“x”] $", Mode::Ascii, false);
    assert_eq!(
        conv.output,
        "$ #text[#(sym.quote.l.double)x#(sym.quote.r.double)] $"
    );
    assert!(
        conv.tier3.is_empty(),
        "in-equation content glyphs must respell"
    );
    // a glyph in a math *string* is data (`Str`, not `Text`) → no respelling, stays tier-3.
    let math_string = convert(r#"$"“x”"$"#, Mode::Ascii, false);
    assert!(
        !math_string.tier3.is_empty(),
        "math-string glyph is data, not content"
    );
}

#[test]
fn paragraph_state_resets_on_parbreak() {
    // each paragraph simulates independently: para 1's unsafe apostrophe does not leak
    // into para 2, where the pair is safe
    assert_eq!(pretty("’tis\n\n“ok”"), "’tis\n\n\"ok\"");
}

#[test]
fn object_before_makes_apostrophe() {
    // an equation is an object (\u{FFFC}); a following single quote is an apostrophe, so
    // the glyph straightens safely
    assert_eq!(pretty("$x$’s"), "$x$'s");
}

#[test]
fn scope_excludes_raw_code_comments_math() {
    assert_eq!(pretty("`“x”`"), "`“x”`");
    assert_eq!(pretty("```\n“x”\n```"), "```\n“x”\n```");
    assert_eq!(pretty(r#"#let s = "“x”""#), r#"#let s = "“x”""#);
    assert_eq!(pretty("// “x” ’tis"), "// “x” ’tis");
    // glyphs inside a math string literal are not text scope
    assert_eq!(pretty(r#"$"“x”"$"#), r#"$"“x”"$"#);
}

#[test]
fn nested_content_blocks_share_the_paragraph_quoter() {
    // strong/emph flow inline; quotes inside resolve against the outer paragraph
    assert_eq!(pretty("*bold “q”* end"), r#"*bold "q"* end"#);
}

#[test]
fn func_call_poisons_its_paragraph() {
    // `#footnote[…]` is an object (own paragraph); its leading apostrophe *opens* there,
    // so straightening to `'tis` would re-render `‘tis`. Since `#footnote`/`#emph` are
    // indistinguishable locally, a paragraph with any call straightens nothing.
    assert_eq!(pretty("word#footnote[’tis]"), "word#footnote[’tis]");
    // whole-paragraph poison, not just the adjacent quote: a pair that would straighten
    // on its own stays literal once a call shares the paragraph.
    assert_eq!(pretty("“a” #box[x] “b”"), "“a” #box[x] “b”");
    // poison does not leak: a clean earlier paragraph still straightens.
    assert_eq!(pretty("“ok”\n\n#box[x] “b”"), "\"ok\"\n\n#box[x] “b”");
    // markup emph is *not* a call — it shares the quoter and still straightens.
    assert_eq!(pretty("_em ‘s’_"), "_em 's'_");
}

#[test]
fn ref_abutting_glyph_kept_literal() {
    // a ref renders document-global numbering, so a glyph glued to it sees an unknown
    // `before`: `@sec`'s number ends in a digit → typst renders a prime, not the source
    // apostrophe. Straightening (`see@sec's`) would flip the render → kept literal.
    assert_eq!(pretty("see@sec’s"), "see@sec’s");
    // a ref does not poison the paragraph: a quote elsewhere still straightens.
    assert_eq!(pretty("“q” @sec’s"), "\"q\" @sec’s");
    // a *supplemented* ref renders `[supplement] [number]`, so a trailing glyph still sees
    // the document-global number — kept literal despite the supplement.
    assert_eq!(pretty("see @sec[x]’s"), "see @sec[x]’s");
    // but the supplement's *own* quotes are local content and straighten.
    assert_eq!(pretty("@sec[Fig “x”]"), r#"@sec[Fig "x"]"#);
    assert_eq!(pretty("@sec[“x”]"), r#"@sec["x"]"#);
    // a bare link is not this hazard: typst absorbs a following quote and re-smartquotes it
    // against the URL's own last char, so straightening round-trips (both quotes straighten).
    assert_eq!(pretty("a ‘https://x.com’ b"), "a 'https://x.com' b");
}

#[test]
fn inline_raw_before_is_its_body_not_an_object() {
    // inline raw renders as text, so a following `’` sees a numeric `before` → prime,
    // not the object-apostrophe it would get if raw were treated as `\u{FFFC}`. The glyph
    // is `’`, not `′`, so straightening is unsafe → kept literal.
    assert_eq!(pretty("`5`’"), "`5`’");
    // a following letter after inline-raw text is an apostrophe → straightens.
    assert_eq!(pretty("`code`’s"), "`code`'s");
}

#[test]
fn shorthand_and_escape_use_rendered_char() {
    // `~` renders to NBSP (whitespace), so the trailing `”` *opens* rather than closes;
    // straightening it would re-render `“` — kept literal. The leading `“` is safe.
    assert_eq!(pretty("“~”"), "\"~”");
    // `-?` renders a soft hyphen (default-ignorable): `before` is unaffected, so the
    // apostrophe after a letter still straightens.
    assert_eq!(pretty("don-?’t"), "don-?'t");
    // `\u{41}` renders 'A' — an alphabetic `before` → apostrophe → straightens. Taking the
    // last source byte ('}') instead would open `‘` and keep the glyph literal (the render
    // oracle can't tell these apart, since both re-render `’`, so pin the rewrite here).
    assert_eq!(pretty(r"\u{41}’s"), r"\u{41}'s");
}

#[test]
fn fix_corrects_misdirected_glyphs() {
    // --fix corrects the residue --pretty keeps literal, but *only* where the glyph's
    // direction is impossible in context. An opening glued to content flips to closing —
    // here the safe leading glyph still straightens, the trailing open is corrected.
    assert_eq!(fix_pretty("“word“"), "\"word”");
    // a closing double at a boundary (nothing to close) flips to opening; a legit closing
    // after content is kept, so the pair renders correctly.
    assert_eq!(fix_pretty("”word”"), "“word”");
    // an opening single glued to a letter is a mis-typed apostrophe.
    assert_eq!(fix_pretty("it‘s"), "it’s");
}

#[test]
fn fix_keeps_ambiguous_and_apostrophes() {
    // a leading apostrophe (closing single) and a quote after a digit (prime-vs-quote) are
    // defensible as written → kept literal, exactly as --pretty (no render change).
    assert_eq!(fix_pretty("’tis"), "’tis");
    assert_eq!(fix_pretty("5’"), "5’");
    // safe glyphs still straighten under --fix; only the residue changes.
    assert_eq!(fix_pretty("“ok” ’tis"), "\"ok\" ’tis");
}

#[test]
fn fix_keeps_close_that_has_an_open_to_close() {
    // A closing double after whitespace/bracket is *only* mis-directed when nothing is open.
    // With an outstanding open double it legitimately closes it, so --fix must not flip it —
    // adding no correction beyond what --pretty already does (the leading glyph straightens).
    assert_eq!(fix_pretty("“a ”"), pretty("“a ”"));
    assert_eq!(fix_pretty("“(”"), pretty("“(”"));
    assert_eq!(fix_pretty("“ x ”"), pretty("“ x ”"));
    // a correction that itself opens a double is counted, so a following close is kept:
    // `”  x  ”` → leading `”`→`“` (opens), trailing `”` closes it (kept literal).
    assert_eq!(fix_pretty("”  x  ”"), "“  x  ”");
}

#[test]
fn fix_composes_with_ascii() {
    // a correction under --ascii is respelled (total-ASCII preserved), in its fixed direction.
    let conv = convert("“word“", Mode::Ascii, true);
    assert_eq!(conv.output, "\"word#(sym.quote.r.double)");
    assert!(
        conv.tier3.is_empty(),
        "a fixed glyph respells, never tier-3"
    );
    // an ambiguous glyph still respells in its *original* direction (not corrected).
    assert_eq!(fix_ascii("’tis"), "#(sym.quote.r.single)tis");
}

#[test]
fn fix_skips_undecidable_glyphs() {
    // a #-call may share the quoter stack, so a poisoned paragraph is not confidently
    // decidable → --fix corrects nothing there (kept literal, as --pretty).
    assert_eq!(fix_pretty("“word“ #box[x]"), "“word“ #box[x]");
    // a glyph abutting a ref has an opaque `before` (document-global number) → not corrected.
    assert_eq!(fix_pretty("see@sec’s"), "see@sec’s");
}
