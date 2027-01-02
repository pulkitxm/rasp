#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Files,
    Ignored,
}

fn is_match(pattern: &str, name: &str) -> bool {
    globset::Glob::new(pattern).is_ok_and(|glob| glob.compile_matcher().is_match(name))
}

fn without_slashes_in_braces(pattern: &str) -> Vec<String> {
    let mut depth = 0_usize;
    let (mut start, mut has_slash) = (0, false);
    let mut commas = Vec::new();
    for (at, letter) in pattern.char_indices() {
        match letter {
            '{' => {
                if depth == 0 {
                    (start, has_slash) = (at, false);
                    commas.clear();
                }
                depth += 1;
            }
            '/' if depth > 0 => has_slash = true,
            ',' if depth == 1 => commas.push(at),
            '}' if depth == 1 && has_slash => {
                let piece = |place| pattern.get(place).unwrap_or_default();
                let (before, after) = (piece(0..start), piece(at + 1..pattern.len()));
                let mut from = start + 1;
                let mut all = Vec::new();
                for end in commas.iter().copied().chain([at]) {
                    let whole = [before, piece(from..end), after].concat();
                    all.extend(without_slashes_in_braces(&whole));
                    from = end + 1;
                }
                return all;
            }
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    vec![pattern.to_owned()]
}

fn step<'p>(left: &'p [&'p str], folder: &str, next: &mut Vec<&'p [&'p str]>) {
    match left.split_first() {
        Some((&"**", rest)) => {
            next.push(left);
            step(rest, folder, next);
        }
        Some((first, rest)) if is_match(first, folder) => next.push(rest),
        _ => {}
    }
}

pub(super) fn below(patterns: &[String], folders: &[&str], kind: Kind) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for written in patterns {
        let (not, pattern) = match written.strip_prefix('!') {
            Some(rest) if kind == Kind::Ignored => ("!", rest),
            _ => ("", written.as_str()),
        };
        for pattern in without_slashes_in_braces(pattern) {
            for found in one_below(&pattern, folders, kind) {
                let found = [not, &found].concat();
                if not == "!" || !all.contains(&found) {
                    all.push(found);
                }
            }
        }
    }
    all
}

fn one_below(pattern: &str, folders: &[&str], kind: Kind) -> Vec<String> {
    let bare = pattern.trim_end_matches('/');
    let name = bare.strip_prefix("./").or_else(|| bare.strip_prefix('/'));
    let (bare, is_anchored) = (name.unwrap_or(bare), name.is_some() || bare.contains('/'));
    let ending = if pattern.ends_with('/') { "/" } else { "" };
    let everything = || vec!["*".to_owned()];
    if !is_anchored {
        let is_inside = |folder: &&str| is_match(bare, folder);
        return if kind == Kind::Ignored && folders.iter().any(is_inside) {
            everything()
        } else {
            vec![pattern.to_owned()]
        };
    }
    let parts: Vec<&str> = bare.split('/').collect();
    let mut left = vec![parts.as_slice()];
    for folder in folders {
        let mut next = Vec::new();
        for left in left {
            step(left, folder, &mut next);
        }
        left = next;
        if kind == Kind::Ignored && left.iter().any(|left| left.is_empty()) {
            return everything();
        }
    }
    let start = match kind {
        Kind::Files => "./",
        Kind::Ignored => "/",
    };
    left.into_iter()
        .filter(|left| !left.is_empty())
        .map(|left| [start, &left.join("/"), ending].concat())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Kind, below};

    fn files(pattern: &str) -> Vec<String> {
        below(&[pattern.to_owned()], &["packages", "api"], Kind::Files)
    }

    fn ignored(pattern: &str) -> Vec<String> {
        below(&[pattern.to_owned()], &["packages", "api"], Kind::Ignored)
    }

    #[test]
    fn a_pattern_names_the_same_files_from_a_folder_below() {
        let nothing: [&str; 0] = [];
        assert_eq!(files("*.ts"), ["*.ts"]);
        assert_eq!(files("**/*.ts"), ["./**/*.ts", "./*.ts"]);
        assert_eq!(files("packages/*/src/**"), ["./src/**"]);
        assert_eq!(files("./packages/api/a.ts"), ["./a.ts"]);
        assert_eq!(files("**/api/*.ts"), ["./**/api/*.ts", "./*.ts"]);
        assert_eq!(files("{packages/api,apps}/src/*.ts"), ["./src/*.ts"]);
        assert_eq!(files("{apps,packages}/{api,web}/*.ts"), ["./*.ts"]);
        assert_eq!(files("apps/**"), nothing);
        assert_eq!(files("packages/api"), nothing);
        assert_eq!(files("./a.ts"), nothing);
    }

    #[test]
    fn a_folder_that_is_left_out_stays_left_out_as_a_whole() {
        let nothing: [&str; 0] = [];
        assert_eq!(ignored("dist"), ["dist"]);
        assert_eq!(ignored("gen/"), ["gen/"]);
        assert_eq!(ignored("api"), ["*"]);
        assert_eq!(ignored("packages/"), ["*"]);
        assert_eq!(ignored("/packages/api/gen/"), ["/gen/"]);
        assert_eq!(ignored("!packages/api/gen/a.ts"), ["!/gen/a.ts"]);
        assert_eq!(ignored("/dist"), nothing);
        assert_eq!(ignored("packages/**"), ["/**"]);
    }
}
