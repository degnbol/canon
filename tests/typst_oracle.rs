//! Behaviour-preservation oracle: for each fixture, compile the source and its canon
//! output and assert the *rendered text* is identical (PDF text extraction — HTML export
//! is declared unstable by typst). Skips with a visible notice if `typst`/`pdftotext`
//! are absent, so it never fails on a machine lacking the toolchain.
use canon::{typst::convert, Mode};
use std::io::Write;
use std::process::{Command, Stdio};

/// Render typst `src` to plain text via `typst compile` + `pdftotext`, or `None` if the
/// toolchain is missing.
fn render(src: &str) -> Option<String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    // Unique per call: tests render concurrently, so a shared path would let equal-length
    // sources clobber each other's PDF.
    let dir = std::env::temp_dir();
    let pdf = dir.join(format!(
        "canon-oracle-{}.pdf",
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut child = Command::new("typst")
        .args(["compile", "-", pdf.to_str().unwrap(), "--format", "pdf"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    child.stdin.take().unwrap().write_all(src.as_bytes()).ok()?;
    if !child.wait().ok()?.success() {
        return None;
    }
    let out = Command::new("pdftotext")
        .args([pdf.to_str().unwrap(), "-"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).replace(['\n', ' '], "");
    let _ = std::fs::remove_file(&pdf); // temp cleanup — a stale leftover is harmless
    Some(text)
}

#[test]
fn conversions_preserve_rendered_text() {
    let fixtures = [
        "en–dash and em—dash, ellipsis… here.",
        "pure —— reduces to hyphens",
        "nested #strong[bold—text] and a caption",
        "= Heading—with dash",
        "end….", // ellipsis then period
    ];
    let Some(_) = render("probe") else {
        eprintln!("SKIP typst_oracle: `typst`/`pdftotext` not on PATH");
        return;
    };
    for src in fixtures {
        let out = convert(src, Mode::Pretty, false).output;
        assert_ne!(out, src, "fixture should change: {src:?}");
        let before = render(src).expect("render before");
        let after = render(&out).expect("render after");
        assert_eq!(before, after, "render diverged for {src:?} -> {out:?}");
    }
}

#[test]
fn ascii_reverse_padding_preserves_render() {
    // Reverse (`--ascii`) glyph→name inserts a `MathIdent`; without padding it fuses with
    // an adjacent ident char / glyph and fails to compile. These fixtures all fused (or
    // produced broken source) before the padding fix — assert the padded output still
    // compiles and renders identically. The `$–$`→`$dash$` block/inline invariant is NOT
    // here: pdftotext strips positioning, so it can't see the flip (unit test guards it).
    let fixtures = ["$5–10$", "$α–β$", "$≤≥$", "$–.x$", "$10–$", "$–(b)$"];
    let Some(_) = render("probe") else {
        eprintln!("SKIP typst_oracle: `typst`/`pdftotext` not on PATH");
        return;
    };
    for src in fixtures {
        let out = convert(src, Mode::Ascii, false).output;
        assert_ne!(out, src, "fixture should change: {src:?}");
        let before = render(src).expect("render before");
        let after = render(&out).expect("render after");
        assert_eq!(before, after, "render diverged for {src:?} -> {out:?}");
    }
}

#[test]
fn quote_conversions_preserve_rendered_text() {
    // Every quote rewrite — straighten (safe), keep-literal (#7615 unsafe), and --ascii
    // respell — must re-render the exact original glyphs. Covers safe pairs, nested,
    // apostrophes, prime-after-digit, object-before, mixed safe/unsafe, and paragraph
    // reset. Both modes.
    let fixtures = [
        "“x” and ‘y’",
        "“He said ‘hi’” ok",
        "don’t stop",
        "José’s car",
        "’tis the season", // leading apostrophe: unsafe, stays literal / respells
        "5’ and “q”",      // prime-after-digit apostrophe glyph stays literal
        "$x$’s value",     // object before → apostrophe
        "“x” ’tis “y”",    // mixed safe/unsafe in one paragraph
        "‘a’ ‘b’ ‘c’",
        "*bold “q”* and _em ‘s’_",
        "first ’tis\n\nsecond “ok”", // per-paragraph reset
        // typst#7615 triggers that must stay literal (--pretty) / respell (--ascii):
        "Jose\u{301}’s car", // decomposed é (e + U+0301) — the real #7615 trigger
        "(TNT)’s logo",      // apostrophe after `)` mis-resolves to opening
        "“’Tis some visitor,”", // jwodder: leading apostrophe inside a quotation
        // context modelled from the render, not source spelling:
        "word#footnote[’tis] here", // FuncCall poisons its paragraph (object, fresh para)
        "text #box[‘q’] end",       // FuncCall content block not descended
        "value `5`’ more",          // inline raw renders as text → numeric `before` (prime)
        "“~”",                      // shorthand renders NBSP → trailing quote opens
        "don-?’t stop",             // soft hyphen is default-ignorable → `before` untouched
        "say \\u{41}’s now",        // escape's rendered char ('A'), not its last byte ('}')
        // ref/link render a document-global char: a glyph abutting one stays literal.
        "#set heading(numbering: \"1.\")\n= H <sec>\n\nsee@sec’s work", // ref → digit → prime hazard
        "#set heading(numbering: \"1.\")\n= H <sec>\n\nsee @sec[x]’s", // supplement + trailing number
        "a ‘https://x.com’ b", // bare link: leading opens (safe), trailing kept
    ];
    let Some(_) = render("probe") else {
        eprintln!("SKIP typst_oracle: `typst`/`pdftotext` not on PATH");
        return;
    };
    for src in fixtures {
        for mode in [Mode::Pretty, Mode::Ascii] {
            let out = convert(src, mode, false).output;
            let before = render(src).expect("render before");
            let after = render(&out).expect("render after");
            assert_eq!(
                before, after,
                "render diverged ({mode:?}) for {src:?} -> {out:?}"
            );
        }
    }
}

#[test]
fn fix_corrects_misdirected_quotes_render() {
    // --fix is the one render-*changing* pass: it corrects mis-directed glyphs no
    // behaviour-preserving rewrite can. Assert the corrected output re-renders what a
    // known-correct spelling does — and that ambiguous apostrophe/prime cases are left
    // untouched (their render is unchanged). Each `(source, correct)`: `fix(source)` must
    // render identically to `correct`.
    let cases = [
        ("“word“", r#""word""#), // trailing open → close
        ("”word”", r#""word""#), // leading close → open
        ("it‘s", "it's"),        // open-single after a letter → apostrophe
        ("’tis", "’tis"),        // leading apostrophe: kept, render unchanged
        ("5’", "5’"),            // prime/quote ambiguity: kept
        // a closing double after whitespace/bracket with an open outstanding legitimately
        // closes it → kept, render unchanged (regression guard for the false-positive flip)
        ("“a ”", "“a ”"),
        ("“(”", "“(”"),
        ("“He said ‘hi’ ”", "“He said ‘hi’ ”"),
    ];
    let Some(_) = render("probe") else {
        eprintln!("SKIP typst_oracle: `typst`/`pdftotext` not on PATH");
        return;
    };
    for (src, correct) in cases {
        let want = render(correct).expect("render correct");
        for mode in [Mode::Pretty, Mode::Ascii] {
            let out = convert(src, mode, true).output;
            let after = render(&out).expect("render fix output");
            assert_eq!(
                after, want,
                "fix render diverged ({mode:?}) for {src:?} -> {out:?}"
            );
        }
    }
}

#[test]
fn adjacency_guards_hold_render() {
    // Hazards where a glyph abuts an ASCII shorthand and must NOT be reduced. Asserts
    // render-equality without requiring a change, so a regressed guard (which would
    // start converting these) is caught by the render divergence, not just a unit test.
    let hazards = ["a.…b", "a–--b", "a--–b"];
    let Some(_) = render("probe") else {
        eprintln!("SKIP typst_oracle: `typst`/`pdftotext` not on PATH");
        return;
    };
    for src in hazards {
        let out = convert(src, Mode::Pretty, false).output;
        let before = render(src).expect("render before");
        let after = render(&out).expect("render after");
        assert_eq!(before, after, "render diverged for {src:?} -> {out:?}");
    }
}
