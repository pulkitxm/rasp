use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Level {
    Release(u8),
    Preview(u8),
    Newest,
}

impl Level {
    pub(crate) fn flag(self) -> Option<String> {
        match self {
            Self::Newest => None,
            Self::Preview(version) => Some(format!("--use-version=java-{version}-preview")),
            Self::Release(version @ ..=8) => Some(format!("--use-version=java-1.{version}")),
            Self::Release(version) => Some(format!("--use-version=java-{version}")),
        }
    }

    pub(crate) fn asked_for(self, problem: &Problem) -> Option<Self> {
        let version = |pattern: &Regex| -> Option<u8> {
            pattern
                .captures(&problem.reason)?
                .get(1)?
                .as_str()
                .parse()
                .ok()
        };
        version(&RESERVED)
            .and_then(|version| version.checked_sub(1))
            .map(Self::Release)
            .or_else(|| version(&PREVIEW).map(Self::Preview))
            .filter(|level| *level < self)
    }

    pub(crate) fn for_old_name(self, problem: &Problem, text: &str) -> Option<Self> {
        let (line, column) = problem.place.filter(|_| problem.may_be_an_old_name())?;
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        let mut before: Vec<&str> = lines.by_ref().take(line.checked_sub(1)?).collect();
        let units: Vec<u16> = lines
            .next()?
            .encode_utf16()
            .take(column.checked_sub(1)?)
            .collect();
        let last = String::from_utf16_lossy(&units);
        before.push(&last);
        let before = before.join("\n");
        let before = ASIDE.replace_all(&before, " ");
        let statement = before.rsplit([';', '{', '}']).next()?;
        let holds = |name: &str| {
            statement
                .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
                .any(|word| word == name)
        };
        let level = if holds("enum") {
            Self::Release(4)
        } else if holds("var") {
            Self::Release(9)
        } else if holds("record") {
            Self::Release(13)
        } else {
            return None;
        };
        (level < self).then_some(level)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Problem {
    pub(crate) place: Option<(usize, usize)>,
    pub(crate) reason: String,
}

impl Problem {
    pub(crate) fn read(message: &str, file: &str) -> Self {
        let message = message.replace(file, "");
        let first = message.lines().next().unwrap_or_default().trim();
        let place = PLACED
            .captures(first)
            .or_else(|| LOCATION.captures(&message));
        let part = |at: usize| Some(place.as_ref()?.get(at)?.as_str());
        let number = |at: usize| part(at)?.parse().ok();
        Self {
            place: number(1).zip(number(2)),
            reason: part(3).unwrap_or(first).to_owned(),
        }
    }

    pub(crate) fn may_be_an_old_name(&self) -> bool {
        self.reason.starts_with("Encountered ")
    }

    pub(crate) fn only_needs_newer_java(&self) -> bool {
        NEWER.is_match(&self.reason)
    }

    pub(crate) fn followed_by(mut self, error: &anyhow::Error) -> Self {
        self.reason = format!("{}; the second run ended with {error:#}", self.reason);
        self
    }

    pub(crate) const fn stopped(reason: String) -> Self {
        Self {
            place: None,
            reason,
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some((line, column)) = self.place {
            write!(f, "{line}:{column}: ")?;
        }
        f.write_str(&self.reason)
    }
}

#[expect(
    clippy::expect_used,
    reason = "the patterns are constants exercised by the tests"
)]
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("valid pmd pattern")
}

static ASIDE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?s)/\*.*?\*/|//[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'"#));

static RESERVED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^Since Java (?:1\.)?(\d+), '\w+' is reserved"));

static PREVIEW: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^[\w ,]+ is a preview feature of JDKs? (?:\d+ to )?(\d+)\b"));

static NEWER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"^[\w ,-]+ (?:are a feature of Java|is a preview feature of JDKs?) .*, you should select your language version accordingly$",
    )
});

static PLACED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:Parse|Lex|Semantic)Exception: .*?(?: at line |:)(\d+)(?:, column |:)(\d+): (.*)$")
});

static LOCATION: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?m)^\s*\[\d+:Location=.*:(\d+):(\d+)\]$"));

#[cfg(test)]
mod tests {
    use super::{Level, Problem};

    #[test]
    fn a_word_that_became_reserved_asks_for_the_release_before_it() {
        for (message, level, flag) in [
            (
                "ParseException: Parse exception in file 'V.java' at line 1, column 24: Since Java 10, 'var' is reserved and cannot be used as a type name",
                Level::Release(9),
                "--use-version=java-9",
            ),
            (
                "ParseException: Parse exception in file 'E.java' at line 1, column 42: Since Java 1.5, 'enum' is reserved and cannot be used as an identifier",
                Level::Release(4),
                "--use-version=java-1.4",
            ),
            (
                "ParseException: Parse exception in file 'P.java' at line 1, column 52: Primitive types in patterns instanceof and switch is a preview feature of JDK 27, you should select your language version accordingly",
                Level::Preview(27),
                "--use-version=java-27-preview",
            ),
            (
                "ParseException: Parse exception in file 'P.java' at line 1, column 2: Some words is a preview feature of JDKs 26 to 27, you should select your language version accordingly",
                Level::Preview(27),
                "--use-version=java-27-preview",
            ),
        ] {
            let problem = Problem::read(message, "P.java");
            assert_eq!(Level::Newest.asked_for(&problem), Some(level), "{message}");
            assert_eq!(level.flag().as_deref(), Some(flag));
        }
        assert_eq!(Level::Newest.flag(), None);
    }

    #[test]
    fn a_level_never_goes_back_up() {
        let reason = |text: &str| Problem {
            place: None,
            reason: text.to_owned(),
        };
        let var = reason("Since Java 10, 'var' is reserved and cannot be used as a type name");
        let preview = reason("Primitive types in patterns is a preview feature of JDK 27, you");
        let missing = reason("Unnamed variables are a feature of Java 22, you should");
        assert_eq!(Level::Preview(27).asked_for(&var), Some(Level::Release(9)));
        assert_eq!(Level::Preview(27).asked_for(&preview), None);
        assert_eq!(Level::Release(9).asked_for(&preview), None);
        assert_eq!(Level::Release(9).asked_for(&var), None);
        assert_eq!(Level::Newest.asked_for(&missing), None);
    }

    #[test]
    fn a_statement_that_uses_a_keyword_as_a_name_asks_for_an_older_level() {
        let enums = Some(Level::Release(4));
        let var = Some(Level::Release(9));
        for (text, want) in [
            ("class T {\r\n  é😀; enum\u{1}.next();\r\n}\r\n", enums),
            ("\u{feff}class T { void f() { enum\u{1}.next();", enums),
            ("{ enum /* c */ \u{1}.next();", enums),
            ("{ enum // c\n    \u{1}.next();", enums),
            ("{ enum /* ; */ \u{1}.next();", enums),
            (
                "{ call(enum, \";\", ';', '\\'', \"\\\";\", x\u{1}[] a);",
                enums,
            ),
            ("{ a(); // enum\n b\u{1} c;", None),
            ("{\r  int x;\r  enum\u{1}.next();\r}", enums),
            ("{\n\tenum\r\n\t\t\u{1}.next();", enums),
            ("{ call(a, enum\u{1}.next(), var);", enums),
            ("{ var\u{1}[] a;", var),
            ("{ for (var[] \u{1}p : o) {}", var),
            ("{ record r \u{1}= null;", Some(Level::Release(13))),
            ("{ enum.next(); a\u{1} b;", None),
            ("{ myenum\u{1}.next(); $var\u{1}[] a; }", None),
            ("enum A { B } \u{1};", None),
        ] {
            let before = text.split('\u{1}').next().unwrap();
            let before = before.replace("\r\n", "\n").replace('\r', "\n");
            let last = before.trim_start_matches('\u{feff}').rsplit('\n').next();
            let problem = Problem {
                place: Some((
                    before.matches('\n').count() + 1,
                    last.unwrap().encode_utf16().count() + 1,
                )),
                reason: "Encountered \".\".".to_owned(),
            };
            let text = text.replace('\u{1}', "");
            assert_eq!(Level::Newest.for_old_name(&problem, &text), want, "{text}");
            assert_eq!(Level::Release(4).for_old_name(&problem, &text), None);
        }
    }

    #[test]
    fn a_place_outside_the_text_or_another_problem_asks_for_no_level() {
        for (place, reason) in [
            (Some((9, 1)), "Encountered \".\"."),
            (Some((0, 0)), "Encountered \".\"."),
            (None, "Encountered \".\"."),
            (Some((1, 8)), "\".\" (46), after : \"\""),
        ] {
            let problem = Problem {
                place,
                reason: reason.to_owned(),
            };
            assert_eq!(Level::Newest.for_old_name(&problem, "{ enum .f();"), None);
        }
    }

    #[test]
    fn the_error_of_a_rule_asks_for_no_level() {
        let message =
            "XPathException: Exception: at line 3, column 4: Since Java 10, 'var' is reserved";
        let problem = Problem::read(message, "T.java");
        assert_eq!(Level::Newest.asked_for(&problem), None);
        assert_eq!(problem.reason, message);
    }

    #[test]
    fn a_missing_feature_is_told_from_broken_code() {
        let newer = |text: &str| {
            Problem {
                place: None,
                reason: text.to_owned(),
            }
            .only_needs_newer_java()
        };
        assert!(newer(
            "Foreach loops are a feature of Java 1.5, you should select your language version accordingly"
        ));
        assert!(newer(
            "Primitive types in patterns instanceof and switch is a preview feature of JDK 27, you should select your language version accordingly"
        ));
        assert!(!newer("Encountered \";\"."));
        assert!(!newer(
            "Since Java 10, 'var' is reserved and cannot be used as a type name"
        ));
    }

    #[test]
    fn words_from_the_source_or_the_path_ask_for_no_level() {
        let path = "at line 3, column 4: Since Java 10, 'var' is reserved/T.java";
        let lexical = |text: &str| {
            format!("LexException: Lexical error in file '{path}' at line 1, column 60: {text}")
        };
        for message in [
            lexical("\"\\n\" (10), after : \"\\\"is a preview feature of JDK 21; }\""),
            lexical("\"\\n\" (10), after : \"\\\"Since Java 10, 'var' is reserved\""),
            lexical("Encountered <EOF>."),
        ] {
            let problem = Problem::read(&message, path);
            assert_eq!(Level::Newest.asked_for(&problem), None, "{message}");
            assert_eq!(problem.place, Some((1, 60)), "{message}");
        }
    }

    #[test]
    fn a_problem_carries_its_place_and_reason() {
        for (file, message, place, reason) in [
            (
                "a b/T.java",
                "ParseException: Parse exception in file 'a b/T.java' at line 60, column 14: Encountered <IDENTIFIER: \"BoolValue\">.\nWas expecting:\n    \")\" ...",
                Some((60, 14)),
                "Encountered <IDENTIFIER: \"BoolValue\">.",
            ),
            (
                "T.java",
                "LexException: Lexical error in file 'T.java' at line 5, column 1: \"\\n\" (10), after : \"x\" (in lexical state DEFAULT)",
                Some((5, 1)),
                "\"\\n\" (10), after : \"x\" (in lexical state DEFAULT)",
            ),
            (
                r"C:\a\T.java",
                "SemanticException: Error in file 'C:\\a\\T.java': at C:\\a\\T.java:293:9: Mismatched generic count on unresolved type \"ParamMap\" (missing aux-classpath?)",
                Some((293, 9)),
                "Mismatched generic count on unresolved type \"ParamMap\" (missing aux-classpath?)",
            ),
            (
                "a/T.java",
                "SemanticException: Error: at a/T.java:36:68: Cannot parameterize java/lang/Record with [K, V], expecting  0 type arguments\nException Context:\n\t[1:Resolving type of=!debug only! [ClassType:36:68]Record<K, V>]",
                Some((36, 68)),
                "Cannot parameterize java/lang/Record with [K, V], expecting  0 type arguments",
            ),
            (
                "a/T.java",
                "ContextedRuntimeException: java.lang.NullPointerException: \"info\" is null\nException Context:\n\t[1:Resolving type of=!debug only! [MethodCall:402:91]Single.just(true)]\n\t[2:Location=!debug only! a/T.java:402:91]\n----",
                Some((402, 91)),
                "ContextedRuntimeException: java.lang.NullPointerException: \"info\" is null",
            ),
            (
                "T.java",
                "StackOverflowError: null",
                None,
                "StackOverflowError: null",
            ),
            ("T.java", "", None, ""),
        ] {
            let want = Problem {
                place,
                reason: reason.to_owned(),
            };
            assert_eq!(Problem::read(message, file), want);
        }
    }
}
