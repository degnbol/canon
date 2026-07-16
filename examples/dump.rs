//! typst-syntax AST inspector for developing the sweeps: `cargo run --example dump -- '<src>'`
use typst_syntax::{parse, SyntaxNode};

fn walk(node: &SyntaxNode, depth: usize) {
    let indent = "  ".repeat(depth);
    let text = node.leaf_text().to_string();
    if text.is_empty() {
        println!("{indent}{:?}", node.kind());
    } else {
        println!("{indent}{:?} {:?}", node.kind(), text);
    }
    for child in node.children() {
        walk(child, depth + 1);
    }
}

fn main() {
    let src = std::env::args().nth(1).expect("pass a typst source string");
    walk(&parse(&src), 0);
}
