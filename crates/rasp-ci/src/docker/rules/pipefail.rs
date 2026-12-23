use super::super::ast::Arguments;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ShellOptions {
    pub(super) pipefail: bool,
    pub(super) foreign: bool,
}

pub(super) fn shell_options(arguments: &Arguments) -> ShellOptions {
    let text = arguments.joined();
    let words: Vec<&str> = text.split_whitespace().collect();
    let first = words.first().copied().unwrap_or_default();
    let known = matches!(file_name(first), "ash" | "bash" | "zsh");
    let pipefail = words
        .iter()
        .zip(words.iter().skip(1))
        .any(|(flag, option)| {
            flag.starts_with('-')
                && flag.ends_with('o')
                && option.trim_matches(['"', ';']) == "pipefail"
        });
    ShellOptions {
        pipefail: known && pipefail,
        foreign: ["cmd", "powershell", "pwsh"]
            .iter()
            .any(|name| text.starts_with(name)),
    }
}

pub(super) fn guards_itself(script: &str) -> bool {
    let mut lines = script.lines().skip_while(|line| line.trim().is_empty());
    let shell = lines.next().unwrap_or_default().trim_end();
    if !matches!(file_name(shell), "ash" | "bash" | "ksh" | "zsh") {
        return false;
    }
    let mut guarded = false;
    for line in lines {
        if has_pipe(line) {
            return guarded;
        }
        guarded |= sets_pipefail(line);
    }
    false
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

fn sets_pipefail(line: &str) -> bool {
    let mut words = line.split_whitespace();
    if words.next() != Some("set") {
        return false;
    }
    let mut takes_name = false;
    for word in words {
        if takes_name && word == "pipefail" || word.starts_with('-') && word.ends_with("opipefail")
        {
            return true;
        }
        if !takes_name && (!word.starts_with('-') || word.starts_with("--")) {
            return false;
        }
        takes_name = !takes_name && word.ends_with('o');
    }
    false
}

fn has_pipe(line: &str) -> bool {
    let mut quote = None;
    let mut before = ' ';
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match (quote, character) {
            (Some(open), _) if open == character => quote = None,
            (None | Some('"'), '\\') => _ = characters.next(),
            (None, '\'' | '"') => quote = Some(character),
            (None, '#') if before.is_whitespace() => return false,
            (None, '|') if characters.next_if_eq(&'|').is_none() => return true,
            _ => {}
        }
        before = character;
    }
    false
}
