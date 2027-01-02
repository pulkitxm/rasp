use std::path::Path;

use fancy_regex::Captures;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::{namespace, top_level_groups};
use crate::kind::Kind;
use crate::ruby_regex::Regexp;
use crate::source::is_space;
use crate::util::str_text;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(SpecFilePathFormat),
    ..CopDef::new("RSpec/SpecFilePathFormat")
};

struct SpecFilePathFormat;

crate::regexes! {
    BEFORE_CAPITALS = r"([^A-Z])([A-Z]+)";
    BEFORE_WORD = r"([A-Z])([A-Z][^A-Z\d]+)";
    PARTIAL = r"/(_[^/]*_spec\.rb)\z";
    ACRONYM = r#"^[^#\n]*\bacronym[ (]*["']([^"']+)["']"#;
    WORD_START = r"(?<=[A-Z])(?=[A-Z][a-z])|(?<=[a-z\d])(?=[A-Z])";
}

const BOUNDARY: &str = "(?![[:alnum:]])";

fn snake_case(name: &str) -> String {
    let join = |found: &Captures<'_, str>| format!("{}_{}", &found[1], &found[2]);
    let name = BEFORE_CAPITALS.replace_all(name, join);
    BEFORE_WORD.replace_all(&name, join).to_lowercase()
}

struct ActiveSupport {
    acronyms: Option<Regexp>,
}

impl ActiveSupport {
    fn read(cx: &Cx<'_>) -> Option<Self> {
        let path = cx.config.str("InflectorPath")?;
        let base = cx.all.base_dir_for_path_parameters();
        let text = rasp_write::read_disk_to_string(Path::new(base).join(path)).ok()?;
        let mut acronyms: Vec<_> = ACRONYM
            .captures_iter(&text)
            .filter_map(|found| Some(found.get(1)?.as_str().to_owned()))
            .collect();
        acronyms.retain(|word| word.chars().all(char::is_alphanumeric));
        let any = acronyms.join("|");
        let pattern = format!(r"(?:(?<=([A-Za-z\d]))|\b)({any})(?=\b|[^a-z])");
        Some(Self {
            acronyms: (!acronyms.is_empty()).then(|| Regexp::shared(&pattern, "")),
        })
    }

    fn underscore(&self, name: &str) -> String {
        let separated = |found: &Captures<'_, str>| {
            let separator = if found.get(1).is_some() { "_" } else { "" };
            format!("{separator}{}", found[2].to_lowercase())
        };
        let name = self
            .acronyms
            .as_ref()
            .map_or_else(|| name.to_owned(), |own| own.replace_all(name, separated));
        WORD_START
            .replace_all(&name, |_| "_".to_owned())
            .to_lowercase()
    }
}

fn path_of(name: &str, cx: &Cx<'_>, inflector: Option<&ActiveSupport>) -> String {
    let transformed = cx
        .config
        .map("CustomTransform")
        .and_then(|own| own.get(name));
    transformed.map_or_else(
        || inflector.map_or_else(|| snake_case(name), |own| own.underscore(name)),
        ToString::to_string,
    )
}

fn method_pattern(cx: &Cx<'_>, method: Option<Node<'_>>) -> String {
    method
        .filter(|method| method.is(Kind::Str) && !cx.config.truthy("IgnoreMethods"))
        .map_or_else(String::new, |method| {
            let name: String = str_text(method)
                .chars()
                .map(|c| if is_space(c) { '_' } else { c })
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            format!(".*{name}")
        })
}

fn is_ignored(cx: &Cx<'_>, arguments: &[Node<'_>]) -> bool {
    let Some(ignored) = cx.config.map("IgnoreMetadata") else {
        return false;
    };
    arguments
        .iter()
        .flat_map(|argument| argument.each_node())
        .filter(|pair| pair.is(Kind::Pair))
        .any(|pair| {
            let symbol = |side: Option<Node<'_>>| {
                side.filter(|side| side.is(Kind::Sym))
                    .and_then(|side| side.sym(0).map(str::to_owned))
            };
            symbol(pair.key())
                .zip(symbol(pair.value()))
                .is_some_and(|(key, value)| {
                    ignored.get(&key).and_then(|own| own.as_str()) == Some(value.as_str())
                })
        })
}

fn check(cx: &Cx<'_>) -> Option<()> {
    let [group] = top_level_groups(cx)[..] else {
        return None;
    };
    let call = group
        .send_node()
        .filter(|_| group.is(Kind::Block) && Language::of(cx).is_example_group(group))?;
    let arguments = call.arguments();
    let (class, others) = arguments.split_first()?;
    if !class.is(Kind::Const) || is_ignored(cx, others) {
        return None;
    }
    let inflector = if cx.config.str("EnforcedInflector") == Some("active_support") {
        let Some(inflector) = ActiveSupport::read(cx) else {
            cx.abort();
            return None;
        };
        Some(inflector)
    } else {
        None
    };
    let mut names = namespace(*class);
    names.extend(class.const_name()?.split("::").map(str::to_owned));
    let parts: Vec<_> = names
        .iter()
        .map(|name| path_of(name, cx, inflector.as_ref()))
        .filter(|part| !part.is_empty())
        .collect();
    let path = parts.join("/");
    let method = method_pattern(cx, others.first().copied());
    let pattern = format!("(?:\\A|/){path}{BOUNDARY}{method}[^/]*_spec\\.rb$");
    let Ok(pattern) = Regexp::compile(&pattern, "") else {
        cx.abort();
        return None;
    };
    let file = cx.all.absolute(std::path::Path::new(cx.path()));
    let file = PARTIAL.replace_all(&file, |found| found[1].to_owned());
    if !pattern.is_match(&file) {
        let suffix = format!("{path}{}*_spec.rb", method.replacen(".*", "*", 1));
        cx.offense(call, format!("Spec path should end with `{suffix}`."));
    }
    Some(())
}

impl<'a> Cop<'a> for SpecFilePathFormat {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
