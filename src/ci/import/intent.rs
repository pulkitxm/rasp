use super::shell::program;

const PUBLISHES: &[&str] = &["deploy", "deployment", "publish", "push", "upload"];
const NOT: &[&str] = &["disable", "dry", "no", "skip", "without"];

fn tokens(word: &str) -> Vec<String> {
    let mut found = vec![String::new()];
    let mut was_lower = false;
    for c in word.chars() {
        let is_new = !c.is_ascii_alphanumeric() || c.is_ascii_uppercase() && was_lower;
        if is_new {
            found.push(String::new());
        }
        if c.is_ascii_alphanumeric()
            && let Some(last) = found.last_mut()
        {
            last.push(c.to_ascii_lowercase());
        }
        was_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
    }
    found.retain(|token| !token.is_empty());
    found
}

fn names_a_release(word: &str) -> bool {
    let tokens = tokens(word);
    let has = |wanted: &[&str]| tokens.iter().any(|token| wanted.contains(&token.as_str()));
    !has(NOT) && (has(PUBLISHES) || has(&["release"]))
}

pub(super) fn flag_publishes(words: &[String]) -> bool {
    let only_checks = words.iter().any(|word| word == "check");
    words.iter().any(|word| {
        if only_checks && word == "--deploy" {
            return false;
        }
        let (flag, value) = word.split_once('=').unwrap_or((word, ""));
        let tokens = tokens(flag);
        let has = |wanted: &[&str]| tokens.iter().any(|token| wanted.contains(&token.as_str()));
        flag.starts_with("--") && value != "false" && has(PUBLISHES) && !has(NOT)
    })
}

pub(super) fn runs_a_release(name: &str, rest: &[String]) -> bool {
    let verb = rest.iter().find(|word| !word.starts_with('-'));
    let verb = verb.map_or("", String::as_str);
    let is_a_runner = match name {
        "go" => matches!(verb, "run" | "tool"),
        "dart" | "dotnet" | "swift" | "bun" | "mix" => verb == "run",
        "yarn" => matches!(verb, "run" | "node"),
        "zig" => verb == "build",
        "nx" | "turbo" | "moon" | "lerna" | "deno" | "xcrun" => true,
        _ => false,
    };
    let mut skip = false;
    is_a_runner
        && rest.iter().any(|word| {
            let is_a_mode =
                std::mem::replace(&mut skip, matches!(word.as_str(), "-c" | "--configuration"));
            let value = match word.split_once('=') {
                Some((flag, value)) if flag.contains("target") || flag == "-t" => value,
                _ if word.starts_with('-') => return false,
                _ => word.as_str(),
            };
            !is_a_mode
                && value
                    .split([',', '/'])
                    .any(|part| names_a_release(part) && !part.starts_with('.'))
        })
}

pub(super) fn program_of_a_module(path: &str) -> Option<&str> {
    let (host, _) = path.split_once('/')?;
    let is_local = host.starts_with('.') || !host.contains('.');
    if is_local {
        return None;
    }
    let path = path.split('@').next().unwrap_or(path);
    let is_a_version = |part: &&str| {
        part.strip_prefix('v')
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
    };
    path.rsplit('/').find(|part| !is_a_version(part))
}

const READ_HISTORY: &[&str] = &[
    "buf breaking",
    "changelogen",
    "changeset",
    "cog",
    "commitizen",
    "commitlint",
    "convco",
    "cz",
    "danger",
    "danger-js",
    "diff-cover",
    "diff-quality",
    "git",
    "git-cliff",
    "gitleaks",
    "gitlint",
    "trufflehog",
];

const CHANGE_BY_THE_DAY: &[&str] = &[
    "advisories",
    "audit",
    "dependency-check",
    "dependencycheck",
    "deny",
    "govulncheck",
    "grype",
    "linkcheck",
    "lychee",
    "osv-scanner",
    "outdated",
    "safety",
    "semver-checks",
    "snyk",
    "trivy",
];

const COMPARES: &[&str] = &["affected", "against", "changed", "since", "ref", "rev"];

pub(super) fn reads_more_than_files(words: &[String]) -> bool {
    let Some(first) = words.first() else {
        return false;
    };
    let name = program(first);
    if name == "git" {
        return !words.iter().any(|word| word == "submodule");
    }
    if matches!(name, "curl" | "wget" | "date" | "dig" | "nc" | "ping")
        || matches!(name, "terraform" | "tofu") && words.iter().any(|word| word == "plan")
    {
        return true;
    }
    let given = || words.iter().skip(1).map(String::as_str);
    let reads_history = READ_HISTORY.iter().any(|known| {
        let mut parts = known.split(' ');
        parts.next() == Some(name) && parts.all(|part| given().any(|word| word == part))
    });
    let changes_by_the_day = || {
        words
            .iter()
            .map(|word| word.to_ascii_lowercase())
            .any(|word| {
                CHANGE_BY_THE_DAY.iter().any(|known| {
                    word == *known
                        || word.split([':', '-']).any(|part| part == *known)
                        || known.len() > 8 && word.contains(known)
                })
            })
    };
    let compares = || {
        given().any(|word| {
            let tokens = tokens(word.split('=').next().unwrap_or_default());
            let is_a_comparison = word.starts_with("--")
                && tokens
                    .iter()
                    .any(|token| COMPARES.contains(&token.as_str()));
            let names_a_commit = word.contains("origin/")
                || word.contains(".git#")
                || word.contains("...[")
                || word
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|part| part == "HEAD");
            is_a_comparison || names_a_commit || word == "affected"
        })
    };
    reads_history || changes_by_the_day() || compares()
}

#[cfg(test)]
mod tests {
    use super::{flag_publishes, program_of_a_module, reads_more_than_files, runs_a_release};

    fn split(command: &str) -> Vec<String> {
        command.split_whitespace().map(str::to_owned).collect()
    }

    fn releases(command: &str) -> bool {
        let words = split(command);
        let (name, rest) = words.split_first().unwrap();
        runs_a_release(name, rest) || flag_publishes(rest)
    }

    #[test]
    fn a_release_is_seen_wherever_it_is_named() {
        for command in [
            "nx affected --target=deploy --base=HEAD~1",
            "nx run-many --targets=build,deploy",
            "nx run-many -t=deploy",
            "go run ./cmd/deploy --env production",
            "go run mage.go docker:push",
            "go tool mage release",
            "bun run scripts/deploy.ts",
            "yarn node scripts/deploy.ts",
            "dart run tool/release.dart",
            "swift run deploy",
            "zig build deploy",
            "dotnet run --project build -- --target=Publish",
            "gradlew bootBuildImage --publishImage",
            "xcrun altool --upload-app",
        ] {
            assert!(releases(command), "{command}");
        }
        for command in [
            "go test ./release/...",
            "go run ./cmd/check",
            "swift run -c release app",
            "zig build -Drelease-safe",
            "nx affected --target=test",
            "goreleaser release --skip-publish",
            "x --push=false",
            "manage.py check --deploy",
            "cargo build --release",
        ] {
            assert!(!releases(command), "{command}");
        }
    }

    #[test]
    fn a_module_with_a_host_is_the_program_it_builds() {
        for (path, wanted) in [
            (
                "github.com/goreleaser/goreleaser/v2@latest",
                Some("goreleaser"),
            ),
            (
                "honnef.co/go/tools/cmd/staticcheck@v0.5.0",
                Some("staticcheck"),
            ),
            ("./cmd/check", None),
            ("cmd/check", None),
        ] {
            assert_eq!(program_of_a_module(path), wanted, "{path}");
        }
    }

    #[test]
    fn what_reads_history_or_a_database_is_never_cached() {
        for command in [
            "commitlint --from origin/main --to HEAD",
            "gitleaks detect --source .",
            "changeset status --since=main",
            "nx affected -t test",
            "turbo run test --affected",
            "turbo run test --filter=...[origin/main]",
            "lerna run test --since",
            "jest --changedSince=main",
            "vitest --changed",
            "golangci-lint run --new-from-rev=main",
            "buf breaking --against .git#branch=main",
            "govulncheck ./...",
            "mvn org.owasp:dependency-check-maven:check",
            "gradlew dependencyCheckAnalyze",
            "npm audit",
            "cargo deny check",
            "git diff",
            "curl -fsS http://localhost:8080/health",
            "wget -q example.com",
            "date +%Y",
            "terraform plan",
        ] {
            assert!(reads_more_than_files(&split(command)), "{command}");
        }
        for command in [
            "cargo test",
            "jest",
            "buf lint",
            "go vet ./...",
            "git submodule status",
        ] {
            assert!(!reads_more_than_files(&split(command)), "{command}");
        }
    }
}
