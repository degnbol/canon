//! Punctuation (text scope) — dashes and ellipsis, both modes. Quotes are a separate
//! future pass (they need paragraph-realization state) and are not covered here.
use canon::{typst::convert, Mode, Tier3Kind};

fn pretty(src: &str) -> String {
    convert(src, Mode::Pretty, false).output
}

#[test]
fn dashes_and_ellipsis_reduce() {
    assert_eq!(pretty("en–dash"), "en--dash");
    assert_eq!(pretty("em—dash"), "em---dash");
    assert_eq!(pretty("wait…"), "wait...");
    // trailing period just extends the ASCII run (…. round-trips)
    assert_eq!(pretty("end…."), "end....");
    // pure-em run reduces (------ chunks back to ——); em-then-en too (-----)
    assert_eq!(pretty("a——b"), "a------b");
    assert_eq!(pretty("a—–b"), "a-----b");
}

#[test]
fn irreducible_runs_left_as_is() {
    // a hyphen run chunks em-first, so anything not of the form (em)*(en|hyphen)? has
    // no ASCII preimage: en-then-em, or a hyphen/en before a longer dash
    for src in ["a–—b", "a-–b", "a–-b"] {
        assert_eq!(pretty(src), src);
    }
}

#[test]
fn adjacent_ascii_shorthand_blocks_reduction() {
    // ASCII `--`/`...` parse as sibling `Shorthand` nodes, so a glyph at a leaf edge can
    // render as one run with them; reducing it would re-chunk differently.
    assert_eq!(pretty("a.…b"), "a.…b"); // leading dot: .… would front-chunk to ….
    assert_eq!(pretty("a–--b"), "a–--b"); // en + en-shorthand: ---- chunks em+hyphen
    assert_eq!(pretty("a--–b"), "a--–b");
    // a following dot is safe — the ellipsis stays at the front
    assert_eq!(pretty("end…."), "end....");
}

#[test]
fn ascii_punctuation_untouched() {
    // punctuation is ASCII in both modes; we never expand ASCII hyphens to glyphs
    assert_eq!(pretty("a--b and c---d"), "a--b and c---d");
}

#[test]
fn scope_excludes_math_raw_code_comments() {
    // math dash is MathText, not Text — the symbol sweep owns it, not punctuation
    assert_eq!(pretty("$5–10$"), "$5–10$");
    // raw body parses as Text but is verbatim
    assert_eq!(pretty("`a–b…`"), "`a–b…`");
    assert_eq!(pretty("```\nx—y\n```"), "```\nx—y\n```");
    // code strings are Str, comments are their own leaves
    assert_eq!(pretty(r#"#let s = "x–y…""#), r#"#let s = "x–y…""#);
    assert_eq!(pretty("/* x—y */"), "/* x—y */");
}

#[test]
fn nested_content_is_in_scope() {
    assert_eq!(pretty("#strong[bold—here]"), "#strong[bold---here]");
    assert_eq!(pretty("= Heading—x"), "= Heading---x");
}

#[test]
fn irreducible_dash_is_tier3b_under_ascii() {
    let conv = convert("a–—b", Mode::Ascii, false);
    assert_eq!(conv.output, "a–—b"); // untouched — fails atomically upstream
    assert_eq!(conv.tier3.len(), 1);
    assert!(matches!(conv.tier3[0].kind, Tier3Kind::Irreducible));
    // a reducible run leaves no residual
    assert!(convert("a——b", Mode::Ascii, false).tier3.is_empty());
}
