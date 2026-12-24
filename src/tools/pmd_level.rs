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
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Problem {
    pub(crate) line: usize,
    pub(crate) column: usize,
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
        let number = |at: usize| part(at).and_then(|text| text.parse().ok()).unwrap_or(1);
        Self {
            line: number(1),
            column: number(2),
            reason: part(3).unwrap_or(first).to_owned(),
        }
    }
}

#[expect(
    clippy::expect_used,
    reason = "the patterns are constants exercised by the tests"
)]
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("valid pmd pattern")
}

static RESERVED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^Since Java (?:1\.)?(\d+), '\w+' is reserved"));

static PREVIEW: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^[\w ,]+ is a preview feature of JDKs? (?:\d+ to )?(\d+)\b"));

static PLACED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\w+Exception: .*?(?: at line |:)(\d+)(?:, column |:)(\d+): (.*)$"));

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
            line: 1,
            column: 1,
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
            assert_eq!((problem.line, problem.column), (1, 60), "{message}");
        }
    }

    #[test]
    fn a_problem_carries_its_place_and_reason() {
        for (file, message, line, column, reason) in [
            (
                "a b/T.java",
                "ParseException: Parse exception in file 'a b/T.java' at line 60, column 14: Encountered <IDENTIFIER: \"BoolValue\">.\nWas expecting:\n    \")\" ...",
                60,
                14,
                "Encountered <IDENTIFIER: \"BoolValue\">.",
            ),
            (
                "T.java",
                "LexException: Lexical error in file 'T.java' at line 5, column 1: \"\\n\" (10), after : \"x\" (in lexical state DEFAULT)",
                5,
                1,
                "\"\\n\" (10), after : \"x\" (in lexical state DEFAULT)",
            ),
            (
                r"C:\a\T.java",
                "SemanticException: Error in file 'C:\\a\\T.java': at C:\\a\\T.java:293:9: Mismatched generic count on unresolved type \"ParamMap\" (missing aux-classpath?)",
                293,
                9,
                "Mismatched generic count on unresolved type \"ParamMap\" (missing aux-classpath?)",
            ),
            (
                "a/T.java",
                "SemanticException: Error: at a/T.java:36:68: Cannot parameterize java/lang/Record with [K, V], expecting  0 type arguments\nException Context:\n\t[1:Resolving type of=!debug only! [ClassType:36:68]Record<K, V>]",
                36,
                68,
                "Cannot parameterize java/lang/Record with [K, V], expecting  0 type arguments",
            ),
            (
                "a/T.java",
                "ContextedRuntimeException: java.lang.NullPointerException: \"info\" is null\nException Context:\n\t[1:Resolving type of=!debug only! [MethodCall:402:91]Single.just(true)]\n\t[2:Location=!debug only! a/T.java:402:91]\n----",
                402,
                91,
                "ContextedRuntimeException: java.lang.NullPointerException: \"info\" is null",
            ),
            (
                "T.java",
                "StackOverflowError: null",
                1,
                1,
                "StackOverflowError: null",
            ),
            ("T.java", "", 1, 1, ""),
        ] {
            let want = Problem {
                line,
                column,
                reason: reason.to_owned(),
            };
            assert_eq!(Problem::read(message, file), want);
        }
    }
}
