pub mod edit;
pub mod julia;
pub mod latex;
pub mod smartquote;
pub mod symbols;
pub mod typst;

use std::path::Path;

/// What transform to apply. The modes differ only on the semantic-glyph axis.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Semantic glyphs as unicode (α, ≤, ∈); punctuation ASCII. Best-effort.
    Pretty,
    /// Everything ASCII. Total-or-error (see `Tier3`).
    Ascii,
}

/// A site `--ascii` cannot make ASCII, split by user-actionability (see cli spec).
pub struct Tier3 {
    pub range: std::ops::Range<usize>,
    pub text: String,
    pub kind: Tier3Kind,
}

pub enum Tier3Kind {
    /// A behaviour-preserving rewrite exists in principle but isn't built yet.
    NotImplemented,
    /// No output-preserving ASCII form exists at all. Permanent.
    Irreducible,
}

impl Tier3Kind {
    pub fn message(&self) -> &'static str {
        match self {
            Tier3Kind::NotImplemented => "not yet supported",
            Tier3Kind::Irreducible => "no output-preserving ASCII form exists",
        }
    }
}

/// The result of a conversion: the rewritten source plus any `--ascii` tier-3
/// sites. Under `--ascii`, a non-empty `tier3` means the caller must fail
/// atomically (write nothing); under `--pretty` it is always empty.
pub struct Conversion {
    pub output: String,
    pub tier3: Vec<Tier3>,
}

/// Dispatch by file extension. `None` for an unknown extension. `fix` is the render-changing
/// quote opt-in (`--fix`); it composes with `mode`.
pub fn convert(src: &str, path: &Path, mode: Mode, fix: bool) -> Option<Conversion> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("typ") => Some(typst::convert(src, mode, fix)),
        Some("tex") => Some(latex::convert(src, mode)),
        Some("jl") => Some(julia::convert(src, mode)),
        _ => None,
    }
}

/// Collect every maximal run of non-ASCII the sweep left behind as an Irreducible tier-3
/// site — the residual pass that makes `--ascii` total-or-error. A byte is *accounted* if
/// it will be rewritten (covered by an edit) or is already reported as another tier-3 site;
/// whatever non-ASCII remains has no output-preserving ASCII form (nameless glyphs, prose,
/// out-of-fence identifiers). Shared by every language module's `--ascii` path.
pub fn irreducible_residuals(src: &str, accounted: impl Fn(usize) -> bool) -> Vec<Tier3> {
    let mut sites = Vec::new();
    let mut run: Option<(usize, String)> = None;
    let mut flush = |run: &mut Option<(usize, String)>| {
        if let Some((start, text)) = run.take() {
            sites.push(Tier3 {
                range: start..start + text.len(),
                text,
                kind: Tier3Kind::Irreducible,
            });
        }
    };
    for (i, c) in src.char_indices() {
        if !c.is_ascii() && !accounted(i) {
            run.get_or_insert((i, String::new())).1.push(c);
        } else {
            flush(&mut run);
        }
    }
    flush(&mut run);
    sites
}
