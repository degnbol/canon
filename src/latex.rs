use crate::edit::{splice, Edit};
use crate::symbols::latex as map;
use crate::{Conversion, Mode, Tier3, Tier3Kind};
use std::ops::Range;
use tree_sitter::{Node, Parser};

/// The math scopes: `$…$`, `\[…\]`, and equation-like environments. Symbol conversion
/// happens only inside these — preamble and prose `\alpha` are left untouched.
const MATH_ENVS: [&str; 3] = ["inline_formula", "displayed_equation", "math_environment"];

/// Text-escaping commands whose braced argument is typeset in *text* mode even inside a
/// math node (`\mbox{…}`, `\textrm{…}`, `\emph{…}`, …). A glyph there is prose, not a math
/// symbol, so the sweep must leave it alone — `\alpha` is undefined in text mode, so
/// converting would break the build. `\text` has its own grammar node (`text_mode`), handled
/// separately. Math-alphabet commands (`\mathrm`, `\mathbf`) and structural ones (`\frac`)
/// keep math mode and are deliberately absent — conversion inside them is render-identical
/// (verified by pixel-comparison), so their arguments must still convert.
const TEXT_ESCAPES: [&str; 14] = [
    r"\mbox", r"\hbox", r"\fbox", r"\textrm", r"\textbf", r"\textit", r"\textsf",
    r"\texttt", r"\textsc", r"\textnormal", r"\textup", r"\textmd", r"\textsl", r"\emph",
];

/// Whether `node` opens a text-mode island inside math: `\text{…}` (its own `text_mode`
/// node) or a text-escaping `generic_command` (`\mbox`, `\textrm`, …), identified by its
/// leading `command_name`. Its subtree leaves math scope; a nested `$…$` re-enters via
/// `MATH_ENVS`.
fn opens_text(node: Node, src: &str) -> bool {
    match node.kind() {
        "text_mode" => true,
        "generic_command" => node
            .child(0)
            .filter(|c| c.kind() == "command_name")
            .is_some_and(|c| TEXT_ESCAPES.contains(&&src[c.byte_range()])),
        _ => false,
    }
}

/// Canonicalize latex source: symbol name↔glyph inside math scope only — the direct
/// analogue of typst's symbol sweep. `--pretty` rewrites a `command_name` (`\alpha`) to its
/// glyph (α); `--ascii` reverses it, splicing `\alpha` back and padding a name against a
/// following letter that would fuse it into an undefined command (`αx`→`\alpha x`). Under
/// `--ascii` any non-ASCII the sweep cannot reduce is reported as tier-3 (total-or-error).
pub fn convert(src: &str, mode: Mode) -> Conversion {
    let mut parser = Parser::new();
    parser
        .set_language(&codebook_tree_sitter_latex::LANGUAGE.into())
        .expect("load tree-sitter-latex grammar");
    let tree = parser
        .parse(src, None)
        .expect("tree-sitter always returns a tree");
    let mut edits = Vec::new();
    symbols(tree.root_node(), src, false, mode, &mut edits);
    let tier3 = match mode {
        Mode::Ascii => residuals(src, &edits),
        Mode::Pretty => Vec::new(),
    };
    Conversion {
        output: splice(src, edits),
        tier3,
    }
}

/// Walk the tree, rewriting name↔glyph only within math scope. Forward looks up whole
/// `command_name` tokens (which carry their backslash — `\alpha`); reverse scans literal
/// glyph runs, which the grammar groups into a single `word` leaf (`α≤β` is one `word`).
/// A text-escape command (`\text`, `\mbox`, …) drops its subtree back out of math scope.
fn symbols(node: Node, src: &str, in_math: bool, mode: Mode, edits: &mut Vec<Edit>) {
    let in_math = !opens_text(node, src) && (in_math || MATH_ENVS.contains(&node.kind()));
    if in_math {
        match (mode, node.kind()) {
            (Mode::Pretty, "command_name") => {
                let name = &src[node.byte_range()];
                if let Some(glyph) = map().forward.get(name) {
                    edits.push(Edit {
                        range: node.byte_range(),
                        replacement: glyph.clone(),
                    });
                }
            }
            (Mode::Ascii, "word") => reverse_word(node.byte_range(), src, edits),
            _ => {}
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        symbols(child, src, in_math, mode, edits);
    }
}

/// Push reverse edits (glyph→`\name`) for every convertible glyph in the `word` leaf at
/// byte range `word` of `src`. A control word's backslash self-delimits it from the left,
/// so a preceding char never fuses; a *following* ASCII letter does (`\alphax` is one
/// undefined command), so pad a trailing space — invisible in math layout. A following
/// glyph is safe: it also becomes a `\name`, whose backslash breaks the run. A digit or
/// symbol ends the control word cleanly, so no pad. `src` (not the word slice) supplies the
/// neighbour, since the fusing letter may be the next sibling node.
fn reverse_word(word: Range<usize>, src: &str, edits: &mut Vec<Edit>) {
    let base = word.start;
    for (off, c) in src[word.clone()].char_indices() {
        let mut buf = [0u8; 4];
        if let Some(name) = map().reverse.get(c.encode_utf8(&mut buf) as &str) {
            let pos = base + off;
            let after = src[pos + c.len_utf8()..].chars().next();
            let mut replacement = name.clone();
            if after.is_some_and(|c| c.is_ascii_alphabetic()) {
                replacement.push(' ');
            }
            edits.push(Edit {
                range: pos..pos + c.len_utf8(),
                replacement,
            });
        }
    }
}

/// Collect every maximal run of non-ASCII the sweep left unconverted as a tier-3 site,
/// making `--ascii` total-or-error. Every glyph with a reverse name is spliced in place
/// (a `word` scan can always split a run), so whatever remains — a nameless math glyph or
/// any non-ASCII in prose/comments — has no output-preserving ASCII form: all Irreducible.
fn residuals(src: &str, edits: &[Edit]) -> Vec<Tier3> {
    let covered = |pos: usize| edits.iter().any(|e| e.range.contains(&pos));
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
        if !c.is_ascii() && !covered(i) {
            run.get_or_insert((i, String::new())).1.push(c);
        } else {
            flush(&mut run);
        }
    }
    flush(&mut run);
    sites
}
