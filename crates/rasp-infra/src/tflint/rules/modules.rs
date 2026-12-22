use super::Report;
use crate::tflint::module::{Module, attribute_span};
use crate::tflint::value::Value;

const BRANCHES: &[&str] = &["master", "main", "default", "develop"];

struct Repository {
    git: bool,
    reference: Option<String>,
    named: bool,
    depth: Option<String>,
}

fn unescape(text: &str) -> Option<String> {
    let mut output = Vec::new();
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'+' => output.push(b' '),
            b'%' => {
                let digits = [bytes.next()?, bytes.next()?];
                let digits = std::str::from_utf8(&digits).ok()?;
                output.push(u8::from_str_radix(digits, 16).ok()?);
            }
            _ => output.push(byte),
        }
    }
    String::from_utf8(output).ok()
}

fn query(text: &str, name: &str) -> Option<String> {
    text.split('&')
        .filter(|pair| !pair.contains(';'))
        .find_map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (unescape(key)? == name).then(|| unescape(value)).flatten()
        })
        .filter(|value| !value.is_empty())
}

fn has_valid_port(rest: &str) -> bool {
    let host = rest.split(['/', '?']).next().unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    host.split_once(':')
        .is_none_or(|(_, port)| port.bytes().all(|byte| byte.is_ascii_digit()))
}

fn is_ssh(address: &str) -> bool {
    address
        .split_once('@')
        .and_then(|(_, rest)| rest.split_once(':'))
        .is_some_and(|(host, _)| !host.contains('/'))
}

fn repository(source: &str) -> Option<Repository> {
    let (forced, address) = match source.split_once("::") {
        Some((getter, rest)) if getter.bytes().all(|byte| byte.is_ascii_alphanumeric()) => {
            (Some(getter.to_lowercase()), rest)
        }
        _ => (None, source),
    };
    let hosted = address.starts_with("github.com/") || address.starts_with("bitbucket.org/");
    let git = match forced.as_deref() {
        Some("git") => true,
        Some("hg") => false,
        None if address.starts_with("git://")
            || hosted
            || (address.starts_with("git@") && is_ssh(address)) =>
        {
            true
        }
        _ => return None,
    };
    let usable = address.split_once("://").map_or_else(
        || hosted || is_ssh(address),
        |(_, rest)| has_valid_port(rest),
    );
    let address = address.split_once('#').map_or(address, |(start, _)| start);
    let text = address
        .split_once('?')
        .filter(|_| usable)
        .map_or("", |(_, query)| query);
    let named = query(text, "ref");
    Some(Repository {
        git,
        named: named.is_some(),
        reference: named.or_else(|| query(text, "rev")),
        depth: query(text, "depth"),
    })
}

fn is_semver(text: &str) -> bool {
    let text = text.strip_prefix('v').unwrap_or(text);
    let (text, meta) = text.split_once('+').unwrap_or((text, "0"));
    let (numbers, early) = text.split_once('-').unwrap_or((text, "a"));
    let numbers: Vec<&str> = numbers.split('.').collect();
    let plain = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    numbers.len() <= 3
        && numbers.iter().all(|part| digits(part))
        && meta.split('.').all(plain)
        && early
            .split('.')
            .all(|part| plain(part) && !(digits(part) && part.len() > 1 && part.starts_with('0')))
}

fn sources(report: &Report<'_, '_, '_>) -> Vec<(usize, crate::text::Span, String)> {
    let module = report.module;
    let scope = report.scope;
    module
        .all("module")
        .filter_map(|unit| {
            let (file, attribute) = unit.get("source")?;
            let source = Module::evaluate(unit, "source", scope).text()?;
            Some((file, attribute.value.span, source))
        })
        .collect()
}

pub(super) fn pinned_source(report: &mut Report<'_, '_, '_>) {
    let semver = report.config.text(report.name, "style").as_deref() == Some("semver");
    let branches = report
        .config
        .list(report.name, "default_branches")
        .unwrap_or_else(|| BRANCHES.iter().map(|name| (*name).to_owned()).collect());
    for (file, span, source) in sources(report) {
        let Some(repository) = repository(&source) else {
            continue;
        };
        let message = match repository.reference {
            None => "pin this source to a version with `?ref=`".to_owned(),
            Some(reference) if semver && !is_semver(&reference) => {
                format!("`{reference}` is not a semantic version")
            }
            Some(reference) if !semver && branches.contains(&reference) => {
                format!("`{reference}` is a branch that changes: pin this source to a version")
            }
            Some(_) => continue,
        };
        report.add(file, span, message);
    }
}

pub(super) fn shallow_clone(report: &mut Report<'_, '_, '_>) {
    for (file, span, source) in sources(report) {
        let Some(repository) = repository(&source) else {
            continue;
        };
        let commit = repository.reference.as_ref().is_some_and(|reference| {
            reference
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        });
        if repository.git && repository.named && !commit && repository.depth.as_deref() != Some("1")
        {
            report.add(file, span, "add `depth=1` to download only this version");
        }
    }
}

fn is_name(part: &str) -> bool {
    let bytes = part.as_bytes();
    let edge = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_alphanumeric);
    bytes.len() <= 64
        && edge(bytes.first())
        && edge(bytes.last())
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn is_host(host: &str) -> bool {
    let (name, port) = host.split_once(':').unwrap_or((host, "0"));
    name.contains('.')
        && !matches!(name, "github.com" | "bitbucket.org")
        && !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && name.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with("xn--")
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || !byte.is_ascii())
        })
}

fn is_registry(source: &str) -> bool {
    let (address, inside) = source.split_once("//").unwrap_or((source, ""));
    if inside.split('/').any(|part| part == "..") || inside.contains('?') {
        return false;
    }
    let parts: Vec<&str> = address.split('/').collect();
    let (host, rest) = match &parts[..] {
        [host, rest @ ..] if rest.len() == 3 => (Some(*host), rest),
        rest => (None, rest),
    };
    let [space, name, provider] = rest else {
        return false;
    };
    host.is_none_or(is_host)
        && is_name(space)
        && is_name(name)
        && !provider.is_empty()
        && provider.len() <= 64
        && provider
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase())
}

fn is_exact(text: &str) -> bool {
    let text = text.strip_prefix('=').map_or(text, str::trim_start);
    let core = text.split(['-', '+']).next().unwrap_or_default();
    core.split('.').count() == 3
        && text.starts_with(|c: char| c.is_ascii_digit())
        && is_semver(text)
}

pub(super) fn version(report: &mut Report<'_, '_, '_>) {
    let module = report.module;
    let exact = report.flag("exact", false);
    let scope = report.scope;
    for unit in module.all("module") {
        let Some(source) = Module::evaluate(unit, "source", scope).text() else {
            continue;
        };
        if !is_registry(&source) {
            continue;
        }
        match (
            Module::evaluate(unit, "version", scope),
            unit.get("version"),
        ) {
            (Value::Null, _) | (_, None) => report.add(
                unit.file,
                module.span(unit.file, unit.block),
                format!("the module `{}` has no `version`", unit.label(0)),
            ),
            (value, Some((file, attribute))) => {
                if exact && value.text().is_some_and(|text| !is_exact(&text)) {
                    report.add(
                        file,
                        attribute_span(attribute),
                        format!("the module `{}` needs one exact version", unit.label(0)),
                    );
                }
            }
        }
    }
}
