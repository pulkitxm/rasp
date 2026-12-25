#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Pragma {
    Ignore(Vec<String>),
    GlobalIgnore(Vec<String>),
    Shell(String),
}

pub(super) fn parse(comment: &str) -> Option<Pragma> {
    let rest = after_word(comment.trim_start_matches([' ', '\t']), "hadolint")?;
    if let Some(rest) = after_word(rest, "global") {
        return ignored(rest).map(Pragma::GlobalIgnore);
    }
    if let Some(value) = assigned(rest, "shell") {
        let value = value.trim_end_matches([' ', '\t']);
        let single = !value.is_empty() && !value.contains([' ', '\t']);
        return single.then(|| Pragma::Shell(String::from(value)));
    }
    ignored(rest).map(Pragma::Ignore)
}

fn after_word<'t>(text: &'t str, word: &str) -> Option<&'t str> {
    let rest = text.strip_prefix(word)?;
    let trimmed = rest.trim_start_matches([' ', '\t']);
    (trimmed.len() < rest.len()).then_some(trimmed)
}

fn assigned<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    text.strip_prefix(name)?
        .trim_start_matches([' ', '\t'])
        .strip_prefix('=')
        .map(|value| value.trim_start_matches([' ', '\t']))
}

fn ignored(text: &str) -> Option<Vec<String>> {
    let list = assigned(text, "ignore")?;
    let list = list.split('#').next()?;
    list.split(',')
        .map(|code| {
            let code = code.trim_matches([' ', '\t']);
            is_code(code).then(|| String::from(code))
        })
        .collect()
}

fn is_code(code: &str) -> bool {
    ["DL", "SC"].iter().any(|prefix| {
        code.strip_prefix(prefix).is_some_and(|digits| {
            !digits.is_empty() && digits.chars().all(|character| character.is_ascii_digit())
        })
    })
}
