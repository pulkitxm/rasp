use std::collections::HashMap;

pub(super) struct Told<'a> {
    pub(super) path: &'a str,
    pub(super) line: usize,
    pub(super) column: usize,
    pub(super) rule: String,
    pub(super) message: &'a str,
    pub(super) is_error: bool,
}

fn place(line: &str) -> Option<(&str, usize, usize)> {
    let mut parts = line.trim_start().strip_prefix("--> ")?.rsplitn(3, ':');
    let column = parts.next()?.trim_end().parse().ok()?;
    let line = parts.next()?.parse().ok()?;
    Some((parts.next()?, line, column))
}

fn lint(line: &str) -> Option<&str> {
    let (_, said) = line.split_once("= note: `cargo::")?;
    let (name, rest) = said.split_once('`')?;
    rest.starts_with(" is set to `").then_some(name)
}

pub(super) fn told(stderr: &str) -> Vec<Told<'_>> {
    let mut found = Vec::new();
    let mut names: HashMap<&str, &str> = HashMap::new();
    let mut last = None;
    let mut lines = stderr.lines().peekable();
    while let Some(first) = lines.next() {
        let (message, is_error) = if let Some(message) = first.strip_prefix("warning: ") {
            (message, false)
        } else if let Some(message) = first.strip_prefix("error: ") {
            (message, true)
        } else {
            continue;
        };
        let Some((path, line, column)) = lines.peek().and_then(|line| place(line)) else {
            continue;
        };
        let kind = message.split('`').next().unwrap_or_default();
        let is_below = |line: &&str| !line.starts_with("warning: ") && !line.starts_with("error: ");
        while let Some(line) = lines.next_if(is_below) {
            if let Some(name) = lint(line) {
                _ = names.insert(kind, name);
                last = Some(name);
            }
        }
        if let Some(name) = names.get(kind).copied().or(last) {
            found.push(Told {
                path,
                line,
                column,
                rule: format!("cargo/{name}"),
                message,
                is_error,
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::told;

    #[test]
    fn every_lint_of_a_manifest_is_read() {
        let stderr = "warning: a/Cargo.toml: unused manifest key: package.licens\nwarning: unused dependency `b`\n --> a b/Cargo.toml:7:1\n  |\n7 | b = \"2\"\n  | ^^^^^^^\n  |\n  = note: `cargo::unused_dependencies` is set to `warn` by default\nhelp: consider removing the dependency on `b`\nwarning: unused dependency `c`\r\n --> C:\\a\\Cargo.toml:8:3\r\n  |\nhelp: consider removing the dependency on `c`\nwarning: `a` (manifest) generated 2 warnings\n    Checking a v0.1.0 (/a)\nerror: could not compile `a` (lib) due to 1 previous error\nerror: unknown lint: `x`\n  --> Cargo.toml:12:4\n   = note: `cargo::unknown_lints` is set to `deny` in `[lints]`\nerror: could not finalize `a` (manifest) due to 1 previous error\n";
        let found: Vec<String> = told(stderr)
            .iter()
            .map(|told| {
                let (path, line, column) = (told.path, told.line, told.column);
                let (rule, message, is_error) = (&told.rule, told.message, told.is_error);
                format!("{path} {line} {column} {rule} {message} {is_error}")
            })
            .collect();
        assert_eq!(
            found,
            [
                "a b/Cargo.toml 7 1 cargo/unused_dependencies unused dependency `b` false",
                "C:\\a\\Cargo.toml 8 3 cargo/unused_dependencies unused dependency `c` false",
                "Cargo.toml 12 4 cargo/unknown_lints unknown lint: `x` true",
            ]
        );
        let other = "error: invalid key\n --> Cargo.toml:1:1\n  |\n1 | a b\n";
        assert!(told(other).is_empty());
    }
}
