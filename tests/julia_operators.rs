use canon::{julia::convert, Mode, Tier3Kind};

fn pretty(src: &str) -> String {
    convert(src, Mode::Pretty).output
}
fn ascii(src: &str) -> String {
    convert(src, Mode::Ascii).output
}

#[test]
fn tier1_token_swaps() {
    // ASCII → glyph
    assert_eq!(pretty("a <= b"), "a ≤ b");
    assert_eq!(pretty("a >= b"), "a ≥ b");
    assert_eq!(pretty("a != b"), "a ≠ b");
    assert_eq!(pretty("a === b"), "a ≡ b");
    assert_eq!(pretty("a in b"), "a ∈ b");
    // glyph → ASCII
    assert_eq!(ascii("a ≤ b"), "a <= b");
    assert_eq!(ascii("a ≥ b"), "a >= b");
    assert_eq!(ascii("a ≠ b"), "a != b");
    assert_eq!(ascii("a ≡ b"), "a === b");
    assert_eq!(ascii("a ∈ b"), "a in b");
}

#[test]
fn dotted_token_swaps_carry_the_broadcast_dot() {
    assert_eq!(pretty("a .<= b"), "a .≤ b");
    assert_eq!(ascii("a .≤ b"), "a .<= b");
    assert_eq!(pretty("a .!= b"), "a .≠ b");
    assert_eq!(ascii("a .≡ b"), "a .=== b");
}

#[test]
fn for_binding_in_is_a_swap_site() {
    // `for … in`/`∈` is the same glyph swap, behaviour-preserving; only the `=` spelling
    // (which canon never touches) is left out.
    assert_eq!(pretty("for i in x\nend"), "for i ∈ x\nend");
    assert_eq!(ascii("for i ∈ x\nend"), "for i in x\nend");
}

#[test]
fn tier2_scalar_notin_wraps_preserving_spacing() {
    assert_eq!(ascii("a ∉ b"), "!(a in b)");
    assert_eq!(ascii("x = a ∉ b"), "x = !(a in b)");
    assert_eq!(ascii("f(a ∉ b)"), "f(!(a in b))");
    // internal spacing is preserved (only the operator token and wrapping are spliced)
    assert_eq!(ascii("a  ∉  b"), "!(a  in  b)");
}

#[test]
fn tier3_broadcast_and_chaining_are_not_implemented() {
    for src in ["a .∉ b", "a .∈ b", "a ∉ b == c", "x < a ∉ b"] {
        let conv = convert(src, Mode::Ascii);
        assert_eq!(conv.output, src, "{src:?} must be left unchanged");
        assert_eq!(conv.tier3.len(), 1, "{src:?} must report one tier-3 site");
        assert!(
            matches!(conv.tier3[0].kind, Tier3Kind::NotImplemented),
            "{src:?} must be NotImplemented"
        );
    }
}

#[test]
fn prefix_and_partial_operator_calls_swap() {
    // prefix operator calls (`∈(a, b)`, the partial `∈(s)`) are the same function object as
    // their ASCII form, so they are tier-1 swaps — not the permanent-Irreducible error a
    // residual would give. `filter(∈(s), xs)` is idiomatic.
    assert_eq!(ascii("∈(a, b)"), "in(a, b)");
    assert_eq!(ascii("≤(a, b)"), "<=(a, b)");
    assert_eq!(ascii("filter(∈(s), xs)"), "filter(in(s), xs)");
    assert_eq!(pretty("<=(a, b)"), "≤(a, b)");
    assert!(convert("filter(∈(s), xs)", Mode::Ascii).tier3.is_empty());
    // prefix/partial `∉` cannot take the infix `!(…)` wrap (`!(in(s))` is invalid), so it
    // demotes rather than emitting a broken rewrite.
    for src in ["∉(a, b)", "∉(s)"] {
        let conv = convert(src, Mode::Ascii);
        assert_eq!(conv.output, src);
        assert!(matches!(conv.tier3[0].kind, Tier3Kind::NotImplemented));
    }
}

#[test]
fn strings_and_comments_are_untouched() {
    assert_eq!(pretty("# a <= b"), "# a <= b");
    assert_eq!(pretty("s = \"a <= b\""), "s = \"a <= b\"");
    // a glyph in a plain string has no output-preserving ASCII form
    let conv = convert("s = \"a ≤ b\"", Mode::Ascii);
    assert_eq!(conv.output, "s = \"a ≤ b\"");
    assert_eq!(conv.tier3.len(), 1);
    assert!(matches!(conv.tier3[0].kind, Tier3Kind::Irreducible));
}

#[test]
fn out_of_fence_greek_identifier_is_irreducible() {
    // a bound greek name needs an LSP rename (Decision #5), not a local swap; --ascii
    // reports it rather than silently leaving non-ASCII output.
    let conv = convert("α = 3", Mode::Ascii);
    assert_eq!(conv.output, "α = 3");
    assert_eq!(conv.tier3.len(), 1);
    assert!(matches!(conv.tier3[0].kind, Tier3Kind::Irreducible));
}

#[test]
fn ascii_is_total_when_fully_reducible() {
    assert!(convert("a ≤ b && c ∈ d", Mode::Ascii).tier3.is_empty());
    assert!(convert("a ∉ b", Mode::Ascii).tier3.is_empty());
}

#[test]
fn round_trip() {
    for src in ["a <= b", "a in b", "a .>= b", "a === b"] {
        assert_eq!(ascii(&pretty(src)), src);
    }
}
