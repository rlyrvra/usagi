//! cli/refresh.rs (v3.0)
//!
//! `usagi refresh`: re-syncs engine-managed files (USAGI.md, meta/usagi.lua,
//! .luarc.json) from the running engine version. The managed set is
//! `init::template_files()` filtered by `engine_managed` — one source of
//! truth shared with `usagi init`.
//!
//! Interactive by default ([y/N/a/q] per changed file); `--yes` overwrites
//! without prompting, `--dry-run` previews without writing. Without a
//! terminal on stdin, one of those flags is required.
//!
//! Never touches `main.lua` or `.gitignore`: user-owned after init.

use crate::init::{self, TemplateFile};
use crate::{Error, Result, msg};
use std::fs;
use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;

pub fn run(path: &str, yes: bool, dry_run: bool) -> Result<()> {
    let dir = Path::new(path);
    if !dir.is_dir() {
        return Err(Error::Cli(format!(
            "{} is not a directory; pass a project root.",
            dir.display()
        )));
    }
    if !yes && !dry_run && !std::io::stdin().is_terminal() {
        return Err(Error::Cli(
            "stdin is not a terminal; pass --yes to overwrite or --dry-run to preview.".into(),
        ));
    }
    let files: Vec<TemplateFile> = init::template_files()
        .into_iter()
        .filter(|t| t.engine_managed)
        .collect();
    let mut tally = Tally::default();
    let mut yes_to_all = yes;
    let stdin = std::io::stdin();
    let mut prompter = LinePrompter::new(stdin.lock());
    'outer: for tf in &files {
        let target = dir.join(tf.rel);
        match classify(&target, &tf.contents)? {
            Action::Identical => {
                msg::info!("{}: identical", tf.rel);
                tally.unchanged += 1;
            }
            Action::Missing => {
                if dry_run {
                    msg::info!("{}: would create", tf.rel);
                    tally.pending += 1;
                    continue;
                }
                let approve = if yes_to_all {
                    true
                } else {
                    match prompter.ask(&format!("create {}? [y/N/a/q]: ", tf.rel))? {
                        Decision::Yes => true,
                        Decision::No => false,
                        Decision::All => {
                            yes_to_all = true;
                            true
                        }
                        Decision::Quit => break 'outer,
                    }
                };
                if approve {
                    write_file(&target, &tf.contents)?;
                    msg::info!("created {}", tf.rel);
                    tally.created += 1;
                } else {
                    tally.skipped += 1;
                }
            }
            Action::Differs(_) => {
                if dry_run {
                    msg::info!("{}: would overwrite", tf.rel);
                    tally.pending += 1;
                    continue;
                }
                let approve = if yes_to_all {
                    true
                } else {
                    match prompter.ask(&format!("overwrite {}? [y/N/a/q]: ", tf.rel))? {
                        Decision::Yes => true,
                        Decision::No => false,
                        Decision::All => {
                            yes_to_all = true;
                            true
                        }
                        Decision::Quit => break 'outer,
                    }
                };
                if approve {
                    write_file(&target, &tf.contents)?;
                    msg::info!("wrote {}", tf.rel);
                    tally.written += 1;
                } else {
                    tally.skipped += 1;
                }
            }
        }
    }
    if dry_run {
        msg::info!(
            "dry-run: {} would change, {} unchanged",
            tally.pending,
            tally.unchanged
        );
    } else {
        msg::info!(
            "{} updated, {} created, {} unchanged, {} skipped",
            tally.written,
            tally.created,
            tally.unchanged,
            tally.skipped
        );
    }
    Ok(())
}

#[derive(Default)]
struct Tally {
    written: usize,
    created: usize,
    unchanged: usize,
    skipped: usize,
    pending: usize,
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Identical,
    Missing,
    Differs(String),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Decision {
    Yes,
    No,
    All,
    Quit,
}

fn classify(target: &Path, new_contents: &str) -> Result<Action> {
    if !target.exists() {
        return Ok(Action::Missing);
    }
    let existing = fs::read_to_string(target)
        .map_err(|e| Error::Cli(format!("reading {}: {e}", target.display())))?;
    if existing == new_contents {
        Ok(Action::Identical)
    } else {
        Ok(Action::Differs(existing))
    }
}

fn write_file(target: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| Error::Cli(format!("creating {}: {e}", parent.display())))?;
    }
    fs::write(target, contents)
        .map_err(|e| Error::Cli(format!("writing {}: {e}", target.display())))
}

/// Decision parser split off from the IO side so prompt logic is
/// unit-testable without mocking stdin.
fn parse_decision(line: &str) -> Option<Decision> {
    match line.trim() {
        "y" | "Y" | "yes" => Some(Decision::Yes),
        "" | "n" | "N" | "no" => Some(Decision::No),
        "a" | "A" | "all" => Some(Decision::All),
        "q" | "Q" | "quit" => Some(Decision::Quit),
        _ => None,
    }
}

struct LinePrompter<R: BufRead> {
    reader: R,
    buf: String,
}

impl<R: BufRead> LinePrompter<R> {
    fn new(reader: R) -> Self {
        Self {
            reader,
            buf: String::new(),
        }
    }
    fn ask(&mut self, prompt: &str) -> Result<Decision> {
        loop {
            let mut out = std::io::stdout().lock();
            let _ = write!(out, "{prompt}");
            let _ = out.flush();
            drop(out);
            self.buf.clear();
            let n = self
                .reader
                .read_line(&mut self.buf)
                .map_err(|e| Error::Cli(format!("reading prompt response: {e}")))?;
            if n == 0 {
                // EOF on stdin — treat as quit so we don't loop forever.
                return Ok(Decision::Quit);
            }
            if let Some(d) = parse_decision(&self.buf) {
                return Ok(d);
            }
            // Unknown input: re-prompt.
        }
    }
}

#[cfg(test)]
mod tests;
