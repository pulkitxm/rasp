use super::{Comment, make};

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(crate) fn is_ignore_file(path: &str) -> bool {
    let name = name_of(path).to_ascii_lowercase();
    name.starts_with('.') && name.ends_with("ignore")
}

pub(crate) fn is_env_file(path: &str) -> bool {
    let name = name_of(path).to_ascii_lowercase();
    [".env", ".dev.vars"].iter().any(|start| {
        let rest = name.strip_prefix(start);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    })
}

fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    text.split_inclusive('\n').map(move |line| {
        let start = at;
        at += line.len();
        (start, line.trim_end_matches(['\n', '\r']))
    })
}

pub(super) fn of_ignore_file(text: &str) -> Vec<Comment> {
    lines(text)
        .filter(|(_, line)| line.starts_with('#'))
        .map(|(start, line)| make(text, start, start + line.len()))
        .collect()
}

fn is_read_by_a_loader(comment: &str) -> bool {
    comment.starts_with("#/")
        || comment
            .trim_start_matches(['#', ' ', '\t'])
            .starts_with('@')
}

fn end_of_quoted(text: &str, start: usize, quote: u8) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = start + 1;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' if quote == b'"' => at += 2,
            _ if byte == quote => return Some(at + 1),
            _ => at += 1,
        }
    }
    None
}

pub(super) fn of_env_file(text: &str) -> Vec<Comment> {
    let mut found = Vec::new();
    let mut read_to = 0;
    for (start, line) in lines(text) {
        let end = start + line.len();
        if end <= read_to && start < read_to {
            continue;
        }
        let mut from = start.max(read_to);
        let rest = text.get(from..end).unwrap_or("");
        if let Some(equals) = rest
            .find('=')
            .filter(|_| !rest.trim_start().starts_with('#'))
        {
            let value = rest.get(equals + 1..).unwrap_or("");
            let blank = value.len() - value.trim_start().len();
            let value_start = from + equals + 1 + blank;
            from = value_start.saturating_sub(blank.min(1));
            if let Some(quote) = value
                .trim_start()
                .bytes()
                .next()
                .filter(|byte| b"\"'`".contains(byte))
                && let Some(after) = end_of_quoted(text, value_start, quote)
            {
                read_to = after;
                from = after;
            }
        }
        let line_end = text.get(from..).and_then(|rest| rest.find('\n'));
        let line_end = line_end.map_or(text.len(), |length| from + length);
        let rest = text
            .get(from..line_end)
            .unwrap_or("")
            .trim_end_matches('\r');
        let hash = rest.match_indices('#').map(|(at, _)| at).find(|at| {
            let before = rest.get(..*at).unwrap_or("");
            (before.is_empty() && from == start)
                || before.ends_with([' ', '\t'])
                || (before.is_empty() && from == read_to)
        });
        if let Some(hash) = hash {
            let comment = rest.get(hash..).unwrap_or("").trim_end();
            if !is_read_by_a_loader(comment) {
                found.push(make(text, from + hash, from + hash + comment.len()));
            }
        }
        read_to = read_to.max(line_end.min(text.len()));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{is_env_file, of_env_file};

    fn bodies(text: &str) -> Vec<String> {
        let found = of_env_file(text).into_iter();
        found.map(|comment| comment.body).collect()
    }

    #[test]
    fn a_hash_in_a_value_is_no_comment() {
        for (text, expected) in [
            ("# a\nB=1 # c\n", &["# a", "# c"][..]),
            ("  # a\nB=#c\nD=e#f\n", &["# a"]),
            ("A=\"b # c\" # d\n", &["# d"]),
            ("A=\"b\n# c\nd\"\n# e\n", &["# e"]),
            ("A='b' # c\r\n# d\r\n", &["# c", "# d"]),
            ("A=it's # b\nC=\"open # d\n", &["# b", "# d"]),
            ("A= # b\nC=\n# d\n", &["# b", "# d"]),
            ("# @required\n#/ key\nA=\"b\\\" # c\"\n", &[]),
        ] {
            assert_eq!(bodies(text), expected, "{text}");
        }
    }

    #[test]
    fn env_files_are_known_by_name() {
        for name in [".env", "a/.env.local", ".dev.vars", ".dev.vars.example"] {
            assert!(is_env_file(name), "{name}");
        }
        for name in ["env", ".envrc", ".environment", "a.env.ts", ".dev.varsity"] {
            assert!(!is_env_file(name), "{name}");
        }
    }
}
