use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use rayon::prelude::*;
use regex::Regex;

use super::message::pattern;

use super::formats::line_at;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Usage {
    pub(crate) key: String,
    pub(crate) dynamic: bool,
    pub(crate) rel: String,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

const CODE_EXTS: &[&str] = &[
    "js", "jsx", "ts", "tsx", "mjs", "cjs", "mts", "cts", "vue", "svelte", "astro", "dart", "rb",
    "erb", "haml", "slim", "py", "kt", "java", "swift", "m", "mm", "html", "php", "twig",
];

const STRING: &str = r#"(?:'((?:[^'\\\n]|\\.)*)'|"((?:[^"\\\n]|\\.)*)"|`((?:[^`\\]|\\.)*)`)"#;

static BINDING: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?:const|let|var)\s+(?:\{{\s*t\s*(?::\s*(\w+))?\s*\}}|(\w+))\s*=\s*(?:await\s+)?(?:useTranslations|getTranslations|useTranslation|getFixedT|useScopedI18n|getScopedI18n)\(\s*(?:\{{[^}}]*namespace\s*:\s*{STRING}[^}}]*\}}|{STRING})?"
    ))
});

static ATTRS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"\b(?:i18nKey|i18n-key|keypath|v-t|data-i18n|translate)\s*=\s*\{{?\s*{STRING}"
    ))
});

static FORMATJS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?:<FormattedMessage|<Trans|formatMessage\(|defineMessage\(|\bmsg\(|\bt\()\s*[^>]*?\bid\s*[:=]\s*\{{?\s*{STRING}"
    ))
});

static DART: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?:AppLocalizations\.of\([^)]*\)!?|\bl10n|\bloc|\bS\.of\([^)]*\)|\bS\.current|\bcontext\.l10n|\bAppLocalizations)\??\.(\w+)",
    )
});

static ANDROID: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?:R\.(?:string|plurals|array)\.|@(?:string|plurals|array)/)(\w+)"));

static SWIFT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?:NSLocalizedString\(\s*@?|String\(\s*localized:\s*|LocalizedStringKey\(\s*|LocalizedStringResource\(\s*|\bText\(\s*|\bLabel\(\s*|\bButton\(\s*)"((?:[^"\\]|\\.)*)""#,
    )
});

static GETTEXT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"\b(?:_|gettext|ngettext|pgettext|npgettext|dgettext|__|_n|_x|_e|esc_html__|esc_html_e|esc_attr__)\(\s*{STRING}"
    ))
});

fn call_regex(functions: &[String]) -> Regex {
    let names: Vec<String> = functions.iter().map(|f| regex::escape(f)).collect();
    pattern(&format!(
        r"(?:^|[^\w$.])({})(?:\.(?:rich|markup|raw|has))?\(\s*{STRING}",
        names.join("|")
    ))
}

const DEFAULT_FUNCTIONS: &[&str] = &[
    "t",
    "i18n.t",
    "i18next.t",
    "$t",
    "$tc",
    "$te",
    "$tm",
    "$rt",
    "$_",
    "$i18n.t",
    "i18n.global.t",
    "translate",
    "I18n.t",
    "I18n.translate",
    "tr",
    "this.$t",
    "this.t",
    "props.t",
    "this.props.t",
];

fn unescape(raw: &str) -> String {
    raw.replace("\\'", "'")
        .replace("\\\"", "\"")
        .replace("\\\\", "\\")
}

fn string_of(captures: &regex::Captures<'_>, first: usize) -> Option<(String, bool, usize)> {
    for (offset, group) in [first, first + 1, first + 2].into_iter().enumerate() {
        if let Some(m) = captures.get(group) {
            let text = m.as_str();
            if offset == 2 && text.contains("${") {
                let prefix = text.split("${").next().unwrap_or("");
                return Some((unescape(prefix), true, m.start()));
            }
            return Some((unescape(text), false, m.start()));
        }
    }
    None
}

fn rails_scope(rel: &str) -> Option<String> {
    let rest = rel.strip_prefix("app/views/")?;
    let without_ext = rest.split('.').next()?;
    Some(
        without_ext
            .split('/')
            .map(|s| s.trim_start_matches('_'))
            .collect::<Vec<_>>()
            .join("."),
    )
}

pub(crate) fn scan_file(rel: &str, text: &str, functions: &Regex, separator: &str) -> Vec<Usage> {
    let mut found = Vec::new();
    let mut push = |key: String, dynamic: bool, at: usize| {
        if key.is_empty() && !dynamic {
            return;
        }
        let line = line_at(text, at);
        let line_start = text
            .get(..at)
            .and_then(|p| p.rfind('\n'))
            .map_or(0, |i| i + 1);
        let column = text
            .get(line_start..at)
            .map_or(1, |s| s.chars().count() + 1);
        found.push(Usage {
            key,
            dynamic,
            rel: rel.to_owned(),
            line,
            column,
        });
    };
    let ext = Path::new(rel)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let mut scopes: Vec<(usize, String, String)> = Vec::new();
    for captures in BINDING.captures_iter(text) {
        let var = captures
            .get(1)
            .or_else(|| captures.get(2))
            .map_or("t", |m| m.as_str())
            .to_owned();
        let namespace = string_of(&captures, 3)
            .or_else(|| string_of(&captures, 6))
            .map_or_default(|(ns, _, _)| ns);
        let at = captures.get(0).map_or(0, |m| m.start());
        scopes.push((at, var, namespace));
    }
    let scope_for = |at: usize, var: &str| {
        scopes
            .iter()
            .rev()
            .find(|(start, name, _)| *start <= at && name == var)
            .map(|(_, _, ns)| ns.clone())
    };
    let mut extra_names: Vec<String> = scopes.iter().map(|(_, v, _)| v.clone()).collect();
    extra_names.sort();
    extra_names.dedup();
    let bound = (!extra_names.is_empty()).then(|| {
        let names: Vec<String> = extra_names.iter().map(|n| regex::escape(n)).collect();
        pattern(&format!(
            r"(?:^|[^\w$.])({})(?:\.(?:rich|markup|raw|has))?\(\s*{STRING}",
            names.join("|")
        ))
    });
    let mut seen_offsets = std::collections::HashSet::new();
    for re in [Some(functions), bound.as_ref()].into_iter().flatten() {
        for captures in re.captures_iter(text) {
            let Some((key, dynamic, at)) = string_of(&captures, 2) else {
                continue;
            };
            if !seen_offsets.insert(at) {
                continue;
            }
            let name = captures.get(1).map_or("", |m| m.as_str());
            let key = match (scope_for(at, name), key.strip_prefix('.')) {
                (_, Some(lazy)) if matches!(ext, "erb" | "haml" | "slim" | "rb") => {
                    rails_scope(rel).map_or_else(
                        || lazy.to_owned(),
                        |scope| format!("{scope}{separator}{lazy}"),
                    )
                }
                (Some(ns), _) if !ns.is_empty() && !key.contains(':') => {
                    format!("{ns}{separator}{key}")
                }
                _ => key,
            };
            push(key, dynamic, at);
        }
    }
    for re in [&*ATTRS, &*FORMATJS] {
        for captures in re.captures_iter(text) {
            if let Some((key, dynamic, at)) = string_of(&captures, 1)
                && seen_offsets.insert(at)
            {
                push(key, dynamic, at);
            }
        }
    }
    match ext {
        "dart" => {
            for captures in DART.captures_iter(text) {
                if let Some(m) = captures.get(1)
                    && m.as_str() != "of"
                {
                    push(m.as_str().to_owned(), false, m.start());
                }
            }
        }
        "kt" | "java" | "xml" => {
            for captures in ANDROID.captures_iter(text) {
                if let Some(m) = captures.get(1) {
                    push(m.as_str().to_owned(), false, m.start());
                }
            }
        }
        "swift" | "m" | "mm" => {
            for captures in SWIFT.captures_iter(text) {
                if let Some(m) = captures.get(1) {
                    push(unescape(m.as_str()), false, m.start());
                }
            }
        }
        "py" | "php" | "twig" => {
            for captures in GETTEXT.captures_iter(text) {
                if let Some((key, dynamic, at)) = string_of(&captures, 1) {
                    push(key, dynamic, at);
                }
            }
        }
        _ => {}
    }
    found
}

pub(crate) fn scan(
    files: &[(PathBuf, String)],
    extra_functions: &[String],
    separator: &str,
    include: &globset::GlobSet,
    include_all: bool,
) -> Vec<Usage> {
    let mut functions: Vec<String> = DEFAULT_FUNCTIONS.iter().map(|s| (*s).to_owned()).collect();
    functions.extend(extra_functions.iter().cloned());
    functions.sort_by_key(|f| std::cmp::Reverse(f.len()));
    let re = call_regex(&functions);
    let mut usages: Vec<Usage> = files
        .par_iter()
        .filter(|(path, rel)| {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let is_code = CODE_EXTS.contains(&ext)
                || (ext == "xml"
                    && (rel.contains("/layout")
                        || rel.ends_with("AndroidManifest.xml")
                        || rel.contains("/menu/")
                        || rel.contains("/xml/")));
            is_code && (include_all || include.is_match(rel))
        })
        .flat_map_iter(|(path, rel)| {
            std::fs::read_to_string(path)
                .map_or_else(|_| Vec::new(), |text| scan_file(rel, &text, &re, separator))
        })
        .collect();
    usages.sort_by(|a, b| (&a.rel, a.line, a.column).cmp(&(&b.rel, b.line, b.column)));
    usages
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_FUNCTIONS, call_regex, scan_file};

    fn keys(rel: &str, text: &str) -> Vec<(String, bool)> {
        let functions: Vec<String> = DEFAULT_FUNCTIONS.iter().map(|s| (*s).to_owned()).collect();
        scan_file(rel, text, &call_regex(&functions), ".")
            .into_iter()
            .map(|u| (u.key, u.dynamic))
            .collect()
    }

    #[test]
    fn javascript_frameworks() {
        let found = keys(
            "a.tsx",
            "const t = useTranslations('Home');\nt('title'); t.rich('body');\nconst x = `${a}`; i18n.t(\"auth.login\"); t(`menu.${id}`)\n<Trans i18nKey=\"cart.empty\" />\n<FormattedMessage id=\"app.hello\" />",
        );
        assert!(found.contains(&("Home.title".into(), false)), "{found:?}");
        assert!(found.contains(&("Home.body".into(), false)), "{found:?}");
        assert!(found.contains(&("auth.login".into(), false)), "{found:?}");
        assert!(found.contains(&("Home.menu.".into(), true)), "{found:?}");
        assert!(found.contains(&("cart.empty".into(), false)), "{found:?}");
        assert!(found.contains(&("app.hello".into(), false)), "{found:?}");
        let vue = keys(
            "a.vue",
            "<p>{{ $t('nav.home') }}</p><i18n-t keypath=\"nav.about\" />",
        );
        assert!(
            vue.contains(&("nav.home".into(), false)) && vue.contains(&("nav.about".into(), false)),
            "{vue:?}"
        );
    }

    #[test]
    fn other_ecosystems() {
        let rails = keys(
            "app/views/users/index.html.erb",
            "<%= t('.title') %> <%= t('shared.ok') %>",
        );
        assert!(
            rails.contains(&("users.index.title".into(), false)),
            "{rails:?}"
        );
        let dart = keys(
            "lib/a.dart",
            "Text(AppLocalizations.of(context)!.helloWorld)",
        );
        assert!(dart.contains(&("helloWorld".into(), false)), "{dart:?}");
        let kt = keys("a.kt", "getString(R.string.app_name)");
        assert!(kt.contains(&("app_name".into(), false)), "{kt:?}");
        let swift = keys("a.swift", "Text(\"welcome_title\")");
        assert!(
            swift.contains(&("welcome_title".into(), false)),
            "{swift:?}"
        );
    }
}
