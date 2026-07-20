use canon::{typst::convert, Mode, Tier3Kind};

fn pretty(src: &str) -> String {
    convert(src, Mode::Pretty, false).output
}
fn ascii(src: &str) -> String {
    convert(src, Mode::Ascii, false).output
}

#[test]
fn forward_name_to_glyph() {
    assert_eq!(pretty("$dot$"), "$⋅$");
    assert_eq!(pretty("$arrow$"), "$→$");
    assert_eq!(pretty("$alpha$"), "$α$");
    // deprecated input spelling still resolves (eval source is authoritative)
    assert_eq!(pretty("$tack.b.double$"), "$⫪$");
}

#[test]
fn scope_is_math_only() {
    // prose and code identifiers named like symbols are untouched
    assert_eq!(pretty("alpha and dot here"), "alpha and dot here");
    assert_eq!(pretty("#let alpha = 1"), "#let alpha = 1");
    assert_eq!(pretty("prose $alpha$ back"), "prose $α$ back");
}

#[test]
fn unknown_name_unchanged() {
    assert_eq!(pretty("$king$"), "$king$");
    assert_eq!(pretty("$foo.bar$"), "$foo.bar$");
}

#[test]
fn reverse_glyph_to_name() {
    assert_eq!(ascii("$α$"), "$alpha$");
    assert_eq!(ascii("$→$"), "$arrow$");
    // reverse picks the canonical name, never a deprecated one
    assert_eq!(ascii("$⫪$"), "$tack.bb$");
}

#[test]
fn reverse_pads_against_fusion() {
    // A name landing against an ident-continuing neighbour would fuse into one broken
    // ident; a space separates them (invisible in math layout, verified by the oracle).
    // A digit neighbour pads (5, 10); two convertible-glyph neighbours each pad, so the
    // shared gap is a harmless double space (α–β, ≤≥); `.`+letter would reparse as a
    // field-access modifier (`dash.x`), so the `.` pads too; a following `(` would turn
    // the accent name into a call (`dash(b)` applies the accent), so it pads too.
    assert_eq!(ascii("$5–10$"), "$5 dash 10$");
    assert_eq!(ascii("$10–$"), "$10 dash$");
    assert_eq!(ascii("$α–β$"), "$alpha  dash  beta$");
    assert_eq!(ascii("$≤≥$"), "$lt.eq  gt.eq$");
    assert_eq!(ascii("$–.x$"), "$dash .x$");
    assert_eq!(ascii("$–(b)$"), "$dash (b)$");
}

#[test]
fn reverse_no_pad_at_safe_boundaries() {
    // `$` fails the predicate — a space just inside `$…$` flips inline to block math,
    // which the render oracle cannot catch (pdftotext strips positioning).
    assert_eq!(ascii("$–$"), "$dash$");
    // sub/superscript operators don't continue the ident, so no fusion, no pad
    assert_eq!(ascii("$–_2$"), "$dash_2$");
    assert_eq!(ascii("$–^2$"), "$dash^2$");
}

#[test]
fn round_trip() {
    for src in ["$alpha$", "$arrow$", "$dot.triple$"] {
        assert_eq!(pretty(&ascii(&pretty(src))), pretty(src));
    }
}

#[test]
fn ascii_is_total_or_error() {
    // multi-glyph run parses as one MathIdent — not converted, but must be reported
    let multi = convert("$αβ$", Mode::Ascii, false);
    assert_eq!(multi.output, "$αβ$"); // untouched, since it fails atomically upstream
    assert_eq!(multi.tier3.len(), 1);
    assert!(matches!(multi.tier3[0].kind, Tier3Kind::NotImplemented));

    // a non-ASCII glyph in prose has no output-preserving ASCII form
    let prose = convert("café", Mode::Ascii, false);
    assert_eq!(prose.tier3.len(), 1);
    assert!(matches!(prose.tier3[0].kind, Tier3Kind::Irreducible));

    // a fully-convertible file yields no tier-3 sites
    assert!(convert("$α$ and $→$", Mode::Ascii, false).tier3.is_empty());

    // a named glyph inside a math string is *data* (no `#sym.quote.*`/ASCII-name form),
    // so it is Irreducible — not NotImplemented, despite carrying a reverse-map name
    for src in ["$\"≤\"$", "$\"“\"$"] {
        let s = convert(src, Mode::Ascii, false);
        assert_eq!(s.tier3.len(), 1, "{src}");
        assert!(matches!(s.tier3[0].kind, Tier3Kind::Irreducible), "{src}");
    }
}

#[test]
fn deny_list_asymmetry() {
    // forward refuses the ASCII-confusable capital (Alpha↛Α)…
    assert_eq!(pretty("$Alpha$"), "$Alpha$");
    // …but the reverse of the glyph is still available (Α→Alpha)
    assert_eq!(ascii("$Α$"), "$Alpha$");
}
