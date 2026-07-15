use std::cmp::Reverse;
use std::ops::Range;

/// A single byte-range replacement in the source.
pub struct Edit {
    pub range: Range<usize>,
    pub replacement: String,
}

/// Apply non-overlapping edits to `src`. Applied by descending start offset so
/// earlier ranges stay valid as later ones are spliced — the shared mechanism
/// every language module rewrites through.
pub fn splice(src: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by_key(|e| Reverse(e.range.start));
    let mut out = src.to_string();
    for e in edits {
        out.replace_range(e.range, &e.replacement);
    }
    out
}
