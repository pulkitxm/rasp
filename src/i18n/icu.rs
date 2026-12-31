use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use skeleton::is_space;

mod skeleton;

const DEEPEST: usize = 64;
const LARGEST: i64 = 9_007_199_254_740_991;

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
    Source {
        bare: String,
        filled: Option<String>,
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

pub(crate) fn unreadable(text: &str) -> Vec<Part> {
    let bare = if has_quotes(text) { "" } else { text };
    vec![Part::Source {
        bare: bare.to_owned(),
        filled: None,
    }]
}

fn has_quotes(text: &str) -> bool {
    let mut after = text.split('\'').skip(1);
    text.contains("''") || after.any(|after| after.starts_with(['{', '}', '<', '>']))
}

const fn is_name(c: char) -> bool {
    !matches!(c, '\t'..='\r' | ' '..='/' | ':'..='@' | '['..='^' | '`' | '{'..='~' | '\u{85}' | '\u{a0}'..='\u{a7}' | '\u{a9}' | '\u{ab}' | '\u{ac}' | '\u{ae}' | '\u{b0}' | '\u{b1}' | '\u{b6}' | '\u{bb}' | '\u{bf}' | '\u{d7}' | '\u{f7}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2010}'..='\u{2029}' | '\u{202f}'..='\u{203e}' | '\u{2041}'..='\u{2053}' | '\u{2055}'..='\u{205f}' | '\u{2190}'..='\u{245f}' | '\u{2500}'..='\u{2775}' | '\u{2794}'..='\u{2bff}' | '\u{2e00}'..='\u{2e7f}' | '\u{3000}'..='\u{3003}' | '\u{3008}'..='\u{3020}' | '\u{3030}' | '\u{fd3e}' | '\u{fd3f}' | '\u{fe45}' | '\u{fe46}')
}

const fn is_tag_name(c: char) -> bool {
    matches!(c, '-' | '.' | '_' | '\u{b7}' | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{37d}' | '\u{37f}'..='\u{1fff}' | '\u{200c}' | '\u{200d}' | '\u{203f}' | '\u{2040}' | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}' | '\u{3001}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}' | '\u{10000}'..='\u{effff}')
        || c.is_ascii_alphanumeric()
}

const fn is_trimmed(c: char) -> bool {
    c == '\u{feff}' || c != '\u{85}' && c.is_whitespace()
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
        drop(self.take_while(is_space));
    }

    fn message(&mut self, depth: usize, within: Within, in_tag: bool) -> Parsed<Vec<Part>> {
        if depth > DEEPEST {
            return Err(format!("it is nested deeper than {DEEPEST} levels"));
        }
        let mut parts: Vec<Part> = Vec::new();
        while let Some(next) = self.peek() {
            let part = match next {
                '{' => self.argument(depth)?,
                '}' if depth > 0 => break,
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
                '<' if self.after().is_some_and(|c| c.is_ascii_alphabetic()) => {
                    self.tag(depth, within)?
                }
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
        let before = self.at;
        self.space();
        let gap = self.text.get(before..self.at).unwrap_or("").to_owned();
        if self.take("/>") {
            let filled = format!("<{name}/>");
            return Ok(if gap.is_empty() || has_quotes(self.text) {
                Part::Text(filled)
            } else {
                Part::Source {
                    bare: format!("<{name}{gap}/>"),
                    filled: Some(filled),
                }
            });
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
                let (offset, first) = self.offset()?;
                let branches = self.branches(&name, first, depth, Within::Plural)?;
                Part::Plural {
                    name,
                    is_ordinal: kind == "selectordinal",
                    offset,
                    branches,
                }
            }
            "select" => {
                self.comma(&name)?;
                let first = self.take_while(is_name);
                let branches = self.branches(&name, first, depth, Within::Select)?;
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

    fn offset(&mut self) -> Parsed<(i64, String)> {
        let first = self.take_while(is_name);
        if first != "offset" {
            return Ok((0, first));
        }
        if !self.take(":") {
            return Err("`offset` needs a `:` after it".to_owned());
        }
        self.space();
        let number = self.whole_number();
        let number = number.ok_or("`offset:` needs a whole number")?;
        self.space();
        Ok((number, self.take_while(is_name)))
    }

    fn whole_number(&mut self) -> Option<i64> {
        let is_negative = !self.take("+") && self.take("-");
        let digits = self.take_while(|c| c.is_ascii_digit());
        let number: i64 = digits.parse().ok()?;
        (number <= LARGEST).then_some(if is_negative { -number } else { number })
    }

    fn selector(&mut self, within: Within) -> Parsed<String> {
        let start = self.at;
        if within != Within::Plural || !self.take("=") {
            return Ok(String::new());
        }
        let number = self.whole_number();
        _ = number.ok_or("`=` needs a whole number after it")?;
        Ok(self.text.get(start..self.at).unwrap_or("").to_owned())
    }

    fn branches(
        &mut self,
        name: &str,
        first: String,
        depth: usize,
        within: Within,
    ) -> Parsed<Vec<(String, Vec<Part>)>> {
        let mut branches: Vec<(String, Vec<Part>)> = Vec::new();
        let mut selector = first;
        loop {
            if selector.is_empty() {
                selector = self.selector(within)?;
            }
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
            selector = self.take_while(is_name);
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
        while let Some(next) = self.peek() {
            match next {
                '\'' => {
                    self.at += 1;
                    let end = self.rest().find('\'').ok_or("a quote is not closed")?;
                    self.at += end;
                }
                '}' => break,
                _ => {}
            }
            self.at += next.len_utf8();
        }
        let style = self.text.get(start..self.at).unwrap_or("");
        let style = style.trim_end_matches(is_trimmed);
        if style.is_empty() {
            return Err(format!(
                "the argument `{name}` has no format after the comma"
            ));
        }
        let style = match style.strip_prefix("::") {
            Some(skeleton) if kind == "number" => {
                skeleton::number(skeleton.trim_start_matches(is_trimmed))?
            }
            Some(skeleton) => match skeleton.trim_start_matches(is_trimmed) {
                "" => return Err(format!("the argument `{name}` has an empty skeleton")),
                skeleton => skeleton::date(skeleton)?,
            },
            None => Value::String(style.to_owned()),
        };
        let style = Some(style);
        Ok(Part::Formatted { name, kind, style })
    }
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
        Part::Formatted { name, kind, style } => style
            .as_ref()
            .map_or_else(|| json!([name, kind]), |style| json!([name, kind, style])),
        Part::Tag { name, inside } => json!([name, "tag", compiled(inside)]),
        Part::Source {
            bare,
            filled: Some(filled),
        } => json!([bare, "source", filled]),
        Part::Source { bare, filled: None } => json!([bare, "source"]),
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
            Part::Text(_) | Part::Amount | Part::Source { .. } => {}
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
    use super::{arguments, compiled, parse, unreadable};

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
            ("a<br />b", r#"["a",["<br />","source","<br/>"],"b"]"#),
            ("''<br />", r#""'<br/>""#),
            (
                "{n, plural, offset:+1 =+1 {a} =01 {b} other {c}}",
                r#"[["n","plural",{"=+1":"a","=01":"b","other":"c"},1]]"#,
            ),
            ("{n, number, {x}}", r#"[["n","number","{x"],"}"]"#),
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
    fn number_skeletons_mean_what_they_mean_in_next_intl() {
        for (skeleton, expected) in [
            (
                ".00/w",
                r#"{"minimumFractionDigits":2,"maximumFractionDigits":2,"trailingZeroDisplay":"stripIfInteger"}"#,
            ),
            (
                ".0#",
                r#"{"minimumFractionDigits":1,"maximumFractionDigits":2}"#,
            ),
            (".00*", r#"{"minimumFractionDigits":2}"#),
            (".##", r#"{"maximumFractionDigits":2}"#),
            ("@@+", r#"{"minimumSignificantDigits":2}"#),
            (
                "@@#r",
                r#"{"roundingPriority":"morePrecision","minimumSignificantDigits":2,"maximumSignificantDigits":3}"#,
            ),
            ("percent scale/100", r#"{"style":"percent","scale":100}"#),
            ("%x100", r#"{"style":"percent","scale":100}"#),
            ("scale/.5", r#"{"scale":0.5}"#),
            ("scale/x", "{}"),
            ("scale/1000>", r#"{"scale":1000}"#),
            ("scale/1.5e", r#"{"scale":1.5}"#),
            ("integer-width/x*00>", r#"{"minimumIntegerDigits":2}"#),
            ("unit-width-iso-code", r#"{"currencyDisplay":"symbol"}"#),
            (
                "measure-unit/length-meter",
                r#"{"style":"unit","unit":"meter"}"#,
            ),
            (
                "EE+!00",
                r#"{"notation":"engineering","signDisplay":"always","minimumIntegerDigits":2}"#,
            ),
            ("integer-width/*00", r#"{"minimumIntegerDigits":2}"#),
            ("group-min2 latin nonsense", "{}"),
        ] {
            let text = format!("{{n, number, ::{skeleton}}}");
            assert_eq!(
                shown(&text),
                format!(r#"[["n","number",{expected}]]"#),
                "{skeleton}"
            );
        }
        for skeleton in [
            "E",
            "+",
            "##",
            ".0//w",
            "integer-width",
            "integer-width/+00",
            "measure-unit",
        ] {
            let text = format!("{{n, number, ::{skeleton}}}");
            assert!(shown(&text).starts_with("error: "), "{skeleton}");
        }
    }

    #[test]
    fn date_skeletons_mean_what_they_mean_in_next_intl() {
        for (skeleton, expected) in [
            (
                "GGGGyyMMdd",
                r#"{"era":"long","year":"2-digit","month":"2-digit","day":"2-digit"}"#,
            ),
            ("EEEEE LLLL", r#"{"weekday":"narrow","month":"long"}"#),
            (
                "jjmmss",
                r#"{"hour":"2-digit","minute":"2-digit","second":"2-digit"}"#,
            ),
            (
                "Jm",
                r#"{"hourCycle":"h23","hour":"numeric","minute":"numeric"}"#,
            ),
            (
                "hmazzzz",
                r#"{"hourCycle":"h12","hour":"numeric","minute":"numeric","hour12":true,"timeZoneName":"long"}"#,
            ),
            ("y'dd'M", r#"{"year":"numeric","month":"numeric"}"#),
            (
                "y'jj'M",
                r#"{"hour":"2-digit","year":"numeric","month":"numeric"}"#,
            ),
            ("S?", "{}"),
        ] {
            let text = format!("{{d, date, ::{skeleton}}}");
            assert_eq!(
                shown(&text),
                format!(r#"[["d","date",{expected}]]"#),
                "{skeleton}"
            );
        }
        for skeleton in ["Y", "Q", "w", "D", "eee", "B", "O", "x"] {
            let text = format!("{{d, date, ::{skeleton}}}");
            assert!(shown(&text).starts_with("error: "), "{skeleton}");
        }
    }

    #[test]
    fn unreadable_texts_are_shown_only_without_values() {
        let shown = |text: &str| compiled(&unreadable(text)).to_string();
        assert_eq!(shown("a {b"), r#"[["a {b","source"]]"#);
        assert_eq!(shown("it''s {b"), r#"[["","source"]]"#);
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
            ("<b>}</b>", "the tag `<b>` is not closed"),
            ("{\u{a0}n}", "`{` has no argument name after it"),
            (
                "{n, plural, offset {a} other {b}}",
                "`offset` needs a `:` after it",
            ),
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
