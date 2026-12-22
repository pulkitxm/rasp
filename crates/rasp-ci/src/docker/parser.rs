use super::ast::{
    Arguments, Comment, Dockerfile, Image, Instruction, Kind, PortRange, Run, Transfer,
};
use super::cursor::{Cursor, Parsed, Stop, is_blank, is_space};
use super::{json, mounts, pairs};

const TAB_WIDTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SyntaxError {
    pub(super) line: usize,
    pub(super) column: usize,
}

type Reader = fn(&mut Cursor<'_>) -> Parsed<Kind>;

const READERS: [(&str, Reader); 18] = [
    ("ADD", add),
    ("ARG", arg),
    ("CMD", cmd),
    ("COPY", copy),
    ("ENTRYPOINT", entrypoint),
    ("ENV", env),
    ("EXPOSE", expose),
    ("FROM", from),
    ("HEALTHCHECK", healthcheck),
    ("LABEL", label),
    ("MAINTAINER", maintainer),
    ("ONBUILD", onbuild),
    ("RUN", run),
    ("SHELL", shell),
    ("STOPSIGNAL", stopsignal),
    ("USER", user),
    ("VOLUME", volume),
    ("WORKDIR", workdir),
];

pub(super) fn parse(text: &str) -> Result<Dockerfile, SyntaxError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let blank = text
        .chars()
        .all(|character| matches!(character, ' ' | '\t' | '\r' | '\n'));
    let text = if blank { "" } else { text };
    let chars: Vec<char> = text.replace("\r\n", "\n").chars().collect();
    let mut cursor = Cursor::new(&chars);
    read_file(&mut cursor).map_err(|Stop(position)| locate(&chars, position))
}

fn locate(chars: &[char], position: usize) -> SyntaxError {
    let mut found = SyntaxError { line: 1, column: 1 };
    for &character in chars.iter().take(position) {
        match character {
            '\n' => {
                found.line += 1;
                found.column = 1;
            }
            '\t' => found.column += TAB_WIDTH - (found.column - 1) % TAB_WIDTH,
            _ => found.column += 1,
        }
    }
    found
}

fn read_file(cursor: &mut Cursor<'_>) -> Parsed<Dockerfile> {
    let mut file = Dockerfile {
        instructions: Vec::new(),
        comments: Vec::new(),
    };
    escape_directive(cursor);
    let mut line = 1;
    let mut counted = 0;
    loop {
        let start = cursor.here();
        if cursor.continues() && file.instructions.is_empty() && file.comments.is_empty() {
            return Err(Stop(cursor.position));
        }
        line += newlines(cursor, counted, start);
        counted = start;
        match cursor.raw(start) {
            None => return Ok(file),
            Some(character) if is_space(character) => cursor.position = start + 1,
            Some('\r') if file.instructions.is_empty() && file.comments.is_empty() => {
                cursor.position = start + 1;
            }
            Some('#') => {
                let end = cursor.line_end(start);
                file.comments.push(Comment {
                    line,
                    text: cursor.raw_text(start + 1, end),
                });
                cursor.position = comment_end(cursor, start)?;
            }
            Some(_) => {
                cursor.position = start;
                let kind = instruction(cursor)?;
                file.instructions.push(Instruction { line, kind });
            }
        }
    }
}

fn newlines(cursor: &Cursor<'_>, from: usize, to: usize) -> usize {
    (from..to)
        .filter(|&position| cursor.raw(position) == Some('\n'))
        .count()
}

fn directive(cursor: &Cursor<'_>, start: usize, wanted: &str) -> Option<usize> {
    let name = cursor.skip_blanks_from(start + 1);
    let end = name + wanted.len();
    let equals = cursor.skip_blanks_from(end);
    let found = cursor.raw(start) == Some('#')
        && cursor.raw_text(name, end) == wanted
        && cursor.raw(equals) == Some('=');
    found.then(|| cursor.skip_blanks_from(equals + 1))
}

fn is_line_end(character: Option<char>) -> bool {
    character.is_none_or(|character| character == '\n')
}

fn escape_directive(cursor: &mut Cursor<'_>) {
    let mut start = cursor.skip_blanks_from(0);
    while cursor.raw(start) == Some('\r') {
        start = cursor.skip_blanks_from(start + 1);
    }
    while let Some(value) = directive(cursor, start, "syntax") {
        if is_line_end(cursor.raw(value)) {
            return;
        }
        start = cursor.skip_blanks_from(cursor.line_end(value) + 1);
    }
    let escape = directive(cursor, start, "escape")
        .filter(|&value| is_line_end(cursor.raw(value + 1)))
        .and_then(|value| cursor.raw(value));
    if let Some(escape) = escape.filter(|&character| character != '\n') {
        cursor.escape = escape;
    }
}

fn comment_end(cursor: &Cursor<'_>, start: usize) -> Parsed<usize> {
    let end = cursor.line_end(start);
    if let Some(value) = directive(cursor, start, "syntax") {
        let mut value = cursor.at(value);
        let _ = value.take_while(|character| character != '\n');
        return Ok(value.here().max(end));
    }
    let Some(value) = directive(cursor, start, "escape") else {
        return Ok(end);
    };
    match cursor.raw(value) {
        None | Some('\\') => Ok(end),
        Some(character)
            if cursor.raw(value + 1) == Some(character) && character == cursor.escape =>
        {
            Ok(end)
        }
        Some(_)
            if cursor.raw(value + 1).is_none_or(is_space) || cursor.at(value + 1).continues() =>
        {
            Ok(value + 1)
        }
        Some(_) => Err(Stop(value + 1)),
    }
}

fn instruction(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    for (keyword, reader) in READERS {
        if cursor.eat_text_any_case(keyword) {
            cursor.blanks()?;
            return reader(cursor);
        }
    }
    cursor.stop()
}

fn finish_array(cursor: &mut Cursor<'_>) -> Parsed<()> {
    let _ = cursor.skip_blanks();
    if cursor.at_line_end() {
        Ok(())
    } else {
        Err(Stop(cursor.past_escape(cursor.here())))
    }
}

fn text_line(cursor: &mut Cursor<'_>) -> Parsed<String> {
    let text = cursor.rest_of_line()?;
    if text.is_empty() {
        cursor.stop()
    } else {
        Ok(text)
    }
}

fn from(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    let platform = platform(cursor)?;
    let mut image = image(cursor)?;
    image.platform = platform;
    image.alias = alias(cursor);
    Ok(Kind::From(image))
}

fn platform(cursor: &mut Cursor<'_>) -> Parsed<Option<String>> {
    let start = cursor.here();
    if !cursor.eat_text("--") {
        return Ok(None);
    }
    if !cursor.eat_text("platform=") {
        return Err(Stop(start));
    }
    let value = cursor.take_while(|character| !is_space(character));
    if value.is_empty() || !cursor.skip_blanks() {
        return Err(Stop(start));
    }
    if cursor.raw_text(cursor.position, cursor.position + 2) == "--" {
        return cursor.stop();
    }
    Ok(Some(value))
}

fn image(cursor: &mut Cursor<'_>) -> Parsed<Image> {
    let registry = registry(cursor);
    let name = braced(cursor, |character| {
        !is_space(character) && !matches!(character, ':' | '@')
    });
    if name.is_empty() {
        return cursor.stop();
    }
    let tag = suffix(cursor, ':')?;
    let digest = suffix(cursor, '@')?;
    if !cursor.peek().is_none_or(is_space) {
        return cursor.stop();
    }
    Ok(Image {
        platform: None,
        registry,
        name,
        tag,
        digest,
        alias: None,
    })
}

fn registry(cursor: &mut Cursor<'_>) -> Option<String> {
    let start = cursor.position;
    let label = braced(cursor, |character| !is_space(character) && character != '.');
    if !label.is_empty() && cursor.eat('.') {
        let rest = braced(cursor, |character| !is_space(character) && character != '/');
        if !rest.is_empty() && cursor.eat('/') {
            return Some(format!("{label}.{rest}"));
        }
    }
    cursor.position = start;
    None
}

fn braced(cursor: &mut Cursor<'_>, wanted: fn(char) -> bool) -> String {
    let mut text = String::new();
    loop {
        cursor.fold();
        let Some(character) = cursor
            .raw(cursor.position)
            .filter(|&character| wanted(character) && !cursor.is_dangling(cursor.position))
        else {
            return text;
        };
        text.push(character);
        cursor.position += 1;
        if text.ends_with("${") {
            let mut open = 1;
            while let Some(character) = cursor
                .raw(cursor.position)
                .filter(|&character| !is_space(character))
            {
                match character {
                    '{' if text.ends_with('$') => open += 1,
                    '}' => open -= 1,
                    _ => {}
                }
                text.push(character);
                cursor.position += 1;
                if open == 0 {
                    break;
                }
            }
            if open > 0 {
                return text;
            }
        }
    }
}

fn suffix(cursor: &mut Cursor<'_>, mark: char) -> Parsed<Option<String>> {
    let start = cursor.here();
    if !cursor.eat(mark) {
        return Ok(None);
    }
    let value = if mark == '@' {
        cursor.take_folded(|character| !is_space(character) && character != '@')
    } else {
        braced(cursor, |character| {
            !is_space(character) && !matches!(character, ':' | '@')
        })
    };
    if value.is_empty() {
        return Err(Stop(start));
    }
    Ok(Some(value))
}

fn alias(cursor: &mut Cursor<'_>) -> Option<String> {
    let start = cursor.position;
    if cursor.skip_blanks() && cursor.eat_text_any_case("AS") && cursor.skip_blanks() {
        let name = cursor.take_folded(|character| !is_space(character));
        if !name.is_empty() {
            return Some(name);
        }
    }
    cursor.position = start;
    None
}

fn run(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    let flags = mounts::run_flags(cursor)?;
    if let Some(text) = heredoc_script(cursor) {
        return Ok(Kind::Run(Run {
            flags,
            arguments: Arguments::Text(text),
            heredoc: true,
        }));
    }
    let arguments = arguments(cursor)?;
    Ok(Kind::Run(Run {
        flags,
        arguments,
        heredoc: false,
    }))
}

fn arguments(cursor: &mut Cursor<'_>) -> Parsed<Arguments> {
    if let Some(words) = json::array(cursor, json::Newlines::Refused) {
        finish_array(cursor)?;
        return Ok(Arguments::List(words));
    }
    let text = cursor.joined_line()?;
    if text.is_empty() {
        return cursor.stop();
    }
    Ok(Arguments::Text(text))
}

fn heredoc_script(cursor: &mut Cursor<'_>) -> Option<String> {
    let start = cursor.position;
    let mut before = String::new();
    while let Some(character) = cursor.peek().filter(|&character| character != '\n') {
        let mark = cursor.position;
        if character == '<' && cursor.eat_text("<<") {
            let doubled = before.ends_with('<') || cursor.peek() == Some('<');
            if !doubled && let Some(rest) = nameless_heredoc(cursor) {
                return Some(if before.is_empty() { rest } else { before });
            }
            let name = if doubled { None } else { delimiter(cursor) };
            if let Some(delimiter) = name {
                let rest = cursor.rest_of_line().ok()?;
                if let Some(rest) = shell_words(&rest)
                    && let Some(body) = heredoc_body(cursor, &delimiter)
                {
                    return Some(if before.is_empty() {
                        format!("{rest}\n{}", body.trim_end())
                    } else {
                        before
                    });
                }
            }
            cursor.position = start;
            return None;
        }
        cursor.position = mark;
        let _ = cursor.next();
        before.push(character);
    }
    cursor.position = start;
    None
}

fn shell_words(rest: &str) -> Option<&str> {
    let words = rest.trim_start();
    match words.strip_prefix(['>', '|']) {
        Some("") => None,
        Some(_) => Some(""),
        None => Some(words),
    }
}

fn nameless_heredoc(cursor: &mut Cursor<'_>) -> Option<String> {
    let start = cursor.position + usize::from(cursor.raw(cursor.position) == Some('-'));
    match cursor.raw(start)? {
        '\n' => {
            let mut inside = cursor.at(start);
            let body = heredoc_body(&mut inside, "").filter(|body| body.lines().count() < 2)?;
            cursor.position = inside.position;
            Some(format!("\n{}", body.trim_end()))
        }
        ' ' | '\t' => {
            let end = cursor.line_end(start);
            let rest = cursor.raw_text(start, end);
            if shell_words(&rest) == Some("") {
                cursor.position = end;
                return Some(String::new());
            }
            if cursor.raw(end) != Some('\n') || cursor.line_end(end + 1) != end + 1 {
                return None;
            }
            cursor.position = end + 1;
            Some(rest)
        }
        _ => None,
    }
}

fn delimiter(cursor: &mut Cursor<'_>) -> Option<String> {
    let _ = cursor.eat('-');
    let start = cursor.position;
    let quote = cursor
        .raw(start)
        .filter(|character| matches!(character, '"' | '\''));
    let name = quote.map_or_else(
        || cursor.raw_while(start, |character| !character.is_whitespace()),
        |quote| {
            cursor.raw_while(start + 1, |character| {
                character != quote && character != '\n'
            })
        },
    );
    cursor.position = start + usize::from(quote.is_some()) + name.chars().count();
    let closed = quote.is_none_or(|quote| cursor.eat(quote));
    (closed && !name.is_empty()).then_some(name)
}

fn heredoc_body(cursor: &mut Cursor<'_>, delimiter: &str) -> Option<String> {
    let first = cursor.here();
    if cursor.raw(first) != Some('\n') {
        return None;
    }
    let mut start = first + 1;
    loop {
        let end = cursor.line_end(start);
        if cursor.raw_text(start, end) == delimiter {
            let body = cursor.raw_text(first + 1, start);
            cursor.position = end;
            return Some(body);
        }
        if end >= cursor.end() {
            return None;
        }
        start = end + 1;
    }
}

fn copy(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    const FLAGS: [(&str, Value); 6] = [
        ("--from=", Value::Text),
        ("--chown=", Value::Text),
        ("--chmod=", Value::Text),
        ("--link", Value::Switch),
        ("--parents", Value::Switch),
        ("--exclude=", Value::Repeated),
    ];
    let from = transfer_flags(cursor, &FLAGS)?;
    transfer(cursor, from, true).map(Kind::Copy)
}

fn add(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    const FLAGS: [(&str, Value); 7] = [
        ("--chown=", Value::Text),
        ("--chmod=", Value::Text),
        ("--link", Value::Switch),
        ("--checksum=", Value::Text),
        ("--keep-git-dir", Value::Switch),
        ("--exclude=", Value::Repeated),
        ("--unpack", Value::Switch),
    ];
    let from = transfer_flags(cursor, &FLAGS)?;
    if cursor.raw_text(cursor.position, cursor.position + 2) == "--" {
        return cursor.stop();
    }
    transfer(cursor, from, false).map(Kind::Add)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    Text,
    Switch,
    Repeated,
}

fn transfer_flags(cursor: &mut Cursor<'_>, known: &[(&str, Value)]) -> Parsed<Option<String>> {
    let mut seen: Vec<&str> = Vec::new();
    let mut from = None;
    let mut refused = false;
    while cursor.peek() == Some('-') {
        let Some((name, value)) = transfer_flag(cursor, known) else {
            break;
        };
        refused |= value.is_empty() || seen.contains(&name);
        if name == "--from=" {
            from = Some(value);
        }
        let kind = known.iter().find(|(flag, _)| *flag == name);
        if kind.is_some_and(|(_, kind)| *kind != Value::Repeated) {
            seen.push(name);
        }
        if kind.is_some_and(|(_, kind)| *kind == Value::Switch) && !cursor.continues() {
            if !cursor.skip_blanks() {
                break;
            }
        } else {
            cursor.blanks()?;
        }
    }
    if refused { cursor.stop() } else { Ok(from) }
}

fn transfer_flag<'k>(
    cursor: &mut Cursor<'_>,
    known: &[(&'k str, Value)],
) -> Option<(&'k str, String)> {
    let start = cursor.position;
    for &(name, kind) in known {
        if !cursor.eat_text(name) {
            continue;
        }
        let value = if kind == Value::Switch {
            let _ = cursor.eat_raw("=true") || cursor.eat_raw("=false");
            name.to_owned()
        } else if name == "--from=" {
            cursor.take_folded(|character| !is_space(character))
        } else {
            cursor.take_while(|character| !is_space(character))
        };
        return Some((name, value));
    }
    if cursor.eat_text("--") {
        let name = cursor.take_folded(|character| !is_space(character) && character != '=');
        if !name.is_empty() && cursor.eat('=') {
            let _ = cursor.take_while(|character| !is_space(character));
            return Some(("", String::new()));
        }
    }
    cursor.position = start;
    None
}

fn transfer(cursor: &mut Cursor<'_>, from: Option<String>, heredocs: bool) -> Parsed<Transfer> {
    if let Some(words) = json::array(cursor, json::Newlines::InsideStrings) {
        if words.len() < 2 {
            return cursor.stop();
        }
        finish_array(cursor)?;
        return Ok(transfer_of(from, words));
    }
    let line = cursor.position;
    if heredocs && let Some(words) = transfer_heredocs(cursor)? {
        return Ok(transfer_of(from, words));
    }
    cursor.position = line;
    let words = transfer_words(cursor);
    if words.len() < 2 || !cursor.at_line_end() {
        return cursor.stop();
    }
    Ok(transfer_of(from, words))
}

fn transfer_words(cursor: &mut Cursor<'_>) -> Vec<String> {
    let mut words = Vec::new();
    loop {
        let _ = cursor.skip_blanks();
        let word = cursor.take_while(|character| !is_space(character));
        if word.is_empty() {
            return words;
        }
        words.push(word);
    }
}

fn transfer_heredocs(cursor: &mut Cursor<'_>) -> Parsed<Option<Vec<String>>> {
    let mut last = None;
    let mut words = Vec::new();
    let mut separated = false;
    while cursor.eat_text("<<") {
        words.push(String::from("<<"));
        last = delimiter(cursor).filter(|name| !name.is_empty());
        if last.is_none() {
            return Ok(None);
        }
        separated = cursor.skip_blanks();
    }
    let Some(last) = last else {
        return Ok(None);
    };
    let below = !separated && cursor.raw(cursor.position) == Some('\n');
    if below {
        cursor.position += 1;
    }
    let target = transfer_words(cursor).join(" ");
    if target.is_empty() {
        return if below { cursor.stop() } else { Ok(None) };
    }
    words.push(target);
    match heredoc_body(cursor, &last) {
        Some(_) => Ok(Some(words)),
        None if below => Err(Stop(cursor.end())),
        None => Ok(None),
    }
}

fn transfer_of(from: Option<String>, mut words: Vec<String>) -> Transfer {
    let target = words.pop().unwrap_or_default();
    Transfer {
        from,
        sources: words,
        target,
    }
}

fn arg(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    let text = text_line(cursor)?;
    let name: String = text
        .chars()
        .take_while(|&character| !is_blank(character) && character != '=')
        .collect();
    Ok(Kind::Arg(name))
}

fn cmd(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    arguments(cursor).map(Kind::Cmd)
}

fn entrypoint(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    arguments(cursor).map(Kind::Entrypoint)
}

fn shell(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    arguments(cursor).map(Kind::Shell)
}

fn env(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    pairs::pairs(cursor).map(Kind::Env)
}

fn label(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    pairs::pairs(cursor).map(Kind::Label)
}

fn user(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    text_line(cursor).map(Kind::User)
}

fn workdir(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    text_line(cursor).map(Kind::Workdir)
}

fn volume(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    text_line(cursor).map(|_| Kind::Volume)
}

fn stopsignal(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    text_line(cursor).map(|_| Kind::Stopsignal)
}

fn maintainer(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    text_line(cursor).map(|_| Kind::Maintainer)
}

fn onbuild(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    if cursor.peek() == Some('#') {
        cursor.position = comment_end(cursor, cursor.here())?;
        return Ok(Kind::Onbuild(Box::new(Kind::Nothing)));
    }
    if cursor.eat_text_any_case("ONBUILD") {
        while cursor.skip_blanks() && cursor.eat_text_any_case("ONBUILD") {}
        return if cursor.peek() == Some('#') {
            onbuild(cursor)
        } else {
            instruction(cursor).map(|kind| Kind::Onbuild(Box::new(kind)))
        }
        .map(|kind| Kind::Onbuild(Box::new(kind)));
    }
    instruction(cursor).map(|kind| Kind::Onbuild(Box::new(kind)))
}

fn expose(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    match exposed(cursor) {
        Ok(ports) => Ok(Kind::Expose(ports)),
        Err(Stop(position)) => Err(Stop(cursor.past_escape(position))),
    }
}

fn exposed(cursor: &mut Cursor<'_>) -> Parsed<Vec<PortRange>> {
    let mut ports = Vec::new();
    while !cursor.at_line_end() {
        ports.push(port_range(cursor)?);
        if cursor
            .raw(cursor.position)
            .is_none_or(|character| character == '\n')
        {
            break;
        }
        cursor.blanks()?;
        if cursor.at_line_end() {
            break;
        }
    }
    Ok(ports)
}

fn port_range(cursor: &mut Cursor<'_>) -> Parsed<PortRange> {
    let start = cursor.position;
    if cursor.raw(start) != Some('$') {
        return ports(cursor);
    }
    if let Some(range) = variable_range(cursor) {
        return range;
    }
    cursor.position = start + 1;
    let name = cursor.take_folded(|character| !is_space(character) && character != '$');
    if name.is_empty() {
        return Err(Stop(start));
    }
    Ok(PortRange {
        first: None,
        last: None,
    })
}

fn variable_range(cursor: &mut Cursor<'_>) -> Option<Parsed<PortRange>> {
    let first = port(cursor).ok()?;
    if !cursor.eat_raw("-") {
        return None;
    }
    let last = port(cursor).ok()?;
    let slash = cursor.position;
    let valid = !cursor.eat_raw("/") || eat_protocol(cursor);
    Some(if valid {
        Ok(PortRange { first, last })
    } else {
        Err(Stop(slash))
    })
}

fn ports(cursor: &mut Cursor<'_>) -> Parsed<PortRange> {
    let first = port(cursor)?;
    let ranged = cursor.eat_raw("-");
    let last = if ranged { port(cursor)? } else { first };
    let slash = cursor.position;
    if cursor.eat_raw("/") && !eat_protocol(cursor) {
        return Err(Stop(if ranged { slash } else { slash + 1 }));
    }
    Ok(PortRange { first, last })
}

fn eat_protocol(cursor: &mut Cursor<'_>) -> bool {
    let start = cursor.position;
    let name = cursor.raw_text(start, start + 3).to_ascii_lowercase();
    let known = matches!(name.as_str(), "tcp" | "udp");
    if known {
        cursor.position = start + 3;
    }
    known
}

fn port(cursor: &mut Cursor<'_>) -> Parsed<Option<u64>> {
    if cursor.eat_raw("$") {
        let name =
            cursor.take_folded(|character| !is_space(character) && !matches!(character, '-' | '/'));
        return if name.is_empty() {
            cursor.stop()
        } else {
            Ok(None)
        };
    }
    let digits = cursor.digits();
    if digits.is_empty() {
        return Err(Stop(cursor.position));
    }
    Ok(Some(digits.parse().unwrap_or(u64::MAX)))
}

fn healthcheck(cursor: &mut Cursor<'_>) -> Parsed<Kind> {
    let start = cursor.here();
    if cursor.eat_text("NONE") {
        return Ok(Kind::Healthcheck(None));
    }
    let refused = healthcheck_flags(cursor)?;
    if refused {
        return cursor.stop();
    }
    if !cursor.eat_text_any_case("CMD") {
        return Err(Stop(start.max(cursor.here())));
    }
    cursor.blanks()?;
    arguments(cursor).map(|arguments| Kind::Healthcheck(Some(arguments)))
}

fn healthcheck_flags(cursor: &mut Cursor<'_>) -> Parsed<bool> {
    const DURATIONS: [&str; 4] = [
        "--interval=",
        "--timeout=",
        "--start-period=",
        "--start-interval=",
    ];
    let mut seen: Vec<&str> = Vec::new();
    let mut refused = false;
    while cursor.peek() == Some('-') {
        let name = if let Some(name) = DURATIONS.into_iter().find(|name| cursor.eat_text(name)) {
            duration(cursor)?;
            name
        } else if cursor.eat_text("--retries=") {
            if cursor.digits().is_empty() {
                return Err(Stop(cursor.position));
            }
            "--retries="
        } else {
            let start = cursor.here();
            if !cursor.eat_text("--") {
                return Err(Stop(start));
            }
            let name = cursor.take_folded(|character| !is_space(character) && character != '=');
            if name.is_empty() || !cursor.eat('=') {
                return cursor.stop();
            }
            let _ = cursor.take_while(|character| !is_space(character));
            refused = true;
            ""
        };
        refused |= seen.contains(&name);
        seen.push(name);
        cursor.blanks()?;
    }
    Ok(refused)
}

fn duration(cursor: &mut Cursor<'_>) -> Parsed<()> {
    if cursor.digits().is_empty() {
        return Err(Stop(cursor.position));
    }
    let dot = cursor.position;
    if cursor.eat_raw(".") && cursor.digits().is_empty() {
        return Err(Stop(dot));
    }
    let exponent = cursor.position;
    if cursor.eat_raw("e") || cursor.eat_raw("E") {
        let _ = cursor.eat_raw("-") || cursor.eat_raw("+");
        if cursor.digits().is_empty() {
            return Err(Stop(exponent));
        }
    }
    if ["s", "m", "h"].iter().any(|unit| cursor.eat_raw(unit)) {
        Ok(())
    } else {
        Err(Stop(cursor.position))
    }
}
