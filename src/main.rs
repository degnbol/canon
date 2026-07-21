use canon::{convert, Conversion, Mode};
use clap::Parser;
use similar::TextDiff;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

/// Behaviour-preserving source-form canonicalizer: move source between equivalent
/// spellings (symbol name↔glyph, punctuation) toward a chosen form.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Semantic glyphs as unicode, punctuation ASCII. The default mode.
    /// This explicit flag exists so it can override an `--ascii` (last mode flag wins).
    #[arg(long, overrides_with = "ascii")]
    pretty: bool,

    /// Everything ASCII (symbol names, ASCII punctuation). Total-or-error.
    #[arg(long, overrides_with = "pretty")]
    ascii: bool,

    /// Rewrite the file in place. Default is a preview diff (writes nothing).
    #[arg(short = 'w', long)]
    write: bool,

    /// Read source from stdin, write result to stdout. The path is used for
    /// language detection only (mirrors prettier/ruff).
    #[arg(long, value_name = "FILE")]
    stdin_filepath: Option<PathBuf>,

    /// Permit render-changing quote normalization: correct mis-directed smart quotes
    /// that no behaviour-preserving rewrite can (typst#7615). Off by default. Composes
    /// with the mode. The only part of canon that is not behaviour-preserving.
    #[arg(long)]
    fix: bool,

    /// File to canonicalize (omit only with --stdin-filepath).
    file: Option<PathBuf>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mode = if cli.ascii { Mode::Ascii } else { Mode::Pretty };

    let (path, src, use_stdin) = match &cli.stdin_filepath {
        Some(path) => {
            let mut buf = String::new();
            if let Err(e) = io::stdin().read_to_string(&mut buf) {
                eprintln!("canon: reading stdin: {e}");
                return ExitCode::FAILURE;
            }
            (path.clone(), buf, true)
        }
        None => match &cli.file {
            Some(path) => match std::fs::read_to_string(path) {
                Ok(src) => (path.clone(), src, false),
                Err(e) => {
                    eprintln!("canon: {}: {e}", path.display());
                    return ExitCode::FAILURE;
                }
            },
            None => {
                eprintln!("canon: a FILE or --stdin-filepath is required");
                return ExitCode::FAILURE;
            }
        },
    };

    let Some(conv) = convert(&src, &path, mode, cli.fix) else {
        eprintln!("canon: unsupported file type: {}", path.display());
        return ExitCode::FAILURE;
    };

    // --ascii is total-or-error: any tier-3 site fails atomically (write nothing;
    // stdin emits nothing; preview still shows the would-be diff plus the sites).
    let has_tier3 = !conv.tier3.is_empty();
    if has_tier3 {
        report_tier3(&path, &src, &conv);
    }

    if use_stdin {
        if !has_tier3 {
            print!("{}", conv.output);
        }
    } else if cli.write {
        if !has_tier3 && conv.output != src {
            if let Err(e) = std::fs::write(&path, &conv.output) {
                eprintln!("canon: writing {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
        }
    } else {
        print_diff(&path, &src, &conv.output);
    }

    if has_tier3 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Emit tier-3 sites to stderr with their byte offset and reason.
fn report_tier3(path: &std::path::Path, src: &str, conv: &Conversion) {
    eprintln!("canon: {}: cannot produce total ASCII:", path.display());
    for t in &conv.tier3 {
        let line = src[..t.range.start].matches('\n').count() + 1;
        eprintln!("  line {line}: {:?} — {}", t.text, t.kind.message());
    }
}

/// Print a unified diff of the conversion to stdout (the default preview output).
fn print_diff(path: &std::path::Path, before: &str, after: &str) {
    if before == after {
        return;
    }
    let name = path.display().to_string();
    let diff = TextDiff::from_lines(before, after);
    let out = io::stdout();
    let mut w = out.lock();
    let _ = write!(w, "{}", diff.unified_diff().header(&name, &name));
}
