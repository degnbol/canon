# canon

Behaviour-preserving source-form canonicalizer for Typst and LaTeX: symbol
name ↔ glyph, and punctuation. The language comes from the file extension.

```zsh
canon FILE                          # preview diff (default: --pretty)
canon --ascii -w FILE               # rewrite in place, everything ASCII
canon --stdin-filepath FILE < FILE  # stdin to stdout
```

`canon --help` lists all options.

## Install

Needs cargo.

```zsh
./install.sh   # cargo install --path . --locked
```

The symbol maps `data/symbols_*.json` are tracked and embedded at compile
time. `install.sh` regenerates a missing map, which needs the `typst` binary.

Zsh completion: put `_canon` on `fpath`.
