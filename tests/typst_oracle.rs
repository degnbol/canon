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
        let out = convert(src, Mode::Pretty).output;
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
        let out = convert(src, Mode::Ascii).output;
        assert_ne!(out, src, "fixture should change: {src:?}");
        let before = render(src).expect("render before");
        let after = render(&out).expect("render after");
        assert_eq!(before, after, "render diverged for {src:?} -> {out:?}");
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
        let out = convert(src, Mode::Pretty).output;
        let before = render(src).expect("render before");
        let after = render(&out).expect("render after");
        assert_eq!(before, after, "render diverged for {src:?} -> {out:?}");
    }
}
