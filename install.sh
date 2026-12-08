#!/usr/bin/env zsh
# REQ: cargo
# Build + install `canon` and its zsh completion. The symbol maps
# (data/symbols_*.json) are checked in and embedded at compile time; they are
# only regenerated here when missing (regeneration needs the `typst` binary).
set -euo pipefail
cd ${0:A:h}

for ext in typst latex; do
    [[ -f data/symbols_$ext.json ]] || ./data/symbols_$ext.json.py
done

cargo install --path . --locked   # → $CARGO_HOME/bin/canon

completion=$(git root)/config/zsh/completion/fpath/_canon
[[ -L $completion ]] || ln -s "$PWD/_canon" "$completion"
