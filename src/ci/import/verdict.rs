use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_yaml_ng::Value as Yaml;

use super::script::Step;
use super::{shell, yaml};

static READS_A_STEP: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"steps\.(\*|[A-Za-z_][\w-]*)\.(outcome|outputs)").ok());

static COMPARES: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"contains\(\s*steps\.\*\.outcome\s*,\s*'failure'\s*\)|steps\.([A-Za-z_][\w-]*)\.outcome\s*(!=|==)\s*'(success|failure)'",
    )
    .ok()
});

static FAILS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?m)(?:^|[;&|{()]|\bthen\b|\belse\b|\bdo\b)\s*(?:exit\s+["']?-?[1-9$]|(?:/usr)?(?:/bin/)?false\b|throw\b)|^\s*(?:\[|test )|setFailed\(|\bprocess\.exit\(\s*[^0)\s]|\bsys\.exit\(\s*[^0)\s]"#,
    )
    .ok()
});

static ENDS_IN_A_FAILURE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"^\s*(?:exit\s+["']?-?[1-9$]|(?:/usr)?(?:/bin/)?false\s*$|throw\b|core\.setFailed\(|process\.exit\(\s*[^0)\s]|sys\.exit\(\s*[^0)\s])"#,
    )
    .ok()
});

const OPEN: &[&str] = &["if", "for", "while", "until", "case"];
const CLOSE: &[&str] = &["fi", "done", "esac"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Verdict {
    MustPass(String),
    AllMustPass,
    Unclear(String),
}

pub(super) fn can_fail(script: &str) -> bool {
    FAILS.as_ref().is_some_and(|fails| fails.is_match(script))
}

fn first_word(part: &str) -> &str {
    part.split_whitespace().next().unwrap_or_default()
}

fn is_shown(part: &str) -> bool {
    matches!(first_word(part), "echo" | "printf" | "cat")
}

fn parts(script: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut end: Option<String> = None;
    for line in shell::joined(script).lines() {
        if let Some(mark) = &end {
            if line.trim() == mark {
                end = None;
            }
            continue;
        }
        end = line
            .split_once("<<")
            .filter(|(_, rest)| !rest.starts_with('<'))
            .map(|(_, rest)| {
                rest.trim_start_matches(['-', '~', ' ', '"', '\'', '\\'])
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect::<String>()
            })
            .filter(|mark| !mark.is_empty());
        parts.extend(line.split(';').map(str::to_owned));
    }
    parts
}

pub(super) fn always_fails(script: &str) -> bool {
    let Some(fails) = ENDS_IN_A_FAILURE.as_ref() else {
        return false;
    };
    let mut depth = 0_usize;
    let mut groups: Vec<usize> = Vec::new();
    for part in parts(script) {
        let mut rest = part.trim();
        while let Some(inside) = rest.strip_prefix("{ ").or_else(|| rest.strip_prefix('(')) {
            groups.push(0);
            rest = inside.trim_start();
        }
        while let Some((_, after)) = rest.split_once("&&").filter(|(first, _)| {
            is_shown(first) && !first.contains("||") && !after_is_a_choice(first, rest)
        }) {
            rest = after.trim_start();
        }
        if depth == 0 && fails.is_match(rest) {
            return true;
        }
        let first = first_word(rest);
        if CLOSE.contains(&first) {
            depth = depth.saturating_sub(1);
        }
        if rest.starts_with(['}', ')']) {
            depth = depth.saturating_sub(groups.pop().unwrap_or(1));
        }
        if OPEN.contains(&first) {
            depth += 1;
        } else if rest.ends_with(['{', '(']) || rest.contains("{ ") && !rest.contains('}') {
            let is_plain = matches!(rest, "{" | "(");
            depth += usize::from(!is_plain);
            groups.push(usize::from(!is_plain));
        }
    }
    false
}

fn after_is_a_choice(first: &str, whole: &str) -> bool {
    whole
        .get(first.len()..)
        .is_some_and(|rest| rest.contains("||"))
}

pub(super) fn set_by_a_step(condition: &str, steps: &[Step]) -> Option<String> {
    let mut names = condition.split("env.").skip(1).map(|rest| {
        rest.chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect::<String>()
    });
    names.find(|name| {
        let sets = format!("{name}=");
        steps
            .iter()
            .any(|step| step.run.contains("GITHUB_ENV") && step.run.contains(&sets))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Read {
    id: String,
    is_output: bool,
}

fn reads(text: &str) -> Vec<Read> {
    let read = |found: Captures<'_>| {
        let part = |index: usize| found.get(index).map(|part| part.as_str());
        Some(Read {
            id: part(1)?.to_owned(),
            is_output: part(2) == Some("outputs"),
        })
    };
    READS_A_STEP.as_ref().map_or_default(|pattern| {
        let mut found: Vec<Read> = Vec::new();
        for read in pattern.captures_iter(text).filter_map(read) {
            if !found.contains(&read) {
                found.push(read);
            }
        }
        found
    })
}

fn judged(read: &Read, is_clear: bool) -> Verdict {
    if !is_clear || read.is_output {
        return Verdict::Unclear(read.id.clone());
    }
    if read.id == "*" {
        Verdict::AllMustPass
    } else {
        Verdict::MustPass(read.id.clone())
    }
}

fn when_failed(condition: &str, has_failed: impl Fn(&str) -> bool) -> String {
    let answer = |found: &Captures<'_>| {
        let part = |index: usize| found.get(index).map(|part| part.as_str());
        let Some(id) = part(1) else {
            return "true".to_owned();
        };
        let is_wanted = (part(3) == Some("failure")) == has_failed(id);
        ((part(2) == Some("==")) == is_wanted).to_string()
    };
    COMPARES
        .as_ref()
        .map_or_default(|compares| compares.replace_all(condition, answer).into_owned())
}

fn by_condition(
    condition: &str,
    is_certain: bool,
    truth: impl Fn(&str) -> Option<bool>,
) -> Vec<Verdict> {
    let mut found: Vec<Verdict> = Vec::new();
    for read in reads(condition) {
        let alone = truth(&when_failed(condition, |id| id == read.id));
        let together = truth(&when_failed(condition, |_| true));
        if alone == Some(false) && together == Some(false) {
            continue;
        }
        let verdict = judged(&read, is_certain && alone == Some(true));
        if !found.contains(&verdict) {
            found.push(verdict);
        }
    }
    found
}

pub(super) fn outcome_in(text: &str) -> Option<String> {
    let read = reads(text).into_iter().find(|read| !read.is_output)?;
    Some(read.id)
}

fn does_work(run: &str) -> bool {
    const REPORTS: &[&str] = &[
        "", "cat", "cd", "cp", "curl", "date", "docker", "du", "echo", "env", "find", "gh", "git",
        "grep", "head", "jq", "ls", "mkdir", "printf", "ps", "sed", "sleep", "tail", "tar", "tee",
        "true", "zip",
    ];
    shell::commands(run)
        .iter()
        .filter_map(|command| command.words.first())
        .any(|word| !REPORTS.contains(&shell::program(word)))
}

fn block_of(parts: &[String]) -> String {
    let mut depth = 0_usize;
    let mut block = Vec::new();
    for part in parts {
        let first = first_word(part);
        depth += usize::from(OPEN.contains(&first));
        if CLOSE.contains(&first) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                break;
            }
        }
        block.push(part.as_str());
    }
    block.join("\n")
}

fn by_shell(script: &str, aliases: &[(String, Vec<Read>)]) -> Vec<Verdict> {
    let mut aliases = aliases.to_vec();
    let mut found = Vec::new();
    let parts = parts(script);
    for (at, part) in parts.iter().enumerate() {
        let mut here = reads(part);
        for (name, of) in &aliases {
            let is_read = super::script::mentions(part, name);
            here.extend(of.iter().filter(|_| is_read).cloned());
        }
        if here.is_empty() {
            continue;
        }
        let first = first_word(part);
        if let Some((name, _)) = shell::assignment(first) {
            aliases.push((name.to_owned(), here));
            continue;
        }
        let is_chosen = part.contains("&&") || part.contains("||");
        if (is_shown(part) || matches!(first, "gh" | "curl")) && !is_chosen {
            continue;
        }
        let is_clear = match first {
            "if" | "elif" => {
                let block = block_of(parts.get(at..).unwrap_or_default());
                let (_, inside) = block.split_once('\n').unwrap_or((part, ""));
                let sets = inside
                    .split_whitespace()
                    .any(|word| shell::assignment(word).is_some());
                let after = parts.get(at + 1..).unwrap_or_default().join("\n");
                if can_fail(inside) || sets {
                    here.len() < 2 || !part.contains("&&")
                } else if inside.contains("exit 0") && can_fail(&after) {
                    here.len() < 2 || !part.contains("||")
                } else {
                    continue;
                }
            }
            "test" | "for" | "case" => true,
            _ => first.starts_with(['[', '(', '{']) || here.len() == 1 && can_fail(part),
        };
        found.extend(here.iter().map(|read| judged(read, is_clear)));
    }
    found
}

pub(super) fn decided_by(step: &Yaml, truth: impl Fn(&str) -> Option<bool>) -> Vec<Verdict> {
    let is = |key: &str, wanted: &[&str]| {
        yaml::text(step, key).is_some_and(|text| wanted.contains(&text.as_str()))
    };
    let run = yaml::text(step, "run");
    let is_shell = run.is_some() && !is("shell", &["python", "pwsh", "powershell"]);
    let script = run
        .or_else(|| step.get("with").and_then(|with| yaml::text(with, "script")))
        .unwrap_or_default();
    if is("continue-on-error", &["true"]) {
        return Vec::new();
    }
    let condition = step.get("if").and_then(yaml::scalar).unwrap_or_default();
    if !can_fail(&script) {
        let may_fail = is_shell && does_work(&script) && outcome_in(&condition).is_some();
        return if may_fail {
            let mut found = by_condition(&condition, false, truth);
            found.retain(|_| !condition.contains(".outputs."));
            found
        } else {
            Vec::new()
        };
    }
    let mut found = by_condition(&condition, always_fails(&script), truth);
    let aliases: Vec<(String, Vec<Read>)> = yaml::entries(step.get("env"))
        .into_iter()
        .filter_map(|(name, value)| Some((name, reads(&yaml::scalar(value)?))))
        .filter(|(_, reads)| !reads.is_empty())
        .collect();
    if is_shell {
        found.extend(by_shell(&script, &aliases));
    } else {
        let mut all = reads(&script);
        all.extend(aliases.into_iter().flat_map(|(_, reads)| reads));
        let is_clear = all.len() == 1;
        found.extend(all.iter().map(|read| judged(read, is_clear)));
    }
    found.dedup();
    found
}

pub(super) fn tries_again(step: &Yaml, others: &[(String, String)]) -> Option<Verdict> {
    let run = yaml::text(step, "run")?;
    let condition = step.get("if").and_then(yaml::scalar)?;
    reads(&condition).into_iter().find_map(|read| {
        others
            .iter()
            .any(|(id, first)| *id == read.id && first.trim() == run.trim())
            .then_some(Verdict::MustPass(read.id))
    })
}

#[cfg(test)]
mod tests {
    use super::{Verdict, always_fails, by_condition, by_shell};

    #[test]
    fn a_script_that_always_fails() {
        for script in [
            "exit 1",
            "echo \"::error::lint failed\" && exit 1",
            "echo a; exit 1",
            "echo a\nexit -1",
            "{ echo a; exit 1; }",
            "{\n  echo a\n  exit 1\n}",
            "(exit 1)",
            "/bin/false",
            "cat <<EOF\nif this is red\nEOF\nexit 1",
            "if [ -f x ]; then\n  cat x\nfi\nexit 1",
        ] {
            assert!(always_fails(script), "{script}");
        }
        for script in [
            "echo a",
            "if [ -f x ]; then\n  exit 1\nfi",
            "test -f x || {\n  exit 1\n}",
            "test -f x && exit 1",
            "echo a && test -f x && exit 1",
            "fail() {\n  exit 1\n}\necho a",
            "for x in a b; do\n  exit 1\ndone",
            "exit 0",
        ] {
            assert!(!always_fails(script), "{script}");
        }
    }

    fn must(ids: &[&str]) -> Vec<Verdict> {
        ids.iter()
            .map(|id| Verdict::MustPass((*id).to_owned()))
            .collect()
    }

    #[test]
    fn a_condition_names_the_steps_that_must_pass() {
        let of = |text: &str| {
            by_condition(text, true, |text| {
                super::super::expr::condition(text, &super::super::expr::Scope::default())
            })
        };
        assert_eq!(of("steps.a.outcome == 'failure'"), must(&["a"]));
        assert_eq!(of("steps.a.outcome == 'success'"), must(&[]));
        assert_eq!(of("!(steps.a.outcome == 'success')"), must(&["a"]));
        for both in [
            "steps.a.outcome != 'success' || steps.b.outcome == 'failure'",
            "always() && (steps.a.outcome == 'failure' || steps.b.outcome == 'failure')",
            "!(steps.a.outcome == 'success' && steps.b.outcome == 'success')",
        ] {
            assert_eq!(of(both), must(&["a", "b"]), "{both}");
        }
        assert_eq!(
            of("contains(steps.*.outcome, 'failure')"),
            [Verdict::AllMustPass]
        );
        for unclear in [
            "steps.a.outcome == 'failure' && steps.b.outcome == 'failure'",
            "steps.a.outcome == 'failure' && steps.a.outputs.x == '1'",
            "steps.a.outputs.x == '1'",
            "github.ref == 'x' && steps.a.outcome == 'failure'",
        ] {
            let found = of(unclear);
            assert!(
                !found.is_empty() && found.iter().all(|v| matches!(v, Verdict::Unclear(_))),
                "{unclear}: {found:?}"
            );
        }
    }

    #[test]
    fn a_script_judges_the_steps_it_tests() {
        let summary = "echo \"Lint: ${{ steps.lint.outcome }}\"\nif [ \"${{ steps.unit.outcome }}\" = \"failure\" ]; then exit 1; fi";
        assert_eq!(by_shell(summary, &[]), must(&["unit"]));
        let kept = "A=${{ steps.a.outcome }}\nif [ \"$A\" != success ]; then\n  failed=1\nfi\nexit $failed";
        assert_eq!(by_shell(kept, &[]), must(&["a"]));
        let both = "[ \"${{ steps.a.outcome }}\" = success ] && [ \"${{ steps.b.outcome }}\" = success ] || exit 1";
        assert_eq!(by_shell(both, &[]), must(&["a", "b"]));
        let warns = "if [ \"${{ steps.a.outcome }}\" = failure ]; then\n  echo warning\nfi\nif [ \"${{ steps.b.outcome }}\" = failure ]; then\n  exit 1\nfi";
        assert_eq!(by_shell(warns, &[]), must(&["b"]));
        let leaves = "if [ \"${{ steps.a.outcome }}\" == success ]; then\n  echo ok\n  exit 0\nfi\necho failed\nexit 1";
        assert_eq!(by_shell(leaves, &[]), must(&["a"]));
        let cases = "case \"${{ steps.a.outcome }}\" in failure) exit 1 ;; esac";
        assert_eq!(by_shell(cases, &[]), must(&["a"]));
        let either = "if [ \"${{ steps.a.outcome }}\" = failure ] && [ \"${{ steps.b.outcome }}\" = failure ]; then exit 1; fi";
        assert!(
            by_shell(either, &[])
                .iter()
                .all(|v| matches!(v, Verdict::Unclear(_)))
        );
    }
}
