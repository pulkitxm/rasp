use std::collections::{BTreeMap, BTreeSet};

use formatjs_icu_skeleton_parser::{
    NumberSkeletonToken, parse_date_time_skeleton, parse_number_skeleton,
};
use serde_json::{Map, Value, json};

const DEEPEST: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Part {
    Text(String),
    Amount,
    Argument(String),
    Plural {
        name: String,
        is_ordinal: bool,
        offset: i64,
        branches: Vec<(String, Vec<Self>)>,
    },
    Select {
        name: String,
        branches: Vec<(String, Vec<Self>)>,
    },
    Formatted {
        name: String,
        kind: &'static str,
        style: Option<Value>,
    },
    Tag {
        name: String,
        inside: Vec<Self>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Argument {
    pub(crate) is_count: bool,
    pub(crate) is_time: bool,
    pub(crate) is_tag: bool,
    pub(crate) choices: Option<BTreeSet<String>>,
}

type Parsed<T> = Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Within {
    Top,
    Plural,
    Select,
}

#[derive(Debug)]
struct Reader<'t> {
    text: &'t str,
    at: usize,
}

pub(crate) fn parse(text: &str) -> Parsed<Vec<Part>> {
    let mut reader = Reader { text, at: 0 };
    let parts = reader.message(0, Within::Top, false)?;
    if reader.at < text.len() {
        return Err("`</` closes a tag that is not open".to_owned());
    }
    Ok(parts)
}

fn is_name(c: char) -> bool {
    c == '_' || !(c.is_whitespace() || c.is_ascii_punctuation() || is_syntax(c))
}

fn is_syntax(c: char) -> bool {
    matches!(c, '\u{a1}'..='\u{a7}' | '\u{a9}' | '\u{ab}' | '\u{ac}' | '\u{ae}' | '\u{b0}' | '\u{b1}' | '\u{b6}' | '\u{bb}' | '\u{bf}' | '\u{d7}' | '\u{f7}' | '\u{2010}'..='\u{203e}' | '\u{2041}'..='\u{2053}' | '\u{2055}'..='\u{205e}' | '\u{2190}'..='\u{245f}' | '\u{2500}'..='\u{2775}' | '\u{2794}'..='\u{2bff}' | '\u{2e00}'..='\u{2e7f}' | '\u{3001}'..='\u{3003}' | '\u{3008}'..='\u{3020}' | '\u{3030}')
}

fn is_tag_name(c: char) -> bool {
    matches!(c, '-' | '.' | '_' | '\u{b7}') || c.is_alphanumeric()
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        self.text.get(self.at..).unwrap_or("")
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn after(&self) -> Option<char> {
        self.rest().chars().nth(1)
    }

    fn take(&mut self, expected: &str) -> bool {
        let is_there = self.rest().starts_with(expected);
        if is_there {
            self.at += expected.len();
        }
        is_there
    }

    fn take_while(&mut self, wanted: impl Fn(char) -> bool) -> String {
        let taken: String = self.rest().chars().take_while(|c| wanted(*c)).collect();
        self.at += taken.len();
        taken
    }

    fn space(&mut self) {
        drop(self.take_while(char::is_whitespace));
    }

    fn message(&mut self, depth: usize, within: Within, in_tag: bool) -> Parsed<Vec<Part>> {
        if depth > DEEPEST {
            return Err(format!("it is nested deeper than {DEEPEST} levels"));
        }
        let mut parts: Vec<Part> = Vec::new();
        while let Some(next) = self.peek() {
            let part = match next {
                '{' => self.argument(depth)?,
                '}' if within != Within::Top || depth > 0 && !in_tag => break,
                '#' if within == Within::Plural => {
                    self.at += 1;
                    Part::Amount
                }
                '<' if self.after() == Some('/') => {
                    if in_tag {
                        break;
                    }
                    return Err("`</` closes a tag that is not open".to_owned());
                }
                '<' if self.after().is_some_and(char::is_alphabetic) => self.tag(depth, within)?,
                _ => Part::Text(self.literal(within)),
            };
            match (parts.last_mut(), part) {
                (Some(Part::Text(before)), Part::Text(more)) => before.push_str(&more),
                (_, part) => parts.push(part),
            }
        }
        Ok(parts)
    }

    fn literal(&mut self, within: Within) -> String {
        let Some(first) = self.peek() else {
            return String::new();
        };
        self.at += first.len_utf8();
        if first != '\'' {
            return first.to_string();
        }
        match self.peek() {
            Some('\'') => {
                self.at += 1;
                return "'".to_owned();
            }
            Some('{' | '<' | '>' | '}') => {}
            Some('#') if within == Within::Plural => {}
            _ => return "'".to_owned(),
        }
        let mut quoted = String::new();
        while let Some(next) = self.peek() {
            self.at += next.len_utf8();
            if next != '\'' {
                quoted.push(next);
            } else if self.take("'") {
                quoted.push('\'');
            } else {
                break;
            }
        }
        quoted
    }

    fn tag(&mut self, depth: usize, within: Within) -> Parsed<Part> {
        self.at += 1;
        let name = self.take_while(is_tag_name);
        self.space();
        if self.take("/>") {
            return Ok(Part::Text(format!("<{name}/>")));
        }
        if !self.take(">") {
            return Err(format!("the tag `<{name}` has no `>`"));
        }
        let inside = self.message(depth + 1, within, true)?;
        if !self.take("</") {
            return Err(format!("the tag `<{name}>` is not closed"));
        }
        let closed = self.take_while(is_tag_name);
        self.space();
        if closed != name || !self.take(">") {
            return Err(format!("`</{closed}>` closes `<{name}>`"));
        }
        Ok(Part::Tag { name, inside })
    }

    fn argument(&mut self, depth: usize) -> Parsed<Part> {
        self.at += 1;
        self.space();
        let name = self.take_while(is_name);
        self.space();
        if name.is_empty() {
            return Err("`{` has no argument name after it".to_owned());
        }
        if self.take("}") {
            return Ok(Part::Argument(name));
        }
        if !self.take(",") {
            return Err(format!("the argument `{name}` is malformed"));
        }
        self.space();
        let kind = self.take_while(is_name);
        self.space();
        let part = match kind.as_str() {
            "number" => self.formatted(name, "number")?,
            "date" => self.formatted(name, "date")?,
            "time" => self.formatted(name, "time")?,
            "plural" | "selectordinal" => {
                self.comma(&name)?;
                let offset = self.offset()?;
                let branches = self.branches(&name, depth, Within::Plural)?;
                Part::Plural {
                    name,
                    is_ordinal: kind == "selectordinal",
                    offset,
                    branches,
                }
            }
            "select" => {
                self.comma(&name)?;
                let branches = self.branches(&name, depth, Within::Select)?;
                Part::Select { name, branches }
            }
            _ => return Err(format!("`{kind}` is not a type of argument")),
        };
        if self.take("}") {
            Ok(part)
        } else {
            Err("`{` is not closed".to_owned())
        }
    }

    fn comma(&mut self, name: &str) -> Parsed<()> {
        let is_there = self.take(",");
        self.space();
        if is_there {
            Ok(())
        } else {
            Err(format!("the argument `{name}` has no branches"))
        }
    }

    fn offset(&mut self) -> Parsed<i64> {
        if !self.rest().starts_with("offset") {
            return Ok(0);
        }
        let before = self.at;
        self.at += "offset".len();
        if !self.take(":") {
            self.at = before;
            return Ok(0);
        }
        self.space();
        let number = self.whole_number();
        self.space();
        number.ok_or_else(|| "`offset:` needs a whole number".to_owned())
    }

    fn whole_number(&mut self) -> Option<i64> {
        let sign = if self.take("-") { "-" } else { "" };
        let digits = self.take_while(|c| c.is_ascii_digit());
        format!("{sign}{digits}").parse().ok()
    }

    fn branches(
        &mut self,
        name: &str,
        depth: usize,
        within: Within,
    ) -> Parsed<Vec<(String, Vec<Part>)>> {
        let mut branches: Vec<(String, Vec<Part>)> = Vec::new();
        loop {
            let selector = if within == Within::Plural && self.take("=") {
                let number = self.whole_number();
                let number = number.ok_or("`=` needs a whole number after it")?;
                format!("={number}")
            } else {
                self.take_while(is_name)
            };
            if selector.is_empty() {
                break;
            }
            self.space();
            if !self.take("{") {
                return Err(format!("the branch `{selector}` of `{name}` has no text"));
            }
            let parts = self.message(depth + 1, within, false)?;
            if !self.take("}") {
                return Err(format!("the branch `{selector}` of `{name}` is not closed"));
            }
            if branches.iter().any(|(known, _)| *known == selector) {
                return Err(format!("`{name}` has the branch `{selector}` twice"));
            }
            branches.push((selector, parts));
            self.space();
        }
        if branches.iter().any(|(selector, _)| selector == "other") {
            Ok(branches)
        } else {
            Err(format!("`{name}` has no `other` branch"))
        }
    }

    fn formatted(&mut self, name: String, kind: &'static str) -> Parsed<Part> {
        if !self.take(",") {
            let style = None;
            return Ok(Part::Formatted { name, kind, style });
        }
        self.space();
        let start = self.at;
        let mut open = 0_usize;
        while let Some(next) = self.peek() {
            match next {
                '\'' => {
                    self.at += 1;
                    let end = self.rest().find('\'').ok_or("a quote is not closed")?;
                    self.at += end;
                }
                '{' => open += 1,
                '}' if open == 0 => break,
                '}' => open -= 1,
                _ => {}
            }
            self.at += next.len_utf8();
        }
        let style = self.text.get(start..self.at).unwrap_or("").trim_end();
        if style.is_empty() {
            return Err(format!(
                "the argument `{name}` has no format after the comma"
            ));
        }
        let style = match style.strip_prefix("::") {
            Some(skeleton) if kind == "number" => number_options(skeleton)?,
            Some(skeleton) => date_options(skeleton)?,
            None => Value::String(style.to_owned()),
        };
        let style = Some(style);
        Ok(Part::Formatted { name, kind, style })
    }
}

fn number_options(skeleton: &str) -> Parsed<Value> {
    let options = parse_number_skeleton(&NumberSkeletonToken::parse_from_string(skeleton)?)?;
    serde_json::to_value(options).map_err(|error| error.to_string())
}

fn date_options(skeleton: &str) -> Parsed<Value> {
    let local = skeleton.replace('j', "h");
    let options = parse_date_time_skeleton(&local)?;
    let mut options = serde_json::to_value(options).map_err(|error| error.to_string())?;
    if local != skeleton
        && let Some(options) = options.as_object_mut()
    {
        drop(options.shift_remove("hourCycle"));
    }
    Ok(options)
}

pub(crate) fn compiled(parts: &[Part]) -> Value {
    match parts {
        [] => json!(""),
        [Part::Text(text)] => json!(text),
        parts => parts.iter().map(compiled_part).collect(),
    }
}

fn compiled_part(part: &Part) -> Value {
    let listed = |branches: &[(String, Vec<Part>)]| -> Value {
        let each = branches.iter();
        let each = each.map(|(selector, parts)| (selector.clone(), compiled(parts)));
        Value::Object(each.collect::<Map<_, _>>())
    };
    match part {
        Part::Text(text) => json!(text),
        Part::Amount => json!(0),
        Part::Argument(name) => json!([name]),
        Part::Plural {
            name,
            is_ordinal,
            offset,
            branches,
        } => {
            let kind = if *is_ordinal { "ordinal" } else { "plural" };
            let mut whole = vec![json!(name), json!(kind), listed(branches)];
            if *offset != 0 {
                whole.push(json!(offset));
            }
            Value::Array(whole)
        }
        Part::Select { name, branches } => json!([name, "select", listed(branches)]),
        Part::Formatted { name, kind, style } => match style {
            Some(style) => json!([name, kind, style]),
            None => json!([name, kind]),
        },
        Part::Tag { name, inside } => json!([name, "tag", compiled(inside)]),
    }
}

pub(crate) fn arguments(parts: &[Part]) -> BTreeMap<String, Argument> {
    let mut found = BTreeMap::new();
    note(parts, &mut found);
    found
}

fn note(parts: &[Part], found: &mut BTreeMap<String, Argument>) {
    for part in parts {
        match part {
            Part::Text(_) | Part::Amount => {}
            Part::Argument(name) => drop(found.entry(name.clone()).or_default()),
            Part::Plural { name, branches, .. } => {
                found.entry(name.clone()).or_default().is_count = true;
                for (_, inside) in branches {
                    note(inside, found);
                }
            }
            Part::Select { name, branches } => {
                let argument = found.entry(name.clone()).or_default();
                let choices = argument.choices.get_or_insert_default();
                let named = branches.iter().map(|(selector, _)| selector);
                choices.extend(named.filter(|name| *name != "other").cloned());
                for (_, inside) in branches {
                    note(inside, found);
                }
            }
            Part::Formatted { name, kind, .. } => {
                let argument = found.entry(name.clone()).or_default();
                argument.is_count |= *kind == "number";
                argument.is_time |= *kind != "number";
            }
            Part::Tag { name, inside } => {
                found.entry(name.clone()).or_default().is_tag = true;
                note(inside, found);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{arguments, compiled, parse};

    fn shown(text: &str) -> String {
        match parse(text) {
            Ok(parts) => compiled(&parts).to_string(),
            Err(error) => format!("error: {error}"),
        }
    }

    #[test]
    fn messages_compile_to_small_data() {
        for (text, expected) in [
            ("", r#""""#),
            ("Hello", r#""Hello""#),
            ("Hi { name }!", r#"["Hi ",["name"],"!"]"#),
            (
                "{n, plural, =0 {none} one {# file} other {# files}}",
                r#"[["n","plural",{"=0":"none","one":[0," file"],"other":[0," files"]}]]"#,
            ),
            (
                "{n,plural,offset:1 other{#}}",
                r#"[["n","plural",{"other":[0]},1]]"#,
            ),
            (
                "{n, selectordinal, one {#st} other {#th}}",
                r#"[["n","ordinal",{"one":[0,"st"],"other":[0,"th"]}]]"#,
            ),
            (
                "{n, plural, other {{g, select, a {# x} other {y}}}}",
                r##"[["n","plural",{"other":[["g","select",{"a":"# x","other":"y"}]]}]]"##,
            ),
            (
                "{n, plural, other {<b>#</b>}}",
                r#"[["n","plural",{"other":[["b","tag",[0]]]}]]"#,
            ),
            ("<b>a</b> 1 < 2 <3", r#"[["b","tag","a"]," 1 < 2 <3"]"#),
            ("a<br/>b", r#""a<br/>b""#),
            ("It's '{x}' ''q''", r#""It's {x} 'q'""#),
            ("x}", r#""x}""#),
            ("# '#'", r##""# '#'""##),
            (
                "{0} {n, number, percent}",
                r#"[["0"]," ",["n","number","percent"]]"#,
            ),
            (
                "{n, number, ::currency/EUR .00}",
                r#"[["n","number",{"style":"currency","currency":"EUR","minimumFractionDigits":2,"maximumFractionDigits":2}]]"#,
            ),
            (
                "{d, date, ::yyyyMMMd} {d, time, ::jmm} {d, date}",
                r#"[["d","date",{"year":"numeric","month":"short","day":"numeric"}]," ",["d","time",{"hour":"numeric","minute":"2-digit"}]," ",["d","date"]]"#,
            ),
        ] {
            assert_eq!(shown(text), expected, "{text}");
        }
    }

    #[test]
    fn broken_messages_say_what_is_wrong() {
        for (text, expected) in [
            ("{x", "the argument `x` is malformed"),
            ("{}", "`{` has no argument name after it"),
            ("{{x}}", "`{` has no argument name after it"),
            ("{a.b}", "the argument `a` is malformed"),
            ("<b>hi", "the tag `<b>` is not closed"),
            ("<b>hi</i>", "`</i>` closes `<b>`"),
            ("hi</b>", "`</` closes a tag that is not open"),
            ("{n, spellout}", "`spellout` is not a type of argument"),
            ("{n, plural, one {a}}", "`n` has no `other` branch"),
            (
                "{n, plural, =0.5 {a} other {b}}",
                "the branch `=0` of `n` has no text",
            ),
            (
                "{n, plural, one {a} one {b} other {c}}",
                "`n` has the branch `one` twice",
            ),
        ] {
            assert_eq!(shown(text), format!("error: {expected}"), "{text}");
        }
    }

    #[test]
    fn arguments_know_their_types() {
        let parts =
            parse("<b>{name}</b> {n, plural, other {#}} {d, date} {g, select, x {} other {}}");
        let found = arguments(&parts.unwrap_or_default());
        assert_eq!(
            found.keys().collect::<Vec<_>>(),
            ["b", "d", "g", "n", "name"]
        );
        assert!(found["b"].is_tag && found["d"].is_time && found["n"].is_count);
        assert_eq!(
            found["g"].choices.iter().flatten().collect::<Vec<_>>(),
            ["x"]
        );
    }
}
