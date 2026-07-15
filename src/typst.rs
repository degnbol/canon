use crate::edit::{splice, Edit};
use crate::symbols::typst as map;
use crate::{Conversion, Mode, Tier3, Tier3Kind};
use std::ops::Range;
use typst_syntax::{parse, LinkedNode, SyntaxKind};

/// Canonicalize typst source. Currently the symbol sweep (math scope): name↔glyph
/// under `--pretty`/`--ascii`. Punctuation (text scope) is a separate future pass.
pub fn convert(src: &str, mode: Mode) -> Conversion {
    let root = parse(src);
    let mut edits = Vec::new();
    let mut equations = Vec::new();
    symbols(&LinkedNode::new(&root), false, mode, &mut edits, &mut equations);
    // --ascii is total-or-error: any non-ASCII the sweep didn't convert is a tier-3
    // site. --pretty carries no such obligation.
    let tier3 = match mode {
        Mode::Ascii => residuals(src, &edits, &equations),
        Mode::Pretty => Vec::new(),
    };
    Conversion { output: splice(src, edits), tier3 }
}

/// Walk the tree, rewriting name↔glyph only within `Equation` (math) scope, and
/// recording equation ranges so `residuals` can classify leftover non-ASCII by scope.
fn symbols(
    node: &LinkedNode,
    in_math: bool,
    mode: Mode,
    edits: &mut Vec<Edit>,
    equations: &mut Vec<Range<usize>>,
) {
    if node.kind() == SyntaxKind::Equation {
        equations.push(node.range());
    }
    let in_math = in_math || node.kind() == SyntaxKind::Equation;
    if in_math {
        match (mode, node.kind()) {
            // Forward name→glyph. A field access (`dot.triple`) is looked up whole;
            // its component idents are never visited (we don't recurse into it).
            (Mode::Pretty, SyntaxKind::MathFieldAccess | SyntaxKind::MathIdent) => {
                let name = node.get().full_text();
                if let Some(glyph) = map().forward.get(name.as_str()) {
                    edits.push(Edit { range: node.range(), replacement: glyph.clone() });
                }
                if node.kind() == SyntaxKind::MathFieldAccess {
                    return; // component idents are part of the matched name
                }
            }
            // Reverse glyph→name. A lone literal glyph is a `MathText` leaf whose text
            // is a reverse-map key; anything else non-ASCII is left for `residuals`.
            (Mode::Ascii, SyntaxKind::MathText) => {
                let text = node.get().full_text();
                if let Some(name) = map().reverse.get(text.as_str()) {
                    edits.push(Edit { range: node.range(), replacement: name.clone() });
                }
            }
            _ => {}
        }
    }
    for child in node.children() {
        symbols(&child, in_math, mode, edits, equations);
    }
}

/// Collect every maximal run of non-ASCII the sweep left unconverted as a tier-3 site
/// — the catch-all that makes `--ascii` total-or-error rather than best-effort. A run
/// inside math whose glyphs all have canonical names is a rewrite not yet built
/// (NotImplemented, e.g. `αβ` as one `MathIdent`); a prose glyph or a nameless glyph
/// has no output-preserving ASCII form (Irreducible).
fn residuals(src: &str, edits: &[Edit], equations: &[Range<usize>]) -> Vec<Tier3> {
    let covered = |pos: usize| edits.iter().any(|e| e.range.contains(&pos));
    let mut sites = Vec::new();
    let mut run: Option<(usize, String)> = None;
    let mut flush = |run: &mut Option<(usize, String)>| {
        if let Some((start, text)) = run.take() {
            let in_math = equations.iter().any(|r| r.contains(&start));
            let named = text.chars().all(|c| map().reverse.contains_key(&c.to_string()));
            let kind = if in_math && named {
                Tier3Kind::NotImplemented
            } else {
                Tier3Kind::Irreducible
            };
            sites.push(Tier3 { range: start..start + text.len(), text, kind });
        }
    };
    for (i, c) in src.char_indices() {
        if !c.is_ascii() && !covered(i) {
            run.get_or_insert((i, String::new())).1.push(c);
        } else {
            flush(&mut run);
        }
    }
    flush(&mut run);
    sites
}
