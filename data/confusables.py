"""The shared visual-confusability deny-list for the symbol-map generators.

Codepoints confusable with a printable-ASCII char (Unicode confusables.txt ∩ ASCII):
forward-converting them is churn or ambiguity, not readability. This is the NET deny set
(basis minus keep-list) hard-coded at design time — confusables.txt is NOT a build
dependency. Keep-list (confusable but kept, so NOT below): lowercase greek alpha iota rho
sigma upsilon nu gamma, and times (×) — all distinct in a real math font and heavily used.

Imported by both `symbols_typst.json.py` and `symbols_latex.json.py` (the latex greek
forward sweep applies the same greek-capital twins). See specs/generator.md.
"""

DENY_FWD = set(
    "ΑΒΕΖΗΙΚΜΝΟΡΤΥΧ"  # greek ASCII-twin capitals -> A B E Z H I K M N O P T Y X
    "ο"               # lowercase omicron -> o
    "−"          # minus -> -
    "‒–—"  # figure/en/em dash -> -
    "∼"          # tilde ∼ -> ~
    "∗"          # ast ∗ -> *
    "∕⁄"    # division/fraction slash -> /
    "∖"          # setminus ∖ -> \
    "′"          # prime ′ -> '  (typst renders math ' as prime)
    "∶"          # ratio ∶ -> :
)
