use std::collections::{BTreeMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::skipped::Skipped;
use crate::style::plural;

pub(crate) const VARIABLE: &str = "RASP_STRICT";
pub(crate) const SKIPPED_FILE: &str = "RASP_SKIPPED_FILE";
pub(crate) const REFUSED: &str = "strict mode: ";
const NAMED: usize = 20;
const WAY_OUT: &str =
    "to leave a file out on purpose, add it to `exclude` under [files] in rasp.toml";

pub(crate) fn requested(flag: bool, configured: bool) -> bool {
    flag || configured || environment()
}

fn environment() -> bool {
    crate::variables::is_on(VARIABLE)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gate {
    Open,
    Check,
    Strict,
}

impl Gate {
    pub(crate) const fn of(strict: bool, checks: bool) -> Self {
        match (strict, checks) {
            (true, _) => Self::Strict,
            (false, true) => Self::Check,
            (false, false) => Self::Open,
        }
    }
}

pub(crate) fn conclude(skipped: &[Skipped], gate: Gate, quiet: bool) -> Result<bool> {
    let fails = conclude_after(skipped, gate, quiet, false)?;
    Ok(fails || skipped.iter().any(Skipped::is_unparsed))
}

pub(crate) fn conclude_after(
    skipped: &[Skipped],
    gate: Gate,
    quiet: bool,
    has_failed: bool,
) -> Result<bool> {
    if skipped.is_empty() {
        return Ok(false);
    }
    tell_the_pipeline(skipped.len());
    if crate::variables::is_on("GITHUB_ACTIONS") {
        annotate(skipped)?;
    }
    let unexpected: Vec<Skipped> = skipped
        .iter()
        .filter(|file| !file.by_design)
        .filter(|file| gate == Gate::Strict || !file.passes_a_check())
        .cloned()
        .collect();
    let fails = gate != Gate::Open && !unexpected.is_empty();
    let is_news = !has_failed && unexpected.iter().any(|file| !file.said);
    if (fails || is_news) && !quiet {
        let mut err = rasp_write::stderr().lock();
        writeln!(
            err,
            "rasp: {}{} not checked: {}",
            if gate == Gate::Strict { REFUSED } else { "" },
            count_were(unexpected.len()),
            crate::style::visible(&crate::skipped::by_reason(&unexpected))
        )?;
        for file in unexpected.iter().take(NAMED) {
            let path = crate::style::visible(&file.path);
            let reason = crate::style::visible_but_colored(&file.reason);
            writeln!(err, "  {path}: {reason}")?;
        }
        if unexpected.len() > NAMED {
            writeln!(err, "  and {} more", unexpected.len() - NAMED)?;
        }
        writeln!(err, "{WAY_OUT}")?;
    }
    Ok(fails)
}

pub(crate) fn name_left_out<'a>(
    left_out: impl Iterator<Item = &'a Skipped>,
    root: &Path,
    named: &[PathBuf],
) -> Result<()> {
    let named: HashSet<String> = named
        .iter()
        .map(|path| crate::engine::relative(root, path))
        .collect();
    let left_out: Vec<&Skipped> = left_out
        .filter(|file| file.by_design && named.contains(&file.path))
        .collect();
    let mut err = rasp_write::stderr().lock();
    for file in left_out.iter().take(NAMED) {
        writeln!(
            err,
            "warning: {}",
            crate::style::visible(&format!("{} was not checked: {}", file.path, file.reason))
        )?;
    }
    if left_out.len() > NAMED {
        let more = plural(left_out.len() - NAMED, "more file");
        writeln!(err, "warning: {more} were not checked")?;
    }
    Ok(())
}

pub(crate) fn name_the_way_out() -> Result<()> {
    writeln!(rasp_write::stderr().lock(), "{WAY_OUT}")?;
    Ok(())
}

fn count_were(count: usize) -> String {
    let verb = if count == 1 { "was" } else { "were" };
    format!("{} {verb}", plural(count, "file"))
}

pub(crate) fn tell_the_pipeline(count: usize) {
    if let Some(file) = std::env::var_os(SKIPPED_FILE) {
        drop(std::fs::write(file, count.to_string()));
    }
}

fn annotate(skipped: &[Skipped]) -> Result<()> {
    let mut reasons: BTreeMap<String, Vec<&Skipped>> = BTreeMap::new();
    for file in skipped {
        reasons
            .entry(crate::skipped::kind(&file.reason).to_owned())
            .or_default()
            .push(file);
    }
    let mut err = rasp_write::stderr().lock();
    let mut reasons: Vec<_> = reasons.into_iter().collect();
    reasons.sort_by_key(|(_, files)| files.iter().all(|file| file.by_design));
    for (reason, files) in reasons {
        let first = files
            .first()
            .map_or_else(Default::default, |file| crate::style::visible(&file.path));
        writeln!(
            err,
            "::warning title=rasp::{}",
            escaped(&format!(
                "{} not checked: {reason} (for example {first})",
                count_were(files.len())
            ))
        )?;
    }
    Ok(())
}

fn escaped(text: &str) -> String {
    text.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_annotation_stays_on_one_line() {
        assert_eq!(escaped("50%\n::error::x"), "50%25%0A::error::x");
    }

    #[test]
    fn files_left_out_by_design_do_not_fail_a_strict_run() {
        let design = [
            Skipped::new("Cargo.lock", "lock file"),
            Skipped::by_design("a.js", "is listed in an ignore file"),
        ];
        assert!(!conclude(&design, Gate::Strict, true).unwrap_or(true));
        let other = [Skipped::new("a.sql", "is not SQL that sqruff can parse")];
        assert!(conclude(&other, Gate::Strict, true).unwrap_or(false));
        assert!(conclude(&other, Gate::Check, true).unwrap_or(false));
        assert!(!conclude(&other, Gate::Open, true).unwrap_or(true));
        for reason in [
            "could not be parsed as ansi SQL at line 1",
            "could not be read with certainty at line 1",
            "is not safe to format: MDX cannot read it: line 1",
            "holds code that does not parse",
        ] {
            let unparsed = [Skipped::new("a.sql", reason)];
            assert!(conclude(&unparsed, Gate::Open, true).unwrap_or(false));
        }
        let unsafe_to_format = "is not safe to format: it would change what MDX reads";
        let kept = [Skipped::new("a.mdx", unsafe_to_format)];
        assert!(!conclude(&kept, Gate::Open, true).unwrap_or(true));
        let owned = [Skipped::new(
            "a.swift",
            "belongs to SwiftFormat, which .swiftformat sets up",
        )];
        assert!(conclude(&owned, Gate::Strict, true).unwrap_or(false));
        assert!(!conclude(&owned, Gate::Check, true).unwrap_or(true));
    }
}
