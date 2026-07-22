use canon::{latex::convert, Mode, Tier3Kind};

fn pretty(src: &str) -> String {
    convert(src, Mode::Pretty).output
}
fn ascii(src: &str) -> String {
    convert(src, Mode::Ascii).output
}

#[test]
fn forward_name_to_glyph() {
    assert_eq!(pretty(r"$\alpha$"), "$α$");
    assert_eq!(pretty(r"$\leq$"), "$≤$");
    assert_eq!(pretty(r"$\in$"), "$∈$");
    assert_eq!(pretty(r"$\rightarrow$"), "$→$");
    // de-facto aliases canonicalize to the same glyph
    assert_eq!(pretty(r"$\to$"), "$→$");
    assert_eq!(pretty(r"$\le$"), "$≤$");
}

#[test]
fn forward_in_every_math_scope() {
    assert_eq!(pretty(r"\[\alpha\]"), r"\[α\]");
    assert_eq!(
        pretty(r"\begin{equation}\alpha\end{equation}"),
        r"\begin{equation}α\end{equation}"
    );
}

#[test]
fn scope_is_math_only() {
    // preamble and prose commands named like symbols are untouched
    assert_eq!(pretty(r"\alpha and \leq here"), r"\alpha and \leq here");
    assert_eq!(pretty(r"prose $\alpha$ back"), "prose $α$ back");
}

#[test]
fn text_islands_in_math_are_not_converted() {
    // `\text`/`\mbox`/`\textrm`/`\emph` typeset their argument in text mode even inside
    // math — a glyph there is prose, so the sweep must skip it (`\alpha` is undefined in
    // text mode). Surrounding math still converts.
    assert_eq!(pretty(r"$\alpha \text{\beta}$"), r"$α \text{\beta}$");
    assert_eq!(pretty(r"$\mbox{\leq}$"), r"$\mbox{\leq}$");
    assert_eq!(pretty(r"$\alpha\emph{\gamma}$"), r"$α\emph{\gamma}$");
    // math-alphabet / structural commands keep math mode — their args DO convert
    assert_eq!(pretty(r"$\frac{\alpha}{\beta}$"), r"$\frac{α}{β}$");
    assert_eq!(pretty(r"$\mathrm{\alpha}$"), r"$\mathrm{α}$");
    // a nested `$…$` inside a text island re-enters math
    assert_eq!(pretty(r"$\text{a $\alpha$ b}$"), r"$\text{a $α$ b}$");

    // reverse: a glyph in a text island cannot become `\alpha`, so --ascii must not
    // convert it and must atomic-fail it as irreducible (no text-mode ASCII form)
    let t = convert(r"$\text{α}$", Mode::Ascii);
    assert_eq!(t.output, r"$\text{α}$");
    assert_eq!(t.tier3.len(), 1);
    assert!(matches!(t.tier3[0].kind, Tier3Kind::Irreducible));
}

#[test]
fn unknown_name_unchanged() {
    assert_eq!(pretty(r"$\king$"), r"$\king$");
    assert_eq!(pretty(r"$\alphabeta$"), r"$\alphabeta$");
}

#[test]
fn reverse_glyph_to_name() {
    assert_eq!(ascii("$α$"), r"$\alpha$");
    assert_eq!(ascii("$≤$"), r"$\leq$");
    assert_eq!(ascii("$→$"), r"$\rightarrow$");
    // a glued glyph run is one `word`; each glyph reverses, backslashes self-delimit
    assert_eq!(ascii("$α≤β$"), r"$\alpha\leq\beta$");
}

#[test]
fn reverse_pads_against_letter_fusion() {
    // a following ASCII letter would fuse into an undefined `\alphax`; pad it
    assert_eq!(ascii("$αx$"), r"$\alpha x$");
    // a digit or symbol ends the control word cleanly — no pad
    assert_eq!(ascii("$α5$"), r"$\alpha5$");
    // a preceding letter never fuses (the backslash delimits), so no leading pad
    assert_eq!(ascii("$xα$"), r"$x\alpha$");
}

#[test]
fn round_trip() {
    for src in [r"$\alpha$", r"$\rightarrow$", r"$\leq\beta$"] {
        assert_eq!(pretty(&ascii(&pretty(src))), pretty(src));
    }
}

#[test]
fn ascii_is_total_or_error() {
    // a fully-convertible file yields no tier-3 sites
    assert!(convert(r"$\alpha$ and $\beta$", Mode::Ascii)
        .tier3
        .is_empty());

    // a non-ASCII glyph in prose has no output-preserving ASCII form
    let prose = convert("café", Mode::Ascii);
    assert_eq!(prose.tier3.len(), 1);
    assert!(matches!(prose.tier3[0].kind, Tier3Kind::Irreducible));

    // a nameless math glyph is likewise irreducible
    let nameless = convert("$🍎$", Mode::Ascii);
    assert_eq!(nameless.tier3.len(), 1);
    assert!(matches!(nameless.tier3[0].kind, Tier3Kind::Irreducible));
}

#[test]
fn deny_list_asymmetry() {
    // forward refuses the ASCII-confusable capital (\Alpha↛Α)…
    assert_eq!(pretty(r"$\Alpha$"), r"$\Alpha$");
    // …but the reverse of the glyph is still available (Α→\Alpha)
    assert_eq!(ascii("$Α$"), r"$\Alpha$");
}
