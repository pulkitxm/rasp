use std::cmp::Reverse;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

use anyhow::Result;

use crate::diagnostic::Severity;
use crate::engine::Outcome;
use crate::style::plural;

const RULES: usize = 5;

pub(crate) fn print(root: &Path, linters: bool, out: &mut impl Write) -> Result<()> {
    let config = crate::config::load(root, None)?.config;
    let outcome = crate::agents::check(root, &config, Vec::new(), None, false)?;
    write!(out, "{}", describe(&outcome))?;
    if linters {
        writeln!(
            out,
            "`rasp lint` also runs the linters of the ecosystems above"
        )?;
    }
    Ok(())
}

fn describe(outcome: &Outcome) -> String {
    let found = &outcome.diagnostics;
    if found.is_empty() {
        return "`rasp` finds no problems here\n".to_owned();
    }
    let mut rules: HashMap<(Severity, &str), usize> = HashMap::new();
    for diagnostic in found {
        *rules
            .entry((diagnostic.severity, &diagnostic.rule))
            .or_default() += 1;
    }
    let errors = found
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let fixable = found.iter().filter(|d| d.fixable).count();
    let mut lines = vec![format!(
        "`rasp` finds {} and {} here:",
        plural(errors, "error"),
        plural(found.len() - errors, "warning"),
    )];
    let mut listed: Vec<_> = rules.into_iter().collect();
    listed.sort_by_key(|((severity, rule), count)| (Reverse(*severity), Reverse(*count), *rule));
    let rest = listed.len().saturating_sub(RULES);
    lines.extend(listed.iter().take(RULES).map(|((severity, rule), count)| {
        let level = if *severity == Severity::Error {
            "error"
        } else {
            "warning"
        };
        format!("  {rule}: {}", plural(*count, level))
    }));
    if rest > 0 {
        lines.push(format!("  and {} more", plural(rest, "rule")));
    }
    lines.push(match fixable {
        0 => "run `rasp` to see each one".to_owned(),
        _ => format!(
            "`rasp --fix` fixes {} of them; run `rasp` to see each one",
            crate::style::thousands(fixable)
        ),
    });
    lines.join("\n") + "\n"
}
