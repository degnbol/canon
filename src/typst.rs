use crate::edit::{splice, Edit};
use crate::smartquote::{is_default_ignorable, SmartQuoter};
use crate::symbols::typst as map;
use crate::{Conversion, Mode, Tier3, Tier3Kind};
use std::ops::Range;
use typst_syntax::{ast, parse, LinkedNode, SyntaxKind};

/// Canonicalize typst source. Disjoint conversions over one parse — they never touch the
/// same bytes: the symbol sweep (math scope, name↔glyph, mode-dependent), punctuation (text
/// scope, dash/ellipsis glyph→ASCII, both modes), and quotes (text scope, glyph→`"`/`'`
/// where a `SmartQuoter` simulation proves it re-renders identically). Under `--ascii` a
/// final pass respells every quote glyph the simulation left non-ASCII.
///
/// `fix` is the render-*changing* quote opt-in (`--fix`): it composes with `mode` and only
/// affects the quote residue — glyphs the simulation couldn't safely straighten are, where
/// their direction is a confident mistake, corrected to the right glyph (see `confident_fix`).
pub fn convert(src: &str, mode: Mode, fix: bool) -> Conversion {
    let root = parse(src);
    let node = LinkedNode::new(&root);
    let mut edits = Vec::new();
    let mut equations = Vec::new();
    let mut strings = Vec::new();
    symbols(
        &node,
        src,
        false,
        mode,
        &mut edits,
        &mut equations,
        &mut strings,
    );
    punct(&node, src, &mut edits);
    quotes(&node, src, mode, fix, &mut edits);
    // --ascii is total-or-error: respell every quote glyph the simulation didn't straighten,
    // then flag whatever non-ASCII remains as tier-3. --pretty carries no such obligation
    // and keeps unsafe/unreached glyphs literal.
    let tier3 = match mode {
        Mode::Ascii => {
            respell_remaining_quotes(&node, src, &mut edits);
            residuals(src, &edits, &equations, &strings)
        }
        Mode::Pretty => Vec::new(),
    };
    Conversion {
        output: splice(src, edits),
        tier3,
    }
}

/// Walk the tree, rewriting name↔glyph only within `Equation` (math) scope, and
/// recording equation and string ranges so `residuals` can classify leftover non-ASCII
/// by scope (a glyph in a `Str` is data, never a not-yet-built rewrite).
fn symbols(
    node: &LinkedNode,
    src: &str,
    in_math: bool,
    mode: Mode,
    edits: &mut Vec<Edit>,
    equations: &mut Vec<Range<usize>>,
    strings: &mut Vec<Range<usize>>,
) {
    if node.kind() == SyntaxKind::Equation {
        equations.push(node.range());
    }
    if node.kind() == SyntaxKind::Str {
        strings.push(node.range());
    }
    let in_math = in_math || node.kind() == SyntaxKind::Equation;
    if in_math {
        match (mode, node.kind()) {
            // Forward name→glyph. A field access (`dot.triple`) is looked up whole;
            // its component idents are never visited (we don't recurse into it).
            (Mode::Pretty, SyntaxKind::MathFieldAccess | SyntaxKind::MathIdent) => {
                let name = node.get().full_text();
                if let Some(glyph) = map().forward.get(name.as_str()) {
                    edits.push(Edit {
                        range: node.range(),
                        replacement: glyph.clone(),
                    });
                }
                if node.kind() == SyntaxKind::MathFieldAccess {
                    return; // component idents are part of the matched name
                }
            }
            // Reverse glyph→name. A lone literal glyph is a `MathText` leaf whose text
            // is a reverse-map key; anything else non-ASCII is left for `residuals`.
            // The name is a `MathIdent`, so it fuses with a neighbour that continues an
            // identifier or turns the name into a call: a trailing ident char (`dash10`),
            // a `.`+letter modifier (`dash.x`), a following `(` (an accent name like `dash`
            // is callable, so `dash(b)` applies the accent instead of rendering `–(b)`), or
            // a convertible glyph that itself becomes letters (`α–β`). Pad the name with a
            // space against any such neighbour; math ignores the space in layout. `$` fails
            // the predicate, so a boundary glyph (`$–$`) gets no space — a space just inside
            // `$…$` would flip inline to block math.
            (Mode::Ascii, SyntaxKind::MathText) => {
                let text = node.get().full_text();
                if let Some(name) = map().reverse.get(text.as_str()) {
                    let range = node.range();
                    let needs_pad = |c: char| {
                        c.is_ascii_alphanumeric() || c == '.' || c == '(' || !c.is_ascii()
                    };
                    let before = src[..range.start].chars().next_back();
                    let after = src[range.end..].chars().next();
                    let mut replacement = String::new();
                    if before.is_some_and(needs_pad) {
                        replacement.push(' ');
                    }
                    replacement.push_str(name);
                    if after.is_some_and(needs_pad) {
                        replacement.push(' ');
                    }
                    edits.push(Edit { range, replacement });
                }
            }
            _ => {}
        }
    }
    for child in node.children() {
        symbols(&child, src, in_math, mode, edits, equations, strings);
    }
}

/// Rewrite typographic punctuation to ASCII inside text (prose) scope, in both modes.
/// `Text` nodes are exactly content prose — math is `MathText`, code strings are `Str`,
/// comments are their own leaves — so restricting to `Text` protects those for free.
/// The one exception is raw (`` `…` ``/```` ```…``` ````), whose body is also `Text`; we
/// skip its subtree.
///
/// Only conversions decidable from immediate neighbours are done here; quotes need
/// paragraph-realization state and are handled by `quotes`.
fn punct(node: &LinkedNode, src: &str, edits: &mut Vec<Edit>) {
    if node.kind() == SyntaxKind::Raw {
        return; // raw body is `Text` but verbatim — never rewrite it
    }
    if node.kind() == SyntaxKind::Text {
        dashes_and_ellipsis(src, node.range(), edits);
    }
    for child in node.children() {
        punct(&child, src, edits);
    }
}

/// Push edits for en/em dashes and ellipses in the `Text` leaf at byte range `leaf` of
/// `src`. `leaf` locates the run scan; `src` supplies the *adjacent* bytes, which matter
/// because ASCII shorthands (`--`, `---`, `...`) parse as sibling `Shorthand` nodes, not
/// part of the leaf — so a glyph at a leaf edge can render as one run with an adjacent
/// shorthand's hyphens/dots. Both conversions round-trip only when no such merge occurs.
///
/// Ellipsis `…`→`...` reorders if a `.` precedes it (`.…`→`....` front-chunks to `….`),
/// so we skip it then; a following `.` is safe (the ellipsis stays at the front). Dashes
/// render from hyphen runs chunked greedily 3/2/1 (em `—` while ≥3 remain, then en `–`
/// for 2 or hyphen for 1); a glyph run reduces to its hyphen-weight in hyphens iff
/// re-chunking reproduces the exact glyph sequence *and* neither source-adjacent byte is
/// `-` (else the merged run re-chunks differently, e.g. `–--` = en+en → `----` = em+`-`).
/// Irreducible glyphs are left as-is (a tier-3b residual under `--ascii`).
fn dashes_and_ellipsis(src: &str, leaf: Range<usize>, edits: &mut Vec<Edit>) {
    let bytes = src.as_bytes();
    let before = |pos: usize| pos.checked_sub(1).map(|p| bytes[p]);
    let weight = |c: char| match c {
        '-' => Some(1),
        '–' => Some(2),
        '—' => Some(3),
        _ => None,
    };
    let chars: Vec<(usize, char)> = src[leaf.clone()].char_indices().collect();
    let base = leaf.start;
    let mut i = 0;
    while i < chars.len() {
        let (off, c) = chars[i];
        if c == '…' {
            i += 1;
            if before(base + off) != Some(b'.') {
                edits.push(Edit {
                    range: base + off..base + off + c.len_utf8(),
                    replacement: "...".into(),
                });
            }
        } else if let Some(w0) = weight(c) {
            let start = i;
            let mut total = w0;
            i += 1;
            while let Some(&(_, c)) = chars.get(i) {
                match weight(c) {
                    Some(w) => {
                        total += w;
                        i += 1;
                    }
                    None => break,
                }
            }
            let run: Vec<char> = chars[start..i].iter().map(|&(_, c)| c).collect();
            let (last_off, last_c) = chars[i - 1];
            let lo = base + chars[start].0;
            let hi = base + last_off + last_c.len_utf8();
            let touches_hyphen = before(lo) == Some(b'-') || bytes.get(hi) == Some(&b'-');
            if run.iter().any(|&c| c != '-') && !touches_hyphen && chunk(total) == run {
                edits.push(Edit {
                    range: lo..hi,
                    replacement: "-".repeat(total),
                });
            }
        } else {
            i += 1;
        }
    }
}

/// Typst's greedy hyphen-run chunking of `n` hyphens into dash glyphs.
fn chunk(mut n: usize) -> Vec<char> {
    let mut out = Vec::new();
    while n >= 3 {
        out.push('—');
        n -= 3;
    }
    match n {
        2 => out.push('–'),
        1 => out.push('-'),
        _ => {}
    }
    out
}

/// The four default (English) smart-quote glyphs canon converts, as `(double, open)`.
/// A glyph from a `#set text(lang:…)` set (`«»`, `„“`, …) is out of scope — matching
/// only these is what keeps the `SmartQuoter` simulation (which assumes the default set)
/// sound. `None` for any other char.
fn glyph_kind(c: char) -> Option<(bool, bool)> {
    match c {
        '“' => Some((true, true)),
        '”' => Some((true, false)),
        '‘' => Some((false, true)),
        '’' => Some((false, false)),
        _ => None,
    }
}

/// A quote occurrence in a paragraph's rendered stream. `glyph` is `Some` for a literal
/// smart-quote glyph (a conversion candidate); `None` for an existing ASCII `'`/`"`
/// (never rewritten, but it advances the quoter and so constrains nearby glyphs).
struct QToken {
    range: Range<usize>,
    /// `"` vs `'` — which quote kind drives the `SmartQuoter`.
    double: bool,
    glyph: Option<char>,
    /// The rendered char immediately preceding this quote (`None` = paragraph start).
    before: Option<char>,
    /// `before` came from a ref/link, whose rendered last char is document-global and so
    /// not locally decidable. Forces a glyph token unsafe (its straightened render can't
    /// be predicted; see `walk`).
    opaque: bool,
    /// The glyph this quote renders to in the *original* source — the target the
    /// converted paragraph must reproduce.
    target: char,
}

/// Straighten literal smart-quote glyphs to ASCII `'`/`"` where a per-paragraph
/// `SmartQuoter` simulation proves the ASCII re-renders the exact same glyph with no
/// downstream corruption (typst#7615). Every other glyph is kept literal — the
/// deterministic #7615 workaround under `--pretty`; under `--ascii` these are made ASCII by
/// `respell_remaining_quotes`, not here. Existing ASCII quotes are never rewritten.
///
/// The safe-straighten decision is pure simulation (mode-agnostic). `mode`/`fix` only shape
/// the residue: `fix` (`--fix`) corrects confident-mistake glyphs the simulation left
/// (render-*changing*), and `mode` picks the correction's spelling (literal glyph under
/// `--pretty`, `#(sym.quote.*)` under `--ascii`).
fn quotes(node: &LinkedNode, src: &str, mode: Mode, fix: bool, edits: &mut Vec<Edit>) {
    let mut walk = QuoteWalk {
        src,
        edits,
        mode,
        fix,
        quoter: SmartQuoter::new(),
        before: None,
        before_opaque: false,
        para: Vec::new(),
        poisoned: false,
    };
    walk.walk(node);
    walk.flush(); // the final paragraph (no trailing Parbreak)
}

/// Per-paragraph simulation state. The walk flattens each paragraph into `para` (a
/// rendered stream of `QToken`s), resetting `quoter`/`before` at every paragraph
/// boundary — exactly as typst's `collect` constructs one `SmartQuoter` per paragraph.
struct QuoteWalk<'a> {
    src: &'a str,
    edits: &'a mut Vec<Edit>,
    /// Output mode: picks the spelling of a `--fix` correction (literal glyph vs respell).
    mode: Mode,
    /// The render-changing quote opt-in (`--fix`): correct confident-mistake residue glyphs.
    fix: bool,
    quoter: SmartQuoter,
    before: Option<char>,
    /// Whether `before` came from a ref/link (its rendered last char is document-global).
    /// Set true when a ref/link renders; any concretely rendered char clears it.
    before_opaque: bool,
    para: Vec<QToken>,
    /// Set when the current paragraph contains a `#`-introduced code expression
    /// (a `FuncCall`, `#let`, `#if`, …). `#footnote[…]` (an object, own paragraph)
    /// and `#emph[…]` (inline, shares the quoter+stack) are indistinguishable
    /// locally, so a paragraph with any call straightens **nothing** — the
    /// conservative in-fence price.
    poisoned: bool,
}

impl QuoteWalk<'_> {
    /// End the current paragraph: decide + emit, then reset the quoter and context so the
    /// next paragraph simulates independently.
    fn boundary(&mut self) {
        self.flush();
        self.quoter = SmartQuoter::new();
        self.set_before(None);
    }

    /// Record the last rendered char, clearing the ref/link opacity flag: a concretely
    /// rendered char supersedes any upstream ref/link whose trailing glyph was
    /// document-global.
    fn set_before(&mut self, c: Option<char>) {
        self.before = c;
        self.before_opaque = false;
    }

    /// Walk markup in source order, tracking the `before` char (last rendered
    /// non-default-ignorable codepoint) and recording quote tokens. Each node
    /// contributes what it *renders to*, not its source spelling:
    /// - equations and block raw are objects → `\u{FFFC}` (equations) or a paragraph
    ///   boundary (block raw); the symbol sweep owns math, so neither is descended.
    /// - inline raw renders as text → its body's last non-ignorable char.
    /// - escapes/shorthands → their rendered char, subject to the default-ignorable rule
    ///   (`~`→NBSP sets `before`; `-?`→soft hyphen leaves it untouched).
    /// - `#`-introduced code (`FuncCall`, `#let`, …) poisons the paragraph and is not
    ///   descended (see `poisoned`); markup strong/emph flow inline and share the quoter.
    fn walk(&mut self, node: &LinkedNode) {
        match node.kind() {
            SyntaxKind::Parbreak => self.boundary(),
            SyntaxKind::Space => self.set_before(Some(' ')),
            SyntaxKind::Linebreak => self.set_before(Some('\n')),
            // An equation is always an object: it renders as one replacement char.
            SyntaxKind::Equation => self.set_before(Some('\u{FFFC}')),
            // A ref (`@label`) renders `[supplement] [number]`: the supplement (if any) is
            // ordinary local content, but the *number* renders after it and its last char
            // is document-global (a digit the source never shows). So descend first — a
            // supplement's own quotes resolve against the pre-ref `before` and straighten
            // normally — then mark `before` opaque, forcing a glyph *following* the ref
            // unsafe (`@sec's` renders a prime, not the source apostrophe). This does not
            // poison the paragraph: a ref doesn't advance the quoter stack.
            //
            // A bare `Link` needs no such marking: typst absorbs a following straight quote
            // into the URL and re-smartquotes it against the URL's own (source-visible) last
            // char, so straightening round-trips (verified, incl. a URL ending in a digit).
            SyntaxKind::Ref => {
                self.walk_children(node);
                self.before_opaque = true;
            }
            // Block raw is a standalone block (own paragraph); inline raw realises to
            // text, so its rendered contribution is its body's last non-ignorable char.
            SyntaxKind::Raw => match node.get().cast::<ast::Raw>() {
                Some(raw) if raw.block() => self.boundary(),
                Some(raw) => {
                    if let Some(c) = raw
                        .lines()
                        .rev()
                        .flat_map(|line| line.get().chars().rev())
                        .find(|&c| !is_default_ignorable(c))
                    {
                        self.set_before(Some(c));
                    }
                }
                None => self.set_before(Some('\u{FFFC}')),
            },
            // A heading / list item is its own paragraph for quote resolution.
            SyntaxKind::Heading
            | SyntaxKind::ListItem
            | SyntaxKind::EnumItem
            | SyntaxKind::TermItem => {
                self.boundary();
                self.walk_children(node);
                self.boundary();
            }
            SyntaxKind::SmartQuote => {
                let double = &self.src[node.range()] == "\"";
                let before = self.before;
                let target = self.quoter.quote(before, double);
                self.para.push(QToken {
                    range: node.range(),
                    double,
                    glyph: None,
                    before,
                    opaque: self.before_opaque,
                    target,
                });
                self.set_before(Some(target));
            }
            SyntaxKind::Text => self.text(node.range()),
            // Escape (`\"`, `\u{2013}`) and shorthand (`~`, `-?`, `--`) render to a single
            // char. Take the rendered char (not the source bytes) and apply `text()`'s
            // default-ignorable rule: `~`→NBSP updates `before`, `-?`→soft hyphen doesn't.
            SyntaxKind::Escape => {
                self.rendered_char(node.get().cast::<ast::Escape>().map(|e| e.get()))
            }
            SyntaxKind::Shorthand => {
                self.rendered_char(node.get().cast::<ast::Shorthand>().map(|s| s.get()))
            }
            _ => self.walk_children(node),
        }
    }

    /// Advance `before` past a node that renders to a single `char` (escape/shorthand),
    /// skipping default-ignorable codepoints exactly as `text()` does for prose chars.
    fn rendered_char(&mut self, c: Option<char>) {
        if let Some(c) = c.filter(|&c| !is_default_ignorable(c)) {
            self.set_before(Some(c));
        }
    }

    /// Walk a node's children, but poison the paragraph at any `#`-introduced code
    /// expression and skip its subtree. In markup, `#…` parses as a `Hash` leaf followed
    /// by one code node (`FuncCall`, `LetBinding`, …); descending would (a) let an inner
    /// `Parbreak` wrongly reset the outer quoter and (b) feed the call's quotes into the
    /// outer stack simulation — unsound, since an inline call (`#emph`) shares that stack
    /// but an object call (`#footnote`) does not, and canon can't tell them apart locally.
    fn walk_children(&mut self, node: &LinkedNode) {
        let mut skip_next = false;
        for child in node.children() {
            if skip_next {
                skip_next = false; // the code expression introduced by the preceding `#`
                continue;
            }
            if child.kind() == SyntaxKind::Hash {
                self.poisoned = true;
                skip_next = true;
                continue;
            }
            self.walk(&child);
        }
    }

    /// Scan a `Text` leaf char by char. Smart-quote glyphs are conversion candidates
    /// (they render as themselves and never advance the quoter, but are a later quote's
    /// `before`); every other non-ignorable char just updates `before`.
    fn text(&mut self, range: Range<usize>) {
        let base = range.start;
        for (off, c) in self.src[range].char_indices() {
            if let Some((double, _)) = glyph_kind(c) {
                self.para.push(QToken {
                    range: base + off..base + off + c.len_utf8(),
                    double,
                    glyph: Some(c),
                    before: self.before,
                    opaque: self.before_opaque,
                    target: c,
                });
                self.set_before(Some(c));
            } else if !is_default_ignorable(c) {
                self.set_before(Some(c));
            }
        }
    }

    /// Decide the straighten-set for the current paragraph and emit edits.
    fn flush(&mut self) {
        if self.para.is_empty() {
            self.poisoned = false;
            return;
        }
        // A poisoned paragraph (contains a `#`-call) straightens nothing — the render is
        // trivially preserved. It also fixes nothing under `--fix`: a call may share the
        // quoter stack, so no residue glyph's direction is confidently decidable.
        let poisoned = self.poisoned;
        let safe = if poisoned {
            vec![false; self.para.len()]
        } else {
            decide(&self.para)
        };
        // Outstanding open *double* quotes in the converted render, walked in order, so
        // `--fix` treats a boundary-adjacent closing double as mis-directed only when there
        // is genuinely nothing for it to close. Each token contributes the glyph it *renders*
        // — its `target`, unless `--fix` corrects it — so a correction that opens a double
        // (a flipped `”`→`“`) is itself counted for a later close.
        let mut open_doubles: u32 = 0;
        for (t, &safe) in self.para.iter().zip(&safe) {
            let mut rendered = t.target;
            if t.glyph.is_none() {
                // An existing ASCII quote is never rewritten.
            } else if safe {
                self.edits.push(Edit {
                    range: t.range.clone(),
                    replacement: if t.double { "\"" } else { "'" }.to_string(),
                });
            } else if self.fix && !poisoned {
                // Unsafe residue. Under `--fix`, correct a glyph whose direction is a confident
                // mistake — spelled as the literal glyph (`--pretty`) or its respell (`--ascii`).
                // Otherwise it is left as-is: `--pretty` keeps it literal, `--ascii` respells it
                // in the original direction via `respell_remaining_quotes`.
                if let Some(fixed) = confident_fix(t, open_doubles > 0) {
                    self.edits.push(Edit {
                        range: t.range.clone(),
                        replacement: match self.mode {
                            Mode::Pretty => fixed.to_string(),
                            Mode::Ascii => respell(fixed),
                        },
                    });
                    rendered = fixed;
                }
            }
            if let Some((true, open)) = glyph_kind(rendered) {
                open_doubles = if open {
                    open_doubles + 1
                } else {
                    open_doubles.saturating_sub(1)
                };
            }
        }
        self.para.clear();
        self.poisoned = false;
    }
}

/// The corrected glyph for a residue quote whose direction is typographically impossible in
/// its rendered context — a confident mistake `--fix` may correct (render-*changing*).
/// `None` where the source glyph is defensible and must stay literal: a closing single
/// (always an apostrophe — `’tis`, `don’t`), a quote after a digit (prime-vs-quote ambiguity,
/// `5’`) or an object (`\u{FFFC}`), and one abutting a ref/link (`opaque`: `before` is
/// document-global, not locally known). An opening glyph glued to content flips to closing
/// (`“word“`→`”`, `it‘s`→`’`); a closing double at a boundary with no open double outstanding
/// — nothing to close — flips to opening (`”word”`'s leading `”`→`“`). `open_double_outstanding`
/// is whether the converted render has an unclosed open double here: without it a legitimate
/// close after whitespace/bracket (`“a ”`, `“(”`) would be wrongly flipped.
fn confident_fix(t: &QToken, open_double_outstanding: bool) -> Option<char> {
    let (double, open) = glyph_kind(t.glyph?)?;
    if t.opaque {
        return None;
    }
    if t.before.is_some_and(|c| c.is_numeric() || c == '\u{FFFC}') {
        return None;
    }
    let before = t.before.unwrap_or(' '); // paragraph start reads as a boundary
    let at_boundary = before.is_whitespace() || matches!(before, '(' | '[' | '{');
    let illegitimate = if open {
        !at_boundary // openings belong after a boundary; glued to content → mis-directed
    } else if double {
        // a closing double at a boundary with nothing to close → mis-directed
        at_boundary && !open_double_outstanding
    } else {
        false // a closing single is always a legitimate apostrophe
    };
    illegitimate.then(|| glyph_for(double, !open))
}

/// The smart-quote glyph for a `(double, open)` classification — inverse of `glyph_kind`.
fn glyph_for(double: bool, open: bool) -> char {
    match (double, open) {
        (true, true) => '“',
        (true, false) => '”',
        (false, true) => '‘',
        (false, false) => '’',
    }
}

/// Choose which glyph tokens to straighten so that simulating the *converted* paragraph
/// reproduces every quote's original render. Interdependence is only through the quoter
/// stack: straightening a glyph makes it advance the stack (push/pop), which can corrupt
/// a later quote. Start optimistic (straighten every glyph except those with an opaque
/// `before` — abutting a ref/link, whose straightened render is not locally predictable),
/// simulate, and on the first mismatch drop the culprit straightening; repeat to a
/// fixpoint (the set only shrinks). Returns a per-token "safe to straighten" flag (always
/// false for ASCII tokens).
fn decide(para: &[QToken]) -> Vec<bool> {
    let mut set: Vec<bool> = para
        .iter()
        .map(|t| t.glyph.is_some() && !t.opaque)
        .collect();
    loop {
        let mut quoter = SmartQuoter::new();
        let mut bad = None;
        for (i, t) in para.iter().enumerate() {
            let advancing = t.glyph.is_none() || set[i];
            if !advancing {
                continue; // kept-literal glyph: no stack change, renders as itself
            }
            if quoter.quote(t.before, t.double) != t.target {
                bad = Some(i);
                break;
            }
        }
        let Some(i) = bad else { return set };
        // A straightened glyph that mis-renders is itself the culprit; a mis-rendering
        // ASCII token was corrupted by an earlier straightening (an ASCII token alone
        // always reproduces its original render), so drop the nearest one before it.
        let culprit = if para[i].glyph.is_some() {
            i
        } else {
            (0..i)
                .rev()
                .find(|&j| para[j].glyph.is_some() && set[j])
                .expect("mis-rendered ASCII token implies an earlier straightened glyph")
        };
        set[culprit] = false;
    }
}

/// Respell every quote glyph the `quotes` pass didn't straighten to `"`/`'` (`--ascii`
/// only) — this is where *all* `--ascii` respelling happens. Two kinds of glyph reach here:
/// reached-but-unsafe ones (`flush` kept them literal), and ones the simulation never
/// reached at all — inside a poisoned `#`-call (`#box[‘q’]`) or an opaque `Equation`, both
/// skipped wholesale by the walk. `#(sym.quote.*)` is exact and context-free (the same
/// glyph renders regardless of surrounding state), so no simulation is needed. Scope is
/// `Text` (prose/content), skipping `Raw`: a glyph in a code string (`Str`) is data, not
/// content, and has no such form, so it stays tier-3. A straightened glyph is covered by an
/// edit and skipped. Correctness rests on straighten candidates originating only from `Text`
/// leaves (they do — see `text`), so every un-straightened glyph is a `Text` char scanned here.
fn respell_remaining_quotes(node: &LinkedNode, src: &str, edits: &mut Vec<Edit>) {
    if node.kind() == SyntaxKind::Raw {
        return;
    }
    if node.kind() == SyntaxKind::Text {
        let range = node.range();
        for (off, c) in src[range.clone()].char_indices() {
            let pos = range.start + off;
            if glyph_kind(c).is_some() && !edits.iter().any(|e| e.range.contains(&pos)) {
                edits.push(Edit {
                    range: pos..pos + c.len_utf8(),
                    replacement: respell(c),
                });
            }
        }
    }
    for child in node.children() {
        respell_remaining_quotes(&child, src, edits);
    }
}

/// Respell an unsafe glyph as its exact `#sym.quote.*` markup (`--ascii`). Parenthesized
/// so it terminates cleanly against any following char and consumes no surrounding space,
/// unlike a bare `#sym.quote.…` (which eats a trailing space and needs a leading one).
fn respell(g: char) -> String {
    let (double, open) = glyph_kind(g).expect("respell called on a non-quote glyph");
    let lr = if open { "l" } else { "r" };
    let sd = if double { "double" } else { "single" };
    format!("#(sym.quote.{lr}.{sd})")
}

/// Collect every maximal run of non-ASCII the sweep left unconverted as a tier-3 site
/// — the catch-all that makes `--ascii` total-or-error rather than best-effort. A run
/// inside math *content* whose glyphs all have canonical names is a rewrite not yet built
/// (NotImplemented, e.g. `αβ` as one `MathIdent`); a prose glyph, a nameless glyph, or any
/// glyph inside a `Str` has no output-preserving ASCII form (Irreducible). The `Str` case
/// is why `named` alone can't decide reducibility: a quote glyph carries a `quote.*` name
/// but as string *data* (e.g. `$"“"$`) it has no `#sym.quote.*` form — string scope, not
/// the name, settles it.
fn residuals(
    src: &str,
    edits: &[Edit],
    equations: &[Range<usize>],
    strings: &[Range<usize>],
) -> Vec<Tier3> {
    let covered = |pos: usize| edits.iter().any(|e| e.range.contains(&pos));
    let mut sites = Vec::new();
    let mut run: Option<(usize, String)> = None;
    let mut flush = |run: &mut Option<(usize, String)>| {
        if let Some((start, text)) = run.take() {
            let in_string = strings.iter().any(|r| r.contains(&start));
            let in_math = equations.iter().any(|r| r.contains(&start));
            let named = text
                .chars()
                .all(|c| map().reverse.contains_key(&c.to_string()));
            let kind = if in_math && named && !in_string {
                Tier3Kind::NotImplemented
            } else {
                Tier3Kind::Irreducible
            };
            sites.push(Tier3 {
                range: start..start + text.len(),
                text,
                kind,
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
