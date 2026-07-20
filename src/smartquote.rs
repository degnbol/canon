//! Verbatim port of typst's `SmartQuoter` (typst-library/src/text/smartquote.rs) and
//! the helpers its resolution reads, version-locked to **typst 0.15.0**. This is the
//! quote safety predicate: simulating it tells us what glyph an ASCII `'`/`"` re-renders
//! to, so a literal glyph is straightened only where the render provably round-trips.
//!
//! The resolver is a self-contained zero-lookahead state machine — *not* the layout/PDF
//! stack. It reproduces upstream **bugs included** (typst#7615): canon must predict
//! typst's *actual* render, not a corrected one. When bumping the typst pin, re-check
//! this ~50-line `quote` against upstream (the PDF oracle tests catch a drift).
//!
//! One deviation from upstream, both cosmetic: canon assumes the default (English) quote
//! set — it can't track `#set text(lang:…)` without dataflow analysis (out of fence) —
//! so the language table (`SmartQuotes::get`) is not ported; `open`/`close` return the
//! default glyphs directly, and `quote` returns a `char` (every default glyph is one
//! char) rather than upstream's `&str`.

/// A smart quote substitutor with zero lookahead.
#[derive(Debug, Clone)]
pub struct SmartQuoter {
    /// The amount of quotes that have been opened.
    depth: u8,
    /// Each bit indicates whether the quote at this nesting depth is a double.
    /// Maximum supported depth is thus 32.
    kinds: u32,
}

impl SmartQuoter {
    /// Start quoting.
    pub fn new() -> Self {
        Self { depth: 0, kinds: 0 }
    }

    /// Determine which smart quote to substitute given this quoter's nesting
    /// state and the character immediately preceding the quote. `before` is the
    /// last non-default-ignorable char of the rendered buffer so far (`None` at
    /// paragraph start). Mutates the nesting stack.
    pub fn quote(&mut self, before: Option<char>, double: bool) -> char {
        let opened = self.top();
        let before = before.unwrap_or(' ');

        // If we are after a number and haven't most recently opened a quote of
        // this kind, produce a prime. Otherwise, we prefer a closing quote.
        if before.is_numeric() && opened != Some(double) {
            return if double { '″' } else { '′' };
        }

        // If we have a single smart quote, didn't recently open a single
        // quotation, and are after an alphabetic char or an object (e.g. a
        // math equation), interpret this as an apostrophe.
        if !double && opened != Some(false) && (before.is_alphabetic() || before == '\u{FFFC}') {
            return '’';
        }

        // If the most recently opened quotation is of this kind and the
        // previous char does not indicate a nested quotation, close it.
        if opened == Some(double)
            && !before.is_whitespace()
            && !is_newline(before)
            && !is_opening_bracket(before)
        {
            self.pop();
            return close(double);
        }

        // Otherwise, open a new the quotation.
        self.push(double);
        open(double)
    }

    /// The top of our quotation stack. Returns `Some(double)` for the most
    /// recently opened quote or `None` if we didn't open one.
    fn top(&self) -> Option<bool> {
        self.depth
            .checked_sub(1)
            .map(|i| (self.kinds >> i) & 1 == 1)
    }

    /// Push onto the quotation stack.
    fn push(&mut self, double: bool) {
        if self.depth < 32 {
            self.kinds |= (double as u32) << self.depth;
            self.depth += 1;
        }
    }

    /// Pop from the quotation stack.
    fn pop(&mut self) {
        self.depth -= 1;
        self.kinds &= (1 << self.depth) - 1;
    }
}

impl Default for SmartQuoter {
    fn default() -> Self {
        Self::new()
    }
}

/// The default (English) opening quote.
fn open(double: bool) -> char {
    if double {
        '“'
    } else {
        '‘'
    }
}

/// The default (English) closing quote.
fn close(double: bool) -> char {
    if double {
        '”'
    } else {
        '’'
    }
}

/// Whether the character is an opening bracket, parenthesis, or brace.
fn is_opening_bracket(c: char) -> bool {
    matches!(c, '(' | '{' | '[')
}

/// Port of `typst_syntax::is_newline` (lexer.rs), which the resolver imports.
fn is_newline(c: char) -> bool {
    matches!(
        c,
        // Line Feed, Vertical Tab, Form Feed, Carriage Return.
        '\n' | '\x0B' | '\x0C' | '\r' |
        // Next Line, Line Separator, Paragraph Separator.
        '\u{0085}' | '\u{2028}' | '\u{2029}'
    )
}

/// Whether a codepoint is Unicode `Default_Ignorable_Code_Point`. Upstream
/// (`typst-library/src/text/mod.rs`) delegates to ICU; ported here as the
/// DerivedCoreProperties ranges (Unicode 16.0) to stay dependency-free. Used to
/// skip these when finding the `before` char that drives `quote`.
pub fn is_default_ignorable(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x034F | 0x061C
        | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180F
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F
        | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFF8
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A
        | 0xE0000..=0xE0FFF)
}
