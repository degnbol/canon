//! tree-sitter-julia AST inspector for developing the operator sweep:
//! `cargo run --example dump_jl -- '<src>'`
use tree_sitter::{Node, Parser};

fn walk(node: Node, src: &str, depth: usize) {
    let indent = "  ".repeat(depth);
    if node.child_count() == 0 {
        println!("{indent}{} {:?}", node.kind(), &src[node.byte_range()]);
    } else {
        println!("{indent}{}", node.kind());
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, src, depth + 1);
    }
}

fn main() {
    let src = std::env::args().nth(1).expect("pass a julia source string");
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_julia::LANGUAGE.into())
        .expect("load tree-sitter-julia grammar");
    let tree = parser.parse(&src, None).expect("parse");
    walk(tree.root_node(), &src, 0);
}
