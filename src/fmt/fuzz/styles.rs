use super::lexer::{canonical, numeric};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialect {
    Css,
    Scss,
    Less,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Word(String),
    Number(String),
    Text(String),
    Address(String),
    Sign(char),
    Opens(String),
    Closes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Selector,
    Query,
    Rule,
    Value,
}

#[derive(Debug, Clone)]
struct Piece {
    kind: Kind,
    blank: bool,
    apart: bool,
}

#[derive(Debug, Default)]
pub(super) struct Read {
    pub(super) units: Vec<String>,
    pub(super) comments: String,
}

pub(super) fn read(text: &str, dialect: Dialect) -> Option<Read> {
    let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
    if text.trim_ascii_start().starts_with("---") && text.contains("\n---") {
        text = text.trim_ascii_start().to_owned();
    }
    if text.starts_with("---") && !text.starts_with("----") && text.contains("\n---") {
        let line = text.find('\n').unwrap_or(text.len());
        text.replace_range(3..line, text.get(3..line)?.to_owned().trim());
        text = text.replacen("\n---", "\n---\n;", 1);
    }
    if dialect == Dialect::Scss {
        text = text.replace("@elseif", "@else if");
    }
    let mut reader = Reader {
        rest: &text,
        dialect,
        open: Vec::new(),
        pieces: Vec::new(),
        comments: String::new(),
        custom: None,
    };
    reader.run()?;
    Some(Read {
        units: units(&reader.pieces),
        comments: reader.comments,
    })
}

struct Reader<'a> {
    rest: &'a str,
    dialect: Dialect,
    open: Vec<char>,
    pieces: Vec<Piece>,
    comments: String,
    custom: Option<usize>,
}

impl Reader<'_> {
    fn take(&mut self, length: usize) -> String {
        let taken = self.rest.get(..length).unwrap_or_default().to_owned();
        self.skip(length);
        taken
    }

    fn skip(&mut self, length: usize) {
        self.rest = self.rest.get(length..).unwrap_or_default();
    }

    fn comment(&mut self) -> Option<bool> {
        let lines = self.dialect != Dialect::Css && self.custom.is_none();
        let length = if let Some(body) = self.rest.strip_prefix("/*") {
            body.find("*/")? + 4
        } else if lines && self.rest.starts_with("//") {
            self.rest.find('\n').unwrap_or(self.rest.len())
        } else {
            return Some(false);
        };
        let comment = self.take(length);
        self.comments.push_str(&comment);
        self.comments.push(' ');
        Some(true)
    }

    fn run(&mut self) -> Option<()> {
        let (mut blank, mut apart, mut spaced) = (true, true, true);
        while let Some(first) = self.rest.chars().next() {
            if first.is_ascii_whitespace() || first == '\u{feff}' {
                self.skip(first.len_utf8());
                (blank, apart, spaced) = (true, true, true);
                continue;
            }
            if self.comment()? {
                (apart, spaced) = (true, false);
                continue;
            }
            let is_fraction = self.rest.starts_with('.');
            let kind = self.piece(first, spaced, apart)?;
            apart |= is_fraction && matches!(kind, Kind::Number(_));
            self.pieces.push(Piece { kind, blank, apart });
            (blank, apart, spaced) = (false, false, false);
        }
        Some(())
    }

    fn starts_statement(&self) -> bool {
        self.pieces
            .last()
            .is_none_or(|piece| matches!(piece.kind, Kind::Sign('{' | '}' | ';')))
    }

    fn piece(&mut self, first: char, spaced: bool, apart: bool) -> Option<Kind> {
        if matches!(first, '"' | '\'') || first == '`' && self.dialect == Dialect::Less {
            return self.text(first).map(Kind::Text);
        }
        if self.dialect == Dialect::Scss
            && self.custom.is_none()
            && self.starts_statement()
            && self.rest.starts_with("--")
            && self
                .rest
                .get(interpolated_name(self.rest)..)
                .is_some_and(|rest| after_comments(rest).starts_with(':'))
        {
            self.custom = Some(self.open.len());
        }
        if let Some(value) = self.attribute() {
            return Some(Kind::Text(value));
        }
        let opens = match self.dialect {
            Dialect::Css => &[][..],
            Dialect::Scss => &["#{"],
            Dialect::Less => &["@{", "${"],
        };
        let is_empty = self.rest.get(2..).is_some_and(|rest| {
            let start = rest.trim_start();
            start.starts_with('}') || self.dialect == Dialect::Less && name(rest) == 0
        });
        if !is_empty && opens.iter().any(|open| self.rest.starts_with(open)) {
            self.open.push('#');
            return Some(Kind::Opens(self.take(2)));
        }
        let last = self.pieces.last().map(|piece| &piece.kind);
        let follows_hash = !apart && last == Some(&Kind::Sign('#'));
        if !follows_hash && let Some(length) = address(self.rest, self.dialect) {
            return Some(Kind::Address(self.take(length)));
        }
        if let Some(number) = self.number(spaced, apart) {
            return Some(Kind::Number(number));
        }
        let rest = self.rest.get(1..).unwrap_or_default();
        if first == '-' && rest.starts_with(|c: char| c.is_ascii_digit()) {
            self.skip(1);
            return Some(self.sign(first));
        }
        let negated = rest.trim_start();
        let length = name(negated);
        if first == '-' && self.dialect == Dialect::Scss && !self.follows_operand() && length > 0 {
            let word = format!("-{}", negated.get(..length)?);
            self.skip(1 + rest.len() - negated.len() + length);
            return Some(Kind::Word(word));
        }
        let sigil = usize::from(matches!(first, '@' | '$'));
        let length = name(self.rest.get(sigil..).unwrap_or_default());
        if length > 1 || length == 1 && self.rest.get(sigil..=sigil) != Some("-") {
            return Some(Kind::Word(self.take(sigil + length)));
        }
        self.skip(first.len_utf8());
        Some(self.sign(first))
    }

    fn follows_operand(&self) -> bool {
        let is_rule = |kind: &Kind| {
            let named = matches!(kind, Kind::Word(word) if word.starts_with('@'));
            named && self.dialect == Dialect::Scss
        };
        self.pieces.last().is_some_and(|piece| {
            !is_rule(&piece.kind)
                && matches!(
                    piece.kind,
                    Kind::Word(_)
                        | Kind::Number(_)
                        | Kind::Text(_)
                        | Kind::Closes
                        | Kind::Sign(')' | '&')
                )
        })
    }

    fn names_children(&self) -> bool {
        let opener = self
            .pieces
            .iter()
            .rposition(|piece| matches!(piece.kind, Kind::Sign('(' | ')')));
        let Some((name, open)) =
            opener.and_then(|at| self.pieces.get(at.checked_sub(1)?).zip(self.pieces.get(at)))
        else {
            return false;
        };
        open.kind == Kind::Sign('(')
            && matches!(&name.kind, Kind::Word(name) if name.to_lowercase().starts_with("nth-"))
    }

    fn number(&mut self, spaced: bool, apart: bool) -> Option<String> {
        let last = self.pieces.last().map(|piece| &piece.kind);
        let continues = !apart
            && !self.rest.starts_with('.')
            && matches!(
                last,
                Some(Kind::Word(_) | Kind::Closes | Kind::Sign('.' | '#' | '&'))
            );
        let is_operand = self.follows_operand();
        let adds = self.dialect == Dialect::Scss && self.rest.starts_with('+');
        let signed = self.rest.starts_with(['+', '-']);
        let apart = if self.dialect == Dialect::Css {
            apart
        } else {
            spaced
        };
        let steps = signed && is_operand && self.names_children();
        if continues || steps || signed && is_operand && (!apart || adds) {
            return None;
        }
        let sign = self.rest.get(..usize::from(signed))?;
        let body = self.rest.get(sign.len()..)?;
        let body = if signed && !is_operand {
            body.trim_start()
        } else {
            body
        };
        let length = numeric(body)?;
        let has_two_dots = body
            .get(..length)?
            .strip_suffix('.')
            .is_some_and(|number| number.contains('.'));
        let length = length - usize::from(has_two_dots);
        let (number, mut rest) = body.split_at(length);
        if has_two_dots
            && let Some(after) = rest.strip_prefix('.')
            && !after.starts_with(|c: char| c == '.' || c.is_alphanumeric())
        {
            rest = after;
        }
        let powers = rest.strip_prefix('.').and_then(|rest| {
            let power = rest.strip_prefix(['e', 'E'])?;
            let digits = power.strip_prefix(['+', '-']).unwrap_or(power);
            let count = digits.find(|c: char| !c.is_ascii_digit());
            let count = count.unwrap_or(digits.len());
            (count > 0).then(|| rest.split_at(1 + power.len() - digits.len() + count))
        });
        let (power, rest) = powers.unwrap_or(("", rest));
        let after = rest.strip_prefix('.').unwrap_or(rest);
        let is_unit = after.starts_with(|c: char| c.is_alphabetic() || c == '_');
        let dot = if is_unit && after.len() < rest.len() {
            "."
        } else {
            ""
        };
        let rest = if is_unit || after.starts_with("...") {
            after
        } else {
            rest
        };
        let unit = if rest.starts_with('%') {
            1
        } else if rest.starts_with(|c: char| c == '-' || c.is_ascii_digit()) {
            0
        } else {
            name(rest)
        };
        let (unit, rest) = rest.split_at(unit);
        let number = canonical(&format!("{number}{power}"));
        self.rest = rest;
        Some(format!("{sign}{number}{dot}{}", unit.to_lowercase()))
    }

    fn attribute(&mut self) -> Option<String> {
        let last = self.pieces.last().map(|piece| &piece.kind);
        if self.open.last() != Some(&'[') || last != Some(&Kind::Sign('=')) {
            return None;
        }
        let named = self
            .pieces
            .len()
            .checked_sub(2)
            .and_then(|at| self.pieces.get(at));
        if self.rest.starts_with(['~', '{'])
            || named.is_some_and(|piece| piece.kind == Kind::Sign('['))
        {
            return None;
        }
        let mut depth = 0_usize;
        let end = self.rest.find(|c: char| {
            match c {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0 && (matches!(c, ']' | ')') || c.is_ascii_whitespace())
        })?;
        Some(self.take(end))
    }

    fn sign(&mut self, sign: char) -> Kind {
        match sign {
            '(' | '[' | '{' => self.open.push(sign),
            ')' | ']' => {
                let _ = self.open.pop();
            }
            '}' => {
                if self.open.pop() == Some('#') {
                    return Kind::Closes;
                }
                if self.custom.is_some_and(|depth| depth > self.open.len()) {
                    self.custom = None;
                }
            }
            ';' if self.custom == Some(self.open.len()) => self.custom = None,
            _ => {}
        }
        Kind::Sign(sign)
    }

    fn text(&mut self, quote: char) -> Option<String> {
        let mut found = String::new();
        let mut depth = 0_usize;
        let mut chars = self.rest.char_indices().skip(1).peekable();
        while let Some((at, c)) = chars.next() {
            let opens = c == '#' && chars.peek().is_some_and(|&(_, next)| next == '{');
            if opens && self.dialect == Dialect::Scss {
                depth += 1;
            } else if c == '}' {
                depth = depth.saturating_sub(1);
            }
            if c == quote && depth == 0 {
                self.skip(at + 1);
                return Some(found);
            }
            if c != '\\' {
                found.push(if (depth > 0 || quote == '`') && c == '\'' {
                    '"'
                } else {
                    c
                });
                continue;
            }
            let (_, escaped) = chars.next()?;
            if !matches!(escaped, '"' | '\'') {
                found.push(c);
            }
            found.push(escaped);
        }
        None
    }
}

fn interpolated_name(text: &str) -> usize {
    let mut at = 0;
    loop {
        let rest = text.get(at..).unwrap_or_default();
        at += match rest.strip_prefix("#{").and_then(|rest| rest.find('}')) {
            Some(end) => end + 3,
            None if name(rest) > 0 => name(rest),
            None => return at,
        };
    }
}

fn after_comments(mut text: &str) -> &str {
    loop {
        text = text.trim_start();
        let closes = match text.get(..2) {
            Some("/*") => "*/",
            Some("//") => "\n",
            _ => return text,
        };
        text = text
            .get(2..)
            .and_then(|rest| rest.split_once(closes))
            .map_or("", |(_, rest)| rest);
    }
}

fn name(text: &str) -> usize {
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        if c == '\\' {
            if chars
                .next()
                .is_none_or(|(_, escaped)| matches!(escaped, '\n' | '\r'))
            {
                return at;
            }
        } else if c.is_ascii() && !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_') {
            return at;
        }
    }
    text.len()
}

fn address(text: &str, dialect: Dialect) -> Option<usize> {
    let escape = usize::from(text.starts_with('\\'));
    let call = text
        .get(escape..escape + 4)
        .filter(|call| call.eq_ignore_ascii_case("url("))?;
    let opened = escape + call.len();
    let body = text.get(opened..)?;
    let start = body.trim_start();
    let is_computed = match dialect {
        Dialect::Css => false,
        Dialect::Scss => start.starts_with('$') || start.starts_with("// "),
        Dialect::Less => start.starts_with('@'),
    };
    if is_computed {
        return None;
    }
    let mut chars = body.char_indices().peekable();
    let mut depth = 0_usize;
    let mut blank = None;
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().map(|&(_, next)| next);
        match c {
            '\\' => drop(chars.next()),
            '#' if dialect == Dialect::Scss && next == Some('{') => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 && c.is_ascii_whitespace() && at >= body.len() - start.len() => {
                blank = blank.or(Some(at));
            }
            '"' | '\'' | '(' if depth == 0 => return None,
            ')' if depth == 0 => {
                let written = body.get(..at)?;
                let is_split = dialect == Dialect::Scss
                    && written.contains("//")
                    && blank.is_some_and(|blank| blank < written.trim_end().len());
                return (!is_split).then_some(opened + at + 1);
            }
            _ => {}
        }
    }
    None
}

fn units(pieces: &[Piece]) -> Vec<String> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut depth = 0_usize;
    let mut custom = 0_usize;
    for (at, piece) in pieces.iter().enumerate() {
        match piece.kind {
            Kind::Sign('(' | '[') | Kind::Opens(_) => depth += 1,
            Kind::Sign(')' | ']') | Kind::Closes => {
                depth = depth.saturating_sub(1);
                if depth == 0 && piece.kind == Kind::Sign(')') {
                    let call = pieces.get(start..=at).unwrap_or_default();
                    if calls_with_rules(call) {
                        statement(call, false, custom > 0, &mut found);
                        start = at + 1;
                    }
                }
            }
            Kind::Sign(end @ (';' | '{' | '}')) if depth == 0 => {
                let pieces = pieces.get(start..at).unwrap_or_default();
                statement(pieces, end == '{', custom > 0, &mut found);
                let names_custom = matches!(pieces, [name, colon, ..]
                    if colon.kind == Kind::Sign(':')
                        && matches!(&name.kind, Kind::Word(name) if name.starts_with("--")));
                match end {
                    '{' if custom > 0 || names_custom => custom += 1,
                    '}' => custom = custom.saturating_sub(1),
                    _ => {}
                }
                if end != ';' {
                    found.push(end.to_string());
                }
                start = at + 1;
            }
            _ => {}
        }
    }
    statement(
        pieces.get(start..).unwrap_or_default(),
        false,
        custom > 0,
        &mut found,
    );
    found
}

fn part(pieces: &[Piece], has_block: bool) -> Part {
    const QUERIES: [&str; 4] = ["@media", "@custom-media", "@import", "@supports"];
    let name = match pieces.first().map(|first| &first.kind) {
        Some(Kind::Word(word)) => word.as_str(),
        _ => "",
    };
    if QUERIES.iter().any(|known| name.eq_ignore_ascii_case(known)) {
        return Part::Query;
    }
    let is_variable = !name.eq_ignore_ascii_case("@custom-selector")
        && pieces
            .get(1)
            .is_some_and(|next| next.kind == Kind::Sign(':'));
    if name.starts_with('@') && !is_variable {
        return Part::Rule;
    }
    let names_value = is_variable
        && (holds_loose_number(pieces)
            || matches!(pieces.last(), Some(last) if matches!(last.kind, Kind::Sign('%' | '/') | Kind::Number(_)))
            || pieces
                .iter()
                .skip(2)
                .any(|piece| matches!(&piece.kind, Kind::Word(word) if word.starts_with('$'))));
    let names_block = names_value
        || is_variable && name.starts_with('@')
        || match pieces {
            [.., last] if last.kind == Kind::Sign(':') => true,
            [_, colon, value, ..] if colon.kind == Kind::Sign(':') => {
                let is_value = |piece: &Piece| {
                    matches!(piece.kind, Kind::Number(_) | Kind::Sign('%')) && !piece.apart
                };
                value.apart
                    || matches!(
                        value.kind,
                        Kind::Number(_) | Kind::Sign('/' | '%' | '*' | '+' | ',')
                    )
                    || pieces.get(3).is_some_and(is_value) && pieces.len() == 4
                    || matches!(pieces.get(3), Some(next) if matches!(next.kind, Kind::Number(_)))
            }
            _ => false,
        };
    if has_block && !names_block && !name.starts_with("--") {
        Part::Selector
    } else {
        Part::Value
    }
}

fn calls_with_rules(pieces: &[Piece]) -> bool {
    matches!(pieces, [name, paren, ..]
        if matches!(&name.kind, Kind::Word(name) if !name.starts_with('@'))
            && paren.kind == Kind::Sign('('))
        && pieces.iter().any(|piece| piece.kind == Kind::Sign('{'))
}

fn holds_loose_number(pieces: &[Piece]) -> bool {
    let mut depth = 0_usize;
    pieces.iter().skip(2).any(|piece| {
        match piece.kind {
            Kind::Sign('(' | '[') | Kind::Opens(_) => depth += 1,
            Kind::Sign(')' | ']') | Kind::Closes => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && piece.apart && matches!(piece.kind, Kind::Number(_))
    })
}

fn statement(pieces: &[Piece], has_block: bool, is_custom: bool, found: &mut Vec<String>) {
    let Some(first) = pieces.first() else { return };
    let part = if is_custom {
        Part::Value
    } else {
        part(pieces, has_block)
    };
    let selects = part == Part::Selector || first.kind == Kind::Word("@at-root".to_owned());
    let colon = (1..pieces.len()).find(|&at| {
        pieces
            .get(at)
            .is_some_and(|piece| piece.kind == Kind::Sign(':'))
    });
    for (at, piece) in pieces.iter().enumerate() {
        let starts = part == Part::Value && colon.is_some_and(|colon| at < colon);
        let before = at.checked_sub(1).and_then(|at| pieces.get(at));
        let after = pieces.get(at + 1);
        let defines = at < 4 && first.kind == Kind::Word("@custom-selector".to_owned())
            || piece.kind == Kind::Sign('(')
                && at
                    .checked_sub(2)
                    .and_then(|at| pieces.get(at))
                    .is_some_and(|dot| match &dot.kind {
                        Kind::Word(rule) => rule.starts_with('@'),
                        kind => *kind == Kind::Sign('.'),
                    })
            || piece.kind == Kind::Sign('.')
                && before.is_some_and(|before| matches!(before.kind, Kind::Text(_)));
        if !defines
            && let Some(before) = before
            && matters(before, piece, after, part)
        {
            found.push(" ".to_owned());
        }
        let closes = pieces
            .get(at + 1..)
            .into_iter()
            .flatten()
            .find(|next| next.kind != Kind::Sign(','))
            .is_none_or(|next| matches!(next.kind, Kind::Sign(')' | ']' | '{' | '}' | ';')));
        found.push(match &piece.kind {
            Kind::Sign(',') if closes && !is_single(pieces, at) => continue,
            Kind::Sign(',')
                if selects && before.is_some_and(|before| before.kind == piece.kind) =>
            {
                continue;
            }
            Kind::Sign(';')
                if after.is_none_or(|next| matches!(next.kind, Kind::Sign('}' | ';')))
                    || before
                        .is_some_and(|before| matches!(before.kind, Kind::Sign('{' | '}'))) =>
            {
                continue;
            }
            Kind::Sign(sign) => sign.to_string(),
            Kind::Word(word) => {
                let follows =
                    before.is_none_or(|before| matches!(before.kind, Kind::Sign('{' | '}' | ';')));
                let names_value =
                    follows && after.is_some_and(|after| after.kind == Kind::Sign(':'));
                let starts = starts || names_value && (has_block || at > 0);
                cased(word, starts, before, part, has_block)
            }
            Kind::Number(number) => number.clone(),
            Kind::Text(text) if starts => format!("{text:?}").to_lowercase(),
            Kind::Text(text) => format!("{text:?}"),
            Kind::Address(address) => squeezed(address),
            Kind::Opens(open) => open.clone(),
            Kind::Closes => "}".to_owned(),
        });
    }
    found.push(";".to_owned());
}

fn squeezed(address: &str) -> String {
    let inner = address.split_once('(').map_or("", |(_, inner)| inner);
    let inner = inner.strip_suffix(')').unwrap_or(inner);
    format!("url({})", inner.trim_ascii())
        .replace('\'', "\"")
        .replace("\\\"", "\"")
}

fn is_single(pieces: &[Piece], comma: usize) -> bool {
    let mut depth = 0_usize;
    for at in (0..comma).rev() {
        match pieces.get(at).map(|piece| &piece.kind) {
            Some(Kind::Sign(')' | ']' | '}') | Kind::Closes) => depth += 1,
            Some(Kind::Sign('(' | '[' | '{') | Kind::Opens(_)) if depth > 0 => depth -= 1,
            Some(Kind::Sign('(')) => {
                let name = at.checked_sub(1).and_then(|at| pieces.get(at));
                return name.is_none_or(|name| match &name.kind {
                    Kind::Word(name) => name.eq_ignore_ascii_case("var"),
                    kind => matches!(kind, Kind::Sign(_)),
                });
            }
            Some(Kind::Sign(',' | ':' | '[' | '{') | Kind::Opens(_)) if depth == 0 => return false,
            _ => {}
        }
    }
    false
}

fn cased(word: &str, starts: bool, before: Option<&Piece>, part: Part, has_block: bool) -> String {
    let names = |sign: char| before.is_some_and(|before| before.kind == Kind::Sign(sign));
    let is_color = names('#')
        && matches!(word.len(), 3 | 4 | 6 | 8)
        && word.chars().all(|c| c.is_ascii_hexdigit());
    let is_custom = word.starts_with("--")
        && before.is_none_or(|before| matches!(before.kind, Kind::Sign('{' | '}' | ';')));
    let is_property = starts && !is_custom && !word.starts_with(['$', '@']);
    let is_query = part == Part::Query && !word.starts_with("--") && !word.starts_with(['$', '@']);
    let is_shared = ["initial", "inherit", "unset", "revert"]
        .iter()
        .any(|known| part != Part::Selector && word.eq_ignore_ascii_case(known));
    let is_frame = part == Part::Selector && matches!(word.to_lowercase().as_str(), "from" | "to");
    let names_rule = word.starts_with('@')
        && before.is_none_or(|before| matches!(before.kind, Kind::Sign('{' | '}' | ';')));
    let is_pseudo =
        (part != Part::Value || has_block) && names(':') && !word.starts_with(['$', '@']);
    if is_color
        || is_query
        || is_frame
        || is_shared
        || names_rule
        || is_property
        || is_pseudo
        || names('!')
    {
        word.to_lowercase()
    } else {
        word.to_owned()
    }
}

fn matters(before: &Piece, piece: &Piece, after: Option<&Piece>, part: Part) -> bool {
    let selects = part == Part::Selector;
    let names = matches!(
        before.kind,
        Kind::Word(_) | Kind::Number(_) | Kind::Closes | Kind::Sign('&')
    ) && !matches!(&before.kind, Kind::Number(number) if number.ends_with('%'));
    let ends = names
        || matches!(
            before.kind,
            Kind::Text(_) | Kind::Address(_) | Kind::Sign(')' | ']' | '*' | '%')
        );
    let is_name = matches!(&before.kind, Kind::Word(word) if !word.starts_with('@'))
        || before.kind == Kind::Closes;
    let glued = after.is_some_and(|after| {
        !after.apart && matches!(after.kind, Kind::Word(_) | Kind::Number(_) | Kind::Opens(_))
    });
    let names_pseudo =
        glued && after.is_some_and(|after| matches!(after.kind, Kind::Word(_) | Kind::Opens(_)));
    let is_double = after.is_some_and(|after| after.kind == Kind::Sign(':'));
    let compares = after.is_some_and(|after| after.kind == Kind::Sign('='));
    match &piece.kind {
        Kind::Word(word) if !selects && word.starts_with(['$', '@']) => false,
        Kind::Word(_) | Kind::Number(_) => names && piece.apart,
        Kind::Opens(_) => ends && piece.apart,
        Kind::Sign('(') => is_name && matches!(part, Part::Selector | Part::Value) && piece.apart,
        Kind::Sign('.' | '#') => ends && part != Part::Value && glued && piece.apart,
        Kind::Sign('&') => ends && selects && piece.blank,
        Kind::Sign('%') => names && selects && glued && piece.apart,
        Kind::Sign('[' | '*') => ends && selects && !compares && piece.blank,
        Kind::Sign(':') => ends && selects && (names_pseudo || is_double) && piece.blank,
        Kind::Text(_) | Kind::Address(_) | Kind::Sign(_) | Kind::Closes => false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::meaning::{css, less, scss};

    const DIFFERENT: [(&str, &str); 22] = [
        ("a{b:url(c d)}", "a{b:url(cd)}"),
        (".a .b{}", ".a.b{}"),
        (".a :hover{}", ".a:hover{}"),
        ("a,b{}", "a b{}"),
        (".a{}", "a{}"),
        (".Foo{}", ".foo{}"),
        ("#Foo{}", "#foo{}"),
        ("a{b:1px 2px}", "a{b:1px2px}"),
        ("a{b:c d}", "a{b:\"c d\"}"),
        ("a{b:c d}", "a{b:cd}"),
        ("a [b]{}", "a[b]{}"),
        ("a #b{}", "a#b{}"),
        ("a *{}", "a*{}"),
        ("a{b:c (d)}", "a{b:c(d)}"),
        ("a{b:c,d}", "a{b:c d}"),
        ("a{b:\"c  d\"}", "a{b:\"c d\"}"),
        ("a{--Foo:b}", "a{--foo:b}"),
        ("a{b:c;d:e}", "a{b:c d:e}"),
        ("a{b:(1,)}", "a{b:(1)}"),
        ("a{b:0.x}", "a{b:0x}"),
        ("a{b:var(--c,)}", "a{b:var(--c)}"),
        ("a{b:url(c/d 1.png)}", "a{b:url(c/ d 1.png)}"),
    ];
    const SAME: [(&str, &str); 14] = [
        (".a>.b{}", ".a > .b {\n}\n"),
        ("a,b{}", "a,\nb {\n}\n"),
        ("a{b:c}", "a {\n  b: c;\n}\n"),
        ("a{B :c}", "a {\n  b: c;\n}\n"),
        ("a{b:'c'}", "a {\n  b: \"c\";\n}\n"),
        ("a{b:'\"'}", "a {\n  b: '\"';\n}\n"),
        ("a{b:'\\''}", "a {\n  b: \"'\";\n}\n"),
        ("a{b:#FFF}", "a {\n  b: #fff;\n}\n"),
        ("a{b:-.50PX}", "a {\n  b: -0.5px;\n}\n"),
        ("a{b:c!important}", "a {\n  b: c !important;\n}\n"),
        ("@media(a:b)and (c){}", "@media (a: b) and (c) {\n}\n"),
        ("a[b=c]{}", "a[b=\"c\"] {\n}\n"),
        ("a{b:url( c )}", "a {\n  b: url(c);\n}\n"),
        ("a{b:c/**/d}", "a {\n  b: c /**/ d;\n}\n"),
    ];

    #[test]
    fn what_changes_a_style_sheet_is_seen() {
        for check in [css, scss, less] {
            for (before, after) in DIFFERENT {
                assert!(check(before, after).is_err(), "{before} {after}");
                assert!(check(after, before).is_err(), "{after} {before}");
            }
        }
    }

    #[test]
    fn what_only_formats_a_style_sheet_passes() {
        for check in [css, scss, less] {
            for (before, after) in SAME {
                assert_eq!(check(before, after), Ok(true), "{before} {after}");
            }
        }
    }
}
