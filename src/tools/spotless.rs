use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};

use anyhow::{Result, bail};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use regex::{Captures, Regex};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Fence {
    open: String,
    close: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Settings {
    pub(super) fences: Option<Vec<Fence>>,
    pub(super) targets: Option<Vec<String>>,
    pub(super) excludes: Option<Vec<String>>,
    pub(super) overrides: Option<Vec<(String, String)>>,
    pub(super) unread: BTreeSet<String>,
}

const LINE_ENDINGS: &str = "lineEndings ";

const ASSIGNED: &[&str] = &["ratchetFrom"];

const NAMED: &[&str] = &[
    "addStep",
    "biome",
    "clangFormat",
    "cleanthat",
    "clearSteps",
    "custom",
    "eclipseWtp",
    "expandWildcardImports",
    "forbidModuleImports",
    "forbidRegex",
    "forbidWildcardImports",
    "formatAnnotations",
    "idea",
    "indent",
    "indentWithTabs",
    "jsr223",
    "leadingSpacesToTabs",
    "licenseHeader",
    "licenseHeaderFile",
    "nativeCmd",
    "prettier",
    "princeOfSpace",
    "ratchetFrom",
    "removeWildcardImports",
    "replace",
    "replaceRegex",
    "replaceStaticImports",
    "shortenFullyQualifiedTypes",
    "tableTestFormatter",
    "targetExcludeIfContentContains",
    "targetExcludeIfContentContainsRegex",
    "toggleOffOnRegex",
    "withinBlocks",
    "withinBlocksRegex",
];

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

static NAME: LazyLock<Regex> = LazyLock::new(|| {
    compile(r#"(?m)(?:^|[^\w.$\-])([a-z][A-Za-z0-9]+)(\s*[({]|\s*=|[ \t]*"|[ \t]+[\w\[$])"#)
});
static LITERAL: LazyLock<Regex> = LazyLock::new(|| compile(r#""([^"\n]*)"|'([^'\n]*)'"#));
static FENCE_CALL: LazyLock<Regex> = LazyLock::new(|| {
    compile(r#"\btoggleOffOn(?:\s*\(((?:"[^"\n]*"|'[^'\n]*'|[^)"'])*)\)|[ \t]+([^\n}]*))"#)
});
static WORD: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?m)^[ \t]*import\s+((?:static\s+)?[\w$.*]+)|[\w$]+"));
static JAVA_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"(?s)"""(?:[^\\]|\\.)*?"""|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|//[^\n]*|/\*.*?\*/"#,
    )
});
static EXCLUDE_CALL: LazyLock<Regex> = LazyLock::new(|| call("targetExclude"));
static EXCLUDE: LazyLock<Regex> = LazyLock::new(|| compile(r"\btargetExclude\b"));
static TARGET_CALL: LazyLock<Regex> = LazyLock::new(|| call("target"));
static TARGET: LazyLock<Regex> = LazyLock::new(|| compile(r"\btarget\b"));
static PLUGIN: LazyLock<Regex> = LazyLock::new(|| compile("(?s)<plugin>.*?</plugin>"));
static TAG: LazyLock<Regex> = LazyLock::new(|| compile(r"<([^>\s]*)[^>]*>"));
static ENDINGS: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"\b(?:lineEndings|setLineEndings)\b(?:[^\n;}]*?\b([A-Z][A-Z_]+)\b)?")
});
static ENDINGS_TAG: LazyLock<Regex> =
    LazyLock::new(|| compile(r"<lineEndings>\s*(\w+)\s*</lineEndings>"));
static SKIPPED: LazyLock<Regex> = LazyLock::new(|| compile(r"<skip>\s*(?:true\b|\$)"));
static STYLE_FROM_ELSEWHERE: LazyLock<Regex> = LazyLock::new(|| compile(r"<style>[^<]*\$"));
static STYLE_CALL: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"\bgoogleJavaFormat\b[^\n]*(?:\n[ \t]*)?\.\s*style\s*\(\s*([\w.$]+)")
});
static JAVA_TAG: LazyLock<Regex> = LazyLock::new(|| compile("(?s)<java>.*?</java>"));
static FENCE_TAG: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?s)<toggleOffOn\s*(?:/>|>(.*?)</toggleOffOn>)"));
static OFF_TAG: LazyLock<Regex> = LazyLock::new(|| compile(r"<off>\s*([^<]*?)\s*</off>"));
static ON_TAG: LazyLock<Regex> = LazyLock::new(|| compile(r"<on>\s*([^<]*?)\s*</on>"));
static EXCLUDE_TAG: LazyLock<Regex> =
    LazyLock::new(|| compile(r"<exclude>\s*([^<]*?)\s*</exclude>"));
static INCLUDE_TAG: LazyLock<Regex> =
    LazyLock::new(|| compile(r"<include>\s*([^<]*?)\s*</include>"));

fn group(pattern: &Regex, text: &str) -> Option<String> {
    let found = pattern.captures(text)?;
    Some(found.iter().skip(1).flatten().next()?.as_str().to_owned())
}

fn groups(pattern: &Regex, text: &str) -> Vec<String> {
    pattern
        .captures_iter(text)
        .filter_map(|found| Some(found.iter().skip(1).flatten().next()?.as_str().to_owned()))
        .collect()
}

pub(super) fn call(name: &str) -> Regex {
    let glob = r#"(?:"[^"$\n]*"|'[^'\n]*')"#;
    compile(&format!(
        r"\b{name}(?:\s*\(\s*|[ \t]+)({glob}(?:\s*,\s*{glob})*)(?:\s*,\s*\)|[ \t]*([^\n]?))"
    ))
}

fn globs(from: &str, call: &Regex) -> Option<Vec<String>> {
    let call = call.captures(from)?;
    let is_first = call.get(0)?.start() == 0;
    let ends = call
        .get(2)
        .is_none_or(|next| matches!(next.as_str(), "" | ")" | "}" | ";"));
    (is_first && ends).then(|| groups(&LITERAL, call.get(1).map_or("", |given| given.as_str())))
}

pub(super) fn every_target(text: &str, plain: &str) -> Option<Vec<String>> {
    let calls = TARGET.find_iter(plain);
    let read = calls.map(|call| globs(text.get(call.start()..)?, &TARGET_CALL));
    Some(read.collect::<Option<Vec<_>>>()?.concat())
}

fn without_comments(java: &str) -> String {
    JAVA_TOKEN
        .replace_all(java, |token: &Captures<'_>| {
            let token = token.get(0).map_or("", |token| token.as_str());
            if token.starts_with('/') {
                let kept = |byte| if byte == b'\n' { '\n' } else { ' ' };
                token.bytes().map(kept).collect()
            } else {
                token.to_owned()
            }
        })
        .into_owned()
}

fn matcher(globs: &[String]) -> GlobSet {
    let mut set = GlobSetBuilder::new();
    for glob in globs {
        let glob = glob.trim_start_matches("./");
        let glob = if glob.ends_with('/') {
            format!("{glob}**")
        } else {
            glob.to_owned()
        };
        if let Ok(glob) = GlobBuilder::new(&glob).literal_separator(true).build() {
            _ = set.add(glob);
        }
    }
    set.build().unwrap_or_default()
}

pub(super) fn literals(text: &str) -> Vec<String> {
    groups(&LITERAL, text)
}

pub(super) fn matches_below(globs: &[String], folder: &Path, path: &Path) -> bool {
    path.strip_prefix(folder)
        .is_ok_and(|path| matches(globs, path))
}

fn matches(globs: &[String], path: &Path) -> bool {
    static KNOWN: LazyLock<Mutex<HashMap<Vec<String>, GlobSet>>> = LazyLock::new(Mutex::default);
    if globs.is_empty() {
        return false;
    }
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(set) = known.get(globs) {
        return set.is_match(path);
    }
    let set = matcher(globs);
    let matches = set.is_match(path);
    drop(known.insert(globs.to_vec(), set));
    matches
}

fn named(text: &str) -> BTreeSet<String> {
    NAME.captures_iter(text)
        .filter_map(|call| Some((call.get(1)?.as_str(), call.get(2)?.as_str())))
        .filter(|(name, next)| {
            NAMED.contains(name) && (!next.contains('=') || ASSIGNED.contains(name))
        })
        .map(|(name, _)| name.to_owned())
        .collect()
}

pub(super) fn named_in_tags(xml: &str) -> BTreeSet<String> {
    TAG.captures_iter(xml)
        .filter_map(|tag| Some(tag.get(1)?.as_str().trim_end_matches('/')))
        .filter(|name| NAMED.contains(name))
        .map(str::to_owned)
        .collect()
}

fn line_endings(pattern: &Regex, text: &str) -> Option<String> {
    let value = pattern.captures_iter(text).last()?.get(1);
    match value.map(|value| value.as_str()) {
        Some("PRESERVE") => None,
        Some(value) => Some(format!("{LINE_ENDINGS}{value}")),
        None => Some(LINE_ENDINGS.trim_end().to_owned()),
    }
}

pub(super) fn matters(name: &str, has_crlf: impl Fn() -> bool) -> bool {
    match name.strip_prefix(LINE_ENDINGS) {
        None | Some("MAC_CLASSIC") => true,
        Some("WINDOWS") => !has_crlf(),
        Some("PLATFORM_NATIVE") if cfg!(windows) => !has_crlf(),
        Some(_) => has_crlf(),
    }
}

pub(super) fn in_extension(text: &str) -> Settings {
    let plain = super::build_blocks::without_strings(text);
    let mut settings = Settings {
        unread: named(&plain),
        ..Settings::default()
    };
    settings.unread.extend(line_endings(&ENDINGS, &plain));
    let style = group(&STYLE_CALL, &plain);
    if style.is_some_and(|style| !style.ends_with("AOSP") && !style.ends_with("GOOGLE")) {
        _ = settings.unread.insert("style".to_owned());
    }
    let fences = FENCE_CALL.captures_iter(text).filter(|call| {
        let at = call.get(0).map_or(0, |call| call.start());
        plain
            .get(at..)
            .is_some_and(|rest| rest.starts_with("toggle"))
    });
    if let Some(call) = fences.last() {
        let end = call.get(0).map_or(0, |call| call.end());
        let given = call.iter().skip(1).flatten().next();
        let given = given.map_or("", |given| given.as_str().trim());
        let is_off = plain
            .get(end..)
            .is_some_and(|rest| rest.contains("toggleOffOnDisable"));
        match groups(&LITERAL, given).as_slice() {
            _ if is_off => settings.fences = Some(Vec::new()),
            [] if given.is_empty() => settings.fences = Some(vec![Fence::new("", "")]),
            [open, close] => settings.fences = Some(vec![Fence::new(open, close)]),
            _ => _ = settings.unread.insert("toggleOffOn".to_owned()),
        }
    }
    let mut read = |name: &str, call: &Regex, pattern: &Regex| {
        let last = pattern.find_iter(&plain).last()?;
        let from = text.get(last.start()..).unwrap_or_default();
        let read = globs(from, call);
        if read.is_none() {
            _ = settings.unread.insert(name.to_owned());
        }
        Some(read.unwrap_or_default())
    };
    settings.excludes = read("targetExclude", &EXCLUDE_CALL, &EXCLUDE);
    settings.targets = read("target", &TARGET_CALL, &TARGET);
    settings
}

pub(super) fn plugins_in(pom: &str) -> impl Iterator<Item = &str> {
    PLUGIN
        .find_iter(pom)
        .map(|plugin| plugin.as_str())
        .filter(|plugin| plugin.contains("spotless-maven-plugin"))
}

pub(super) fn in_pom(text: &str) -> Settings {
    let mut settings = Settings::default();
    for plugin in plugins_in(text) {
        if plugin.contains("<ratchetFrom>") {
            _ = settings.unread.insert("ratchetFrom".to_owned());
        }
        if SKIPPED.is_match(plugin) {
            _ = settings.unread.insert("skip".to_owned());
        }
        let endings = line_endings(&ENDINGS_TAG, plugin);
        settings.unread.extend(endings);
        for java in JAVA_TAG.find_iter(plugin) {
            let java = java.as_str();
            settings.unread.extend(named_in_tags(java));
            if STYLE_FROM_ELSEWHERE.is_match(java) {
                _ = settings.unread.insert("style".to_owned());
            }
            for fence in FENCE_TAG.captures_iter(java) {
                let marks = fence.get(1).map_or("", |marks| marks.as_str());
                settings.fences.get_or_insert_default().push(Fence::new(
                    &group(&OFF_TAG, marks).unwrap_or_default(),
                    &group(&ON_TAG, marks).unwrap_or_default(),
                ));
            }
            settings.take_globs(java);
        }
    }
    settings
}

pub(super) fn listed(names: &BTreeSet<String>) -> String {
    let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    names.join(", ")
}

impl Settings {
    pub(super) fn take_globs(&mut self, xml: &str) {
        for glob in groups(&EXCLUDE_TAG, xml) {
            if glob.contains("${") {
                _ = self.unread.insert("excludes".to_owned());
            } else {
                self.excludes.get_or_insert_default().push(glob);
            }
        }
        let includes = groups(&INCLUDE_TAG, xml);
        if includes.iter().any(|glob| glob.contains("${")) {
            _ = self.unread.insert("includes".to_owned());
        } else if !includes.is_empty() {
            self.targets.get_or_insert_default().extend(includes);
        }
    }

    pub(super) fn names(&self) -> BTreeSet<String> {
        let set = [
            ("target", self.targets.is_some()),
            ("targetExclude", self.excludes.is_some()),
            ("toggleOffOn", self.fences.is_some()),
        ];
        let set = set.into_iter().filter(|(_, is_set)| *is_set);
        set.map(|(name, _)| name.to_owned())
            .chain(self.unread.clone())
            .collect()
    }
}

impl Fence {
    fn new(open: &str, close: &str) -> Self {
        let or =
            |given: &str, default: &str| if given.is_empty() { default } else { given }.to_owned();
        Self {
            open: or(open, "spotless:off"),
            close: or(close, "spotless:on"),
        }
    }

    fn blocks(&self, text: &str) -> Vec<Range<usize>> {
        let mut blocks = Vec::new();
        let mut from = 0;
        while let Some(start) = text
            .get(from..)
            .and_then(|rest| rest.find(&self.open))
            .map(|at| from + at)
            && let Some(end) = text
                .get(start + self.open.len()..)
                .and_then(|rest| rest.find(&self.close))
                .map(|at| start + self.open.len() + at + self.close.len())
        {
            blocks.push(start..end);
            from = end;
        }
        blocks
    }

    fn keep(&self, before: &str, after: &str) -> Result<String> {
        let kept = self.blocks(before);
        let blocks = self.blocks(after);
        if kept.is_empty() && blocks.is_empty() {
            return Ok(after.to_owned());
        }
        if kept.len() != blocks.len() {
            bail!(
                "google-java-format moved or removed a {} or {} comment",
                self.open,
                self.close
            );
        }
        if moves(before, &kept, after, &blocks) {
            bail!(
                "google-java-format moves code over a {} or {} comment",
                self.open,
                self.close
            );
        }
        let quoted: Vec<_> = JAVA_TOKEN
            .find_iter(before)
            .filter(|token| token.as_str().starts_with(r#"""""#))
            .map(|token| token.range())
            .collect();
        let quoted_at = |at: usize| quoted.iter().find(|range| range.contains(&at));
        let mut text = String::with_capacity(after.len());
        let mut from = 0;
        for (original, block) in kept.into_iter().zip(blocks) {
            let opened_in = quoted_at(original.start);
            if opened_in != quoted_at(original.end - self.close.len()) {
                bail!(
                    "a text block holds only one of the {} and {} comments",
                    self.open,
                    self.close
                );
            }
            text.push_str(after.get(from..block.start).unwrap_or_default());
            text.push_str(if opened_in.is_some() {
                after.get(block.clone()).unwrap_or_default()
            } else {
                before.get(original).unwrap_or_default()
            });
            from = block.end;
        }
        text.push_str(after.get(from..).unwrap_or_default());
        Ok(text)
    }
}

fn words(text: &str) -> HashMap<&str, usize> {
    let mut words = HashMap::new();
    for word in WORD.captures_iter(text) {
        if let Some(word) = word.get(1).or_else(|| word.get(0)) {
            *words.entry(word.as_str()).or_default() += 1;
        }
    }
    words
}

fn moves(before: &str, kept: &[Range<usize>], after: &str, blocks: &[Range<usize>]) -> bool {
    let (before, after) = (without_comments(before), without_comments(after));
    let (all_before, all_after) = (words(&before), words(&after));
    let count = |words: &HashMap<&str, usize>, word: &str| words.get(word).copied().unwrap_or(0);
    kept.iter().zip(blocks).any(|(original, block)| {
        let inner_before = words(before.get(original.clone()).unwrap_or_default());
        let inner_after = words(after.get(block.clone()).unwrap_or_default());
        inner_before.keys().chain(inner_after.keys()).any(|word| {
            let (in_before, in_after) = (count(&inner_before, word), count(&inner_after, word));
            let out_before = count(&all_before, word).saturating_sub(in_before);
            let out_after = count(&all_after, word).saturating_sub(in_after);
            (in_before > in_after && out_after > out_before)
                || (in_before < in_after && out_after < out_before)
        })
    })
}

pub(super) fn keep_fenced(fences: &[Fence], before: &str, after: String) -> Result<String> {
    fences
        .iter()
        .try_fold(after, |after, fence| fence.keep(before, &after))
}

#[cfg(test)]
mod tests {
    use super::{Fence, Path, in_extension, in_pom, keep_fenced, listed, matches_below};

    #[test]
    fn settings_of_a_gradle_build_are_read_or_named() {
        let found = in_extension(
            "java {\n  target '**/*.java'\n  targetExclude 'old/**'\n  targetExclude '**/gen/**', \"build/\"\n  toggleOffOn()\n  toggleOffOn('fmt:off', 'fmt:on')\n  licenseHeaderFile 'a.txt'\n}\n",
        );
        assert_eq!(found.targets.unwrap(), ["**/*.java"]);
        let excludes = found.excludes.unwrap();
        assert_eq!(excludes, ["**/gen/**", "build/"]);
        assert_eq!(found.fences.unwrap(), [Fence::new("fmt:off", "fmt:on")]);
        assert_eq!(listed(&found.unread), "`licenseHeaderFile`");
        for (file, out) in [
            ("/a/x/gen/A.java", true),
            ("/a/gen/A.java", true),
            ("/a/build/x/A.java", true),
            ("/a/sub/build/A.java", false),
            ("/a/src/A.java", false),
        ] {
            let matches = matches_below(&excludes, Path::new("/a"), Path::new(file));
            assert_eq!(matches, out, "{file}");
        }
        for text in [
            "targetExclude fileTree('build')",
            "targetExclude(\"$buildDir/**\")",
            "targetExclude('a/' + name)",
            "targetExclude('a', layout.buildDirectory)",
            "targetExclude('a')\ntargetExclude(files)",
        ] {
            let found = in_extension(text);
            assert_eq!(listed(&found.unread), "`targetExclude`", "{text}");
            assert_eq!(found.excludes.unwrap(), Vec::<String>::new(), "{text}");
        }
        assert_eq!(
            listed(&in_extension("target fileTree('src')").unread),
            "`target`"
        );
        let found = in_extension(
            "target('app/**/*.java', 'b/*.java',)\ntargetExclude(\n  'app/gen/**',\n)\n",
        );
        assert!(found.unread.is_empty());
        assert_eq!(found.targets.unwrap(), ["app/**/*.java", "b/*.java"]);
        assert_eq!(found.excludes.unwrap(), ["app/gen/**"]);
        let odd = in_extension("toggleOffOn('fmt(off)', 'fmt(on)')");
        assert_eq!(odd.fences.unwrap(), [Fence::new("fmt(off)", "fmt(on)")]);
        let disabled = in_extension("toggleOffOn()\ntoggleOffOnDisable()");
        assert_eq!(disabled.fences.unwrap(), []);
    }

    #[test]
    fn settings_of_a_pom_are_read_from_the_java_block_of_spotless_only() {
        let found = in_pom(
            "<plugin><artifactId>x</artifactId><exclude>all</exclude></plugin><plugin><artifactId>spotless-maven-plugin</artifactId><configuration><java><excludes><exclude>**/gen/**</exclude></excludes><toggleOffOn/><toggleOffOn><off>a</off><on>b</on></toggleOffOn><formatAnnotations/></java></configuration></plugin>",
        );
        assert_eq!(found.excludes.unwrap(), ["**/gen/**"]);
        assert_eq!(
            found.fences.unwrap(),
            [Fence::new("", ""), Fence::new("a", "b")]
        );
        assert_eq!(listed(&found.unread), "`formatAnnotations`");
    }

    #[test]
    fn fenced_text_stays_as_it_was() {
        let fences = [Fence::new("", "")];
        let before = "a  b // spotless:off\n é   x\n// spotless:on\nc  d\n// spotless:off\n";
        let after =
            "a b // spotless:off\n é x\n  // spotless:on\nc d\n// spotless:off\n".to_owned();
        assert_eq!(
            keep_fenced(&fences, before, after).unwrap(),
            "a b // spotless:off\n é   x\n// spotless:on\nc d\n// spotless:off\n"
        );
        drop(keep_fenced(&fences, before, "a b\n".to_owned()).unwrap_err());
    }

    #[test]
    fn code_that_would_cross_a_fence_is_not_lost() {
        let fences = [Fence::new("", "")];
        let keep = |before: &str, after: &str| keep_fenced(&fences, before, after.to_owned());
        let before = "// spotless:off\nimport d.D;\nimport c.C;\n// spotless:on\nimport a.A;\n";
        let after = "// spotless:off\nimport a.A;\nimport c.C;\n// spotless:on\nimport d.D;\n";
        drop(keep(before, after).unwrap_err());
        let unused = "// spotless:off\nimport c.C;\n// spotless:on\nimport a.A;\n";
        assert_eq!(keep(before, unused).unwrap(), before);
        let text =
            "s = \"\"\"\n    a\n    // spotless:off\n    b\n    // spotless:on\n    \"\"\";\n";
        let moved = text.replace("\n    ", "\n  ");
        assert_eq!(keep(text, &moved).unwrap(), moved);
        let half = "s = \"\"\"\n  // spotless:off\n  \"\"\";\n// spotless:on\n";
        drop(keep(half, half).unwrap_err());
    }
}
