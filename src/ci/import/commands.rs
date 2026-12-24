use super::script::{Lang, Step};

type Words = Vec<String>;

fn joined(script: &str) -> String {
    script.replace("\\\r\n", " ").replace("\\\n", " ")
}

fn commands(script: &str) -> Vec<Words> {
    let mut found = Vec::new();
    let mut words = Words::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut comment = false;
    let text = joined(script);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if comment {
            comment = c != '\n';
            if comment {
                continue;
            }
        }
        match (quote, c) {
            (Some(open), _) if c == open => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            (None, '#') if word.is_empty() => comment = true,
            (None, '$') if chars.peek() == Some(&'(') => {
                _ = chars.next();
                end_command(&mut found, &mut words, &mut word);
            }
            (None, '\n' | ';' | '|' | '&' | '(' | ')' | '`') => {
                end_command(&mut found, &mut words, &mut word);
            }
            (None, _) if c.is_whitespace() => end_word(&mut words, &mut word),
            _ => word.push(c),
        }
    }
    end_command(&mut found, &mut words, &mut word);
    found
}

fn end_word(words: &mut Words, word: &mut String) {
    if !word.is_empty() {
        words.push(std::mem::take(word));
    }
}

const PREFIXES: &[&str] = &[
    "if", "then", "else", "elif", "while", "until", "do", "!", "{", "time", "exec", "command",
    "env", "nohup", "xvfb-run", "npx", "bunx", "uvx", "pnpx",
];

fn end_command(found: &mut Vec<Words>, words: &mut Words, word: &mut String) {
    end_word(words, word);
    let command: Words = std::mem::take(words)
        .into_iter()
        .skip_while(|word| {
            let is_assignment = word.split_once('=').is_some_and(|(name, _)| {
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
            is_assignment || PREFIXES.contains(&word.as_str())
        })
        .collect();
    if !command.is_empty() {
        found.push(command);
    }
}

struct Risk {
    programs: &'static [&'static str],
    any: &'static [&'static str],
    why: &'static str,
}

const PUBLISHES: &str = "publishes or deploys";
const SYSTEM: &str = "changes the system, install what it needs yourself";
const TOOLCHAIN: &str = "changes which toolchain is installed";
const TOOL: &str = "installs a tool, install it yourself";
const CLEANS: &str = "throws away what the build has cached";
const INSTALLS: &[&str] = &[SYSTEM, TOOLCHAIN, TOOL, CLEANS];
const WORK_TREE: &str = "changes the git repository or its settings";

const RISKS: &[Risk] = &[
    Risk {
        programs: &[
            "npm",
            "pnpm",
            "yarn",
            "bun",
            "lerna",
            "changeset",
            "cargo",
            "poetry",
            "uv",
            "flit",
            "hatch",
            "pdm",
            "gem",
            "mvn",
            "mvnw",
            "gradle",
            "gradlew",
            "dotnet",
            "nuget",
            "dart",
            "flutter",
            "nx",
            "turbo",
            "rush",
            "vsce",
            "ovsx",
            "make",
            "just",
            "task",
            "mix",
        ],
        any: &[
            "publish",
            "unpublish",
            "deploy",
            "push",
            "release",
            "dist-tag",
            "publishToMavenCentral",
            "publishPlugins",
            "hex.publish",
            "nuget",
        ],
        why: PUBLISHES,
    },
    Risk {
        programs: &["docker", "podman", "buildah"],
        any: &["push", "--push", "login"],
        why: PUBLISHES,
    },
    Risk {
        programs: &["helm", "crane", "cosign", "skopeo"],
        any: &[
            "push",
            "login",
            "copy",
            "sign",
            "install",
            "upgrade",
            "uninstall",
        ],
        why: PUBLISHES,
    },
    Risk {
        programs: &["twine"],
        any: &["upload"],
        why: PUBLISHES,
    },
    Risk {
        programs: &[
            "terraform",
            "tofu",
            "terragrunt",
            "pulumi",
            "cdk",
            "serverless",
            "sls",
            "sst",
        ],
        any: &["apply", "destroy", "up", "deploy", "import", "remove"],
        why: PUBLISHES,
    },
    Risk {
        programs: &[
            "semantic-release",
            "release-it",
            "kubectl",
            "aws",
            "gcloud",
            "gsutil",
            "az",
            "fly",
            "flyctl",
            "vercel",
            "netlify",
            "wrangler",
            "firebase",
            "heroku",
            "gh",
            "glab",
            "hub",
            "ssh",
            "scp",
            "sftp",
            "rsync",
            "ansible-playbook",
            "eas",
            "fastlane",
            "gh-pages",
            "surge",
            "railway",
            "sentry-cli",
        ],
        any: &[],
        why: PUBLISHES,
    },
    Risk {
        programs: &["goreleaser"],
        any: &["release", "publish"],
        why: PUBLISHES,
    },
    Risk {
        programs: &[
            "codecov",
            "coveralls",
            "codacy-coverage-reporter",
            "sonar-scanner",
            "percy",
        ],
        any: &[],
        why: "uploads results to a service",
    },
    Risk {
        programs: &[
            "sudo",
            "doas",
            "apt",
            "apt-get",
            "yum",
            "dnf",
            "apk",
            "pacman",
            "zypper",
            "brew",
            "port",
            "choco",
            "winget",
            "scoop",
            "snap",
            "systemctl",
            "service",
            "launchctl",
            "chown",
            "mount",
            "useradd",
            "xcode-select",
            "corepack",
            "shutdown",
            "reboot",
            "security",
            "defaults",
        ],
        any: &[],
        why: SYSTEM,
    },
    Risk {
        programs: &["npm", "pnpm", "yarn", "bun"],
        any: &["-g", "--global", "global", "login", "adduser"],
        why: SYSTEM,
    },
    Risk {
        programs: &[
            "npm", "pnpm", "yarn", "bun", "pip", "pip3", "poetry", "bundle",
        ],
        any: &["config", "set-version"],
        why: "changes the settings of a tool",
    },
    Risk {
        programs: &[
            "rustup", "nvm", "fnm", "pyenv", "rbenv", "asdf", "mise", "sdk", "volta",
        ],
        any: &[],
        why: TOOLCHAIN,
    },
    Risk {
        programs: &["cargo"],
        any: &["clean"],
        why: CLEANS,
    },
    Risk {
        programs: &["cargo", "go", "pipx", "gem"],
        any: &["install", "binstall"],
        why: TOOL,
    },
];

const RUNS_RASP: &str = "already runs a rasp pipeline";

fn removes_too_much(words: &[String]) -> bool {
    words
        .iter()
        .skip(1)
        .filter(|word| !word.starts_with('-'))
        .any(|target| {
            let target = target.trim_end_matches('/');
            target.is_empty()
                || matches!(target, "." | "*" | "./*" | ".git" | "~")
                || target.starts_with(['/', '~', '$', '%', '\\'])
                || target.contains("..")
                || target.get(1..2) == Some(":")
        })
}

fn program(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name.strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".cmd"))
        .or_else(|| name.strip_suffix(".bat"))
        .unwrap_or(name)
}

fn risk_of(words: &[String]) -> Option<&'static str> {
    let name = program(words.first()?);
    let rest = words.get(1..).unwrap_or_default();
    if name == "rasp" {
        let is_pipeline = matches!(rest.first().map(String::as_str), Some("run" | "ci"));
        return is_pipeline.then_some(RUNS_RASP);
    }
    if name == "git" {
        return changes_git(words).then_some(WORK_TREE);
    }
    if matches!(name, "rm" | "rmdir" | "del" | "Remove-Item") && removes_too_much(words) {
        return Some("deletes files outside a named folder of the project");
    }
    if rest
        .iter()
        .any(|word| matches!(word.as_str(), "--dry-run" | "--snapshot"))
    {
        return None;
    }
    let is_risky = |risk: &&Risk| {
        let hits = |word: &String| {
            risk.any.iter().any(|wanted| {
                word == wanted
                    || word.split([':', '-', '_']).any(|part| part == *wanted)
                        && !word.starts_with('-')
                        && !word.contains(['/', '.', '='])
            })
        };
        risk.programs.contains(&name) && (risk.any.is_empty() || rest.iter().any(hits))
    };
    RISKS.iter().find(is_risky).map(|risk| risk.why)
}

const READS_GIT: &[&str] = &[
    "diff",
    "status",
    "log",
    "rev-parse",
    "ls-files",
    "show",
    "describe",
    "grep",
    "submodule",
    "merge-base",
    "cat-file",
    "rev-list",
    "shortlog",
    "version",
    "--version",
];

fn changes_git(words: &[String]) -> bool {
    let mut rest = words.iter().skip(1).map(String::as_str);
    while let Some(word) = rest.next() {
        match word {
            "-C" | "-c" => _ = rest.next(),
            "--no-pager" => {}
            verb => return !READS_GIT.contains(&verb),
        }
    }
    false
}

const BLOCKS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "{",
    "}", "function",
];

pub(super) fn without_installs(script: &str) -> (String, Vec<String>) {
    let is_flat = !script.contains("<<")
        && !script.contains("\\\n")
        && !script.contains("\\\r\n")
        && script.lines().all(|line| {
            let starts_a_block = line
                .split_whitespace()
                .next()
                .is_some_and(|word| BLOCKS.contains(&word));
            let has_open_quote = ['\'', '"', '`']
                .iter()
                .any(|quote| line.matches(*quote).count() % 2 == 1);
            !starts_a_block
                && !has_open_quote
                && !line.contains("() {")
                && !line.trim_end().ends_with(['|', '&', '('])
        });
    let mut dropped = Vec::new();
    if !is_flat {
        return (script.to_owned(), dropped);
    }
    let kept: Vec<&str> = script
        .lines()
        .filter(|line| {
            let found = commands(line);
            let only_installs = !found.is_empty()
                && found
                    .iter()
                    .all(|words| risk_of(words).is_some_and(|why| INSTALLS.contains(&why)));
            if only_installs {
                dropped.extend(risk(line));
            }
            !only_installs
        })
        .collect();
    (kept.join("\n"), dropped)
}

pub(super) fn risk(script: &str) -> Option<String> {
    let text = joined(script);
    let pipes_download_to_shell = text.lines().any(|line| {
        let mut parts = line.split('|').map(str::trim);
        let downloads = parts
            .next()
            .is_some_and(|first| first.contains("curl ") || first.contains("wget "));
        downloads
            && parts.any(|part| {
                let first = part.split_whitespace().find(|word| *word != "sudo");
                matches!(
                    first.map(program),
                    Some("sh" | "bash" | "zsh" | "python" | "python3" | "node")
                )
            })
    });
    if pipes_download_to_shell {
        return Some("runs a script from the network, install what it needs yourself".to_owned());
    }
    commands(script).iter().find_map(|words| {
        let why = risk_of(words)?;
        let shown: Vec<&str> = words.iter().take(4).map(String::as_str).collect();
        Some(format!("`{}` {why}", shown.join(" ")))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Install {
    pub(super) command: String,
    pub(super) dir: Option<String>,
    pub(super) family: &'static str,
}

const MANAGERS: &[(&str, &[&str], &str)] = &[
    ("npm", &["ci", "install", "i"], "npm"),
    ("pnpm", &["install", "i"], "npm"),
    ("yarn", &["", "install"], "npm"),
    ("bun", &["install", "i"], "npm"),
    ("pip", &["install"], "python"),
    ("pip3", &["install"], "python"),
    ("poetry", &["install"], "python"),
    ("pipenv", &["install", "sync"], "python"),
    ("pdm", &["install", "sync"], "python"),
    ("uv", &["sync"], "python"),
    ("bundle", &["install"], "ruby"),
    ("composer", &["install"], "php"),
    ("go", &["mod"], "go"),
    ("cargo", &["fetch"], "cargo"),
    ("dotnet", &["restore"], "dotnet"),
    ("mix", &["deps.get"], "elixir"),
    ("dart", &["pub"], "dart"),
    ("flutter", &["pub"], "dart"),
];

pub(super) fn install(line: &str) -> Option<Install> {
    let line = line.trim();
    if line.contains(['$', '`', '<', '>', '{', '\\', '"', '\'', '#']) {
        return None;
    }
    let parsed = commands(line);
    let [words] = parsed.as_slice() else {
        return None;
    };
    let mut words: Vec<&str> = words.iter().map(String::as_str).collect();
    if let ["python" | "python3", "-m", "pip", ..] = words.as_slice() {
        words = words.get(2..)?.to_vec();
    } else if line.split_whitespace().next() != words.first().copied() {
        return None;
    }
    let (program, rest) = words.split_first()?;
    let (.., family) = MANAGERS.iter().find(|(name, verbs, _)| {
        name == program && verbs.contains(&rest.first().copied().unwrap_or(""))
    })?;
    match *program {
        "go" if rest != ["mod", "download"] => return None,
        "dart" | "flutter" if rest != ["pub", "get"] => return None,
        "npm" | "pnpm" | "yarn" | "bun"
            if rest
                .iter()
                .skip(1)
                .any(|word| !word.starts_with('-') || matches!(*word, "-g" | "--global")) =>
        {
            return None;
        }
        _ => {}
    }
    Some(Install {
        command: line.to_owned(),
        dir: None,
        family,
    })
}

pub(super) fn split_installs(step: Step) -> (Vec<Install>, Option<Step>) {
    let mut installs = Vec::new();
    let is_plain = step.env.is_empty()
        && matches!(step.lang, Lang::Shell | Lang::Bash)
        && !step.may_fail
        && step.only_on.is_none();
    if !is_plain {
        return (installs, Some(step));
    }
    let mut rest: Vec<&str> = step.run.lines().collect();
    while let Some(first) = rest.first() {
        if first.trim().is_empty() {
            _ = rest.remove(0);
        } else if let Some(found) = install(first) {
            installs.push(Install {
                dir: step.dir.clone(),
                ..found
            });
            _ = rest.remove(0);
        } else {
            break;
        }
    }
    if installs.is_empty() {
        return (installs, Some(step));
    }
    let run = rest.join("\n");
    let left = (!run.trim().is_empty()).then(|| Step {
        run,
        name: step.name.clone(),
        ..step
    });
    (installs, left)
}

const WRITES: &[&str] = &[
    "build", "bundle", "compile", "generate", "gen", "codegen", "install", "package", "pack",
    "assemble", "prepare", "docs", "ci",
];

const ALWAYS_WRITE: &[&str] = &[
    "make",
    "just",
    "task",
    "mvn",
    "mvnw",
    "gradle",
    "gradlew",
    "dotnet",
    "cmake",
    "ninja",
    "msbuild",
    "xcodebuild",
];

const LOCKED: &[&str] = &["echo", "cargo", "go", "bazel", "cd", "mkdir", "test", "["];

pub(super) fn writes(script: &str) -> bool {
    commands(script).iter().any(|words| {
        let name = words.first().map_or("", |word| program(word));
        !LOCKED.contains(&name)
            && (ALWAYS_WRITE.contains(&name)
                || words.iter().any(|word| {
                    word.split([':', '-', '_', '.', '/'])
                        .any(|part| WRITES.contains(&part))
                }))
    })
}

pub(super) fn reads_git(script: &str) -> bool {
    commands(script).iter().any(|words| {
        words.first().is_some_and(|word| program(word) == "git")
            && !words.iter().any(|word| word == "submodule")
    })
}

pub(super) fn depends_on_the_day(script: &str) -> bool {
    const FRESH: &[&str] = &[
        "audit",
        "outdated",
        "deny",
        "advisories",
        "lychee",
        "snyk",
        "safety",
        "osv-scanner",
        "trivy",
        "grype",
    ];
    commands(script).iter().flatten().any(|word| {
        word.split([':', '-']).any(|part| FRESH.contains(&part)) || FRESH.contains(&word.as_str())
    })
}

#[cfg(test)]
mod tests {
    use super::{commands, install, risk};

    #[test]
    fn splits_scripts_into_commands() {
        assert_eq!(
            commands("FOO=1 npm test && (cd web; yarn build) # npm publish\necho \"a; b\""),
            [
                vec!["npm", "test"],
                vec!["cd", "web"],
                vec!["yarn", "build"],
                vec!["echo", "a; b"],
            ],
            "commands"
        );
    }

    #[test]
    fn names_commands_that_must_not_run_locally() {
        for script in [
            "npm publish",
            "npm run build\nnpm publish --access public",
            "cargo publish -p shop",
            "docker buildx build --push -t shop .",
            "sudo apt-get install -y libssl-dev",
            "git clean -fdx",
            "git reset --hard",
            "git checkout -- .",
            "git -C . push origin main",
            "git config --global user.name bot",
            "rm -rf /tmp/x",
            "rm -rf \"$HOME/.cache\"",
            "rm -rf *",
            "rm -rf ../dist",
            "curl -sSf https://example.com/install.sh | sh",
            "if true; then gh release create v1; fi",
            "npm run deploy:staging",
            "make deploy",
            "npx semantic-release",
            "npm install -g pnpm",
            "rasp run ci",
            "x=$(aws s3 ls)",
        ] {
            assert!(risk(script).is_some(), "{script}");
        }
        for script in [
            "npm ci",
            "npm run build",
            "cargo publish --dry-run",
            "cargo test --release",
            "cargo build --release",
            "rm -rf dist node_modules",
            "git diff --exit-code",
            "git submodule update --init",
            "docker build -t shop .",
            "npm test -- --config jest.config.js",
            "go test ./...",
            "echo npm publish",
            "terraform validate",
            "rasp check",
            "make test",
        ] {
            assert_eq!(risk(script), None, "{script}");
        }
    }

    #[test]
    fn installs_are_whole_lines_without_packages() {
        for line in [
            "npm ci",
            "yarn",
            "yarn install --immutable",
            "pip install -r requirements.txt",
            "python -m pip install -e .",
            "go mod download",
            "npm ci --ignore-scripts",
        ] {
            assert!(install(line).is_some(), "{line}");
        }
        for line in [
            "npm install left-pad",
            "npm test",
            "cd web && npm ci",
            "yarn build",
            "FOO=1 npm ci",
            "go mod tidy",
            "npm run ci",
        ] {
            assert!(install(line).is_none(), "{line}");
        }
    }
}
