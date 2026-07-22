use crate::edit::{splice, Edit};
use crate::{irreducible_residuals, Conversion, Mode, Tier3, Tier3Kind};
use tree_sitter::{Node, Parser};

/// Comparison operators with a 1:1 ASCII↔unicode token equivalent (Decision #5): each pair
/// is interchangeable as a single `operator` token with no binding and no scope. A leading
/// broadcast dot rides inside the token text and carries through the swap verbatim — except
/// `∈`↔`in`, whose ASCII form is the `in` keyword and has no infix broadcast spelling (`.in`
/// is invalid), so a dotted `∈` demotes to tier-3 (see `convert`).
const SWAPS: [(&str, &str); 5] = [
    ("<=", "≤"),
    (">=", "≥"),
    ("!=", "≠"),
    ("===", "≡"),
    ("in", "∈"),
];

/// The `operator`-node parents a comparison/membership token can legitimately sit under:
/// infix `binary_expression`, the `in`/`∈` of a `for i in x` binding, or a prefix
/// `call_expression` (`∈(a, b)`, the partial `∈(s)`). All are pure token-swap sites — the
/// `for … in` keyword is *not* excluded (same glyph swap, behaviour-preserving). Only infix
/// `∉` can take the tier-2 structural rewrite; prefix `∉` demotes (see `reverse_notin`).
const SCOPES: [&str; 3] = ["binary_expression", "for_binding", "call_expression"];

fn forward(ascii: &str) -> Option<&'static str> {
    SWAPS.iter().find(|(a, _)| *a == ascii).map(|(_, g)| *g)
}

fn reverse(glyph: &str) -> Option<&'static str> {
    SWAPS.iter().find(|(_, g)| *g == glyph).map(|(a, _)| *a)
}

/// Canonicalize julia operators: ASCII↔unicode token swaps inside comparison scope only
/// (Decision #5). `--pretty` rewrites `<=`→≤, `in`→∈, …; `--ascii` reverses them and
/// additionally rewrites the scalar membership negation `∉`→`!(a in b)` (tier-2). Broadcast
/// (`.∉`, `.∈`) and chained (`a ∉ b == c`) forms that need a structural rewrite not yet built
/// are reported as tier-3 NotImplemented; any other residual non-ASCII is Irreducible —
/// `--ascii` is total-or-error (see cli spec).
pub fn convert(src: &str, mode: Mode) -> Conversion {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_julia::LANGUAGE.into())
        .expect("load tree-sitter-julia grammar");
    let tree = parser
        .parse(src, None)
        .expect("tree-sitter always returns a tree");
    let mut edits = Vec::new();
    let mut deferred = Vec::new();
    operators(tree.root_node(), src, mode, &mut edits, &mut deferred);
    let tier3 = match mode {
        Mode::Ascii => {
            let mut sites = irreducible_residuals(src, |pos| {
                edits.iter().any(|e| e.range.contains(&pos))
                    || deferred.iter().any(|t: &Tier3| t.range.contains(&pos))
            });
            sites.append(&mut deferred);
            sites
        }
        Mode::Pretty => Vec::new(),
    };
    Conversion {
        output: splice(src, edits),
        tier3,
    }
}

/// Walk the tree, swapping each in-scope `operator` token per `mode`. Forward maps an ASCII
/// operator to its glyph; reverse maps the glyph back, demoting the two julia hazards
/// (broadcast `∈`, structural `∉`) to `deferred` tier-3 sites rather than emitting a fragile
/// rewrite. Strings and comments carry no `operator` nodes, so they are excluded for free.
fn operators(node: Node, src: &str, mode: Mode, edits: &mut Vec<Edit>, deferred: &mut Vec<Tier3>) {
    if node.kind() == "operator" && node.parent().is_some_and(|p| SCOPES.contains(&p.kind())) {
        let text = &src[node.byte_range()];
        let (dot, base) = match text.strip_prefix('.') {
            Some(rest) => (".", rest),
            None => ("", text),
        };
        match mode {
            Mode::Pretty => {
                if let Some(glyph) = forward(base) {
                    edits.push(Edit {
                        range: node.byte_range(),
                        replacement: format!("{dot}{glyph}"),
                    });
                }
            }
            Mode::Ascii if base == "∉" => reverse_notin(node, src, dot, edits, deferred),
            Mode::Ascii => {
                if let Some(ascii) = reverse(base) {
                    // `.∈` cannot become `.in` (a broadcast keyword is invalid); demote.
                    if base == "∈" && !dot.is_empty() {
                        deferred.push(not_implemented(node, text));
                    } else {
                        edits.push(Edit {
                            range: node.byte_range(),
                            replacement: format!("{dot}{ascii}"),
                        });
                    }
                }
            }
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        operators(child, src, mode, edits, deferred);
    }
}

/// Reverse the scalar membership negation `∉` to `!(LHS in RHS)` (tier-2), wrapping the whole
/// comparison so surrounding precedence is preserved. Fires only when the wrap cannot change
/// runtime meaning: `op` is infix (not the prefix/partial `∉(s)`, which `!(in(s))` can't
/// express), not broadcast (`.∉`), and its `binary_expression` neither nests inside another
/// `binary_expression` nor has a `binary_expression` left operand — either could be a
/// comparison chain (`a ∉ b == c`, `x < a ∉ b`) where `!(…)` diverges. (Correctness of the
/// wrap itself further rests on Assumption 1, `∉` == `Base.∉`; see julia.md.) Anything the
/// guard rejects is a tier-3 NotImplemented site — a safe rewrite exists but is not built.
fn reverse_notin(op: Node, src: &str, dot: &str, edits: &mut Vec<Edit>, deferred: &mut Vec<Tier3>) {
    let be = op.parent().expect("in-scope operator has a parent");
    let infix = be.kind() == "binary_expression";
    let left_is_binexpr = be.child(0).is_some_and(|c| c.kind() == "binary_expression");
    let nested = be.parent().is_some_and(|p| p.kind() == "binary_expression");
    if !dot.is_empty() || !infix || left_is_binexpr || nested {
        deferred.push(not_implemented(op, &src[op.byte_range()]));
        return;
    }
    edits.push(Edit {
        range: be.start_byte()..be.start_byte(),
        replacement: "!(".into(),
    });
    edits.push(Edit {
        range: op.byte_range(),
        replacement: "in".into(),
    });
    edits.push(Edit {
        range: be.end_byte()..be.end_byte(),
        replacement: ")".into(),
    });
}

/// A tier-3 site for an operator whose behaviour-preserving ASCII rewrite exists in principle
/// but is not yet built (broadcast membership, chained `∉`).
fn not_implemented(op: Node, text: &str) -> Tier3 {
    Tier3 {
        range: op.byte_range(),
        text: text.to_string(),
        kind: Tier3Kind::NotImplemented,
    }
}
