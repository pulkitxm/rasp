use std::sync::LazyLock;

pub(super) fn os() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        os => os,
    }
}

pub(super) fn cpu() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "ia32",
        cpu => cpu,
    }
}

pub(super) fn libc() -> Option<&'static str> {
    static OWN: LazyLock<Option<&str>> = LazyLock::new(|| {
        let text = rasp_write::read("/usr/bin/ldd".as_ref()).ok()?;
        let says = |word: &str| memchr::memmem::find(&text, word.as_bytes()).is_some();
        if says("musl") {
            return Some("musl");
        }
        says("GNU C Library")
            .then_some("glibc")
            .or_else(|| says("GNU libc").then_some("glibc"))
    });
    if os() == "linux" { *OWN } else { Some("none") }
}

pub(super) fn fits(wanted: &[String], own: &str) -> bool {
    let names = || wanted.iter().map(String::as_str);
    let is_refused = names().any(|name| name.strip_prefix('!') == Some(own));
    let mut chosen = names().filter(|name| !name.starts_with('!')).peekable();
    !is_refused
        && (chosen.peek().is_none() || chosen.any(|name| matches!(name, "any") || name == own))
}

pub(super) fn meets(conditions: &str) -> Option<bool> {
    const LONGEST: usize = 1000;
    if conditions.len() > LONGEST {
        return None;
    }
    let mut rest = conditions;
    let met = any_of(&mut rest)?;
    rest.trim().is_empty().then_some(met)
}

fn any_of(rest: &mut &str) -> Option<bool> {
    let mut met = all_of(rest)?;
    while let Some(after) = rest.trim_start().strip_prefix('|') {
        *rest = after;
        met |= all_of(rest)?;
    }
    Some(met)
}

fn all_of(rest: &mut &str) -> Option<bool> {
    let mut met = one_of(rest)?;
    while let Some(after) = rest.trim_start().strip_prefix('&') {
        *rest = after;
        met &= one_of(rest)?;
    }
    Some(met)
}

fn one_of(rest: &mut &str) -> Option<bool> {
    let text = rest.trim_start();
    if let Some(after) = text.strip_prefix('!') {
        *rest = after;
        return Some(!one_of(rest)?);
    }
    if let Some(after) = text.strip_prefix('(') {
        *rest = after;
        let met = any_of(rest)?;
        *rest = rest.trim_start().strip_prefix(')')?;
        return Some(met);
    }
    let end = text.find(|sign: char| sign.is_whitespace() || "&|()!".contains(sign));
    let (word, after) = text.split_at_checked(end.unwrap_or(text.len()))?;
    *rest = after;
    let (name, value) = word.split_once('=')?;
    match name {
        "os" => Some(value == os()),
        "cpu" => Some(value == cpu()),
        "libc" => libc().map(|libc| value == libc),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{cpu, meets, os};

    #[test]
    fn the_conditions_of_yarn_are_read() {
        let meets = |text: &str| {
            let text = text.replace("HERE", &format!("os={}", os()));
            meets(&text.replace("CPU", cpu()))
        };
        for text in [
            "HERE",
            "HERE & cpu=CPU",
            "(os=far | HERE) & !cpu=far",
            "!os=far",
            "os=far | HERE",
        ] {
            assert_eq!(meets(text), Some(true), "{text}");
        }
        for text in ["os=far", "!HERE", "HERE & cpu=far", "!(HERE | os=far)"] {
            assert_eq!(meets(text), Some(false), "{text}");
        }
        for text in ["", "os", "(HERE", "HERE cpu=CPU", "engine=far"] {
            assert_eq!(meets(text), None, "{text}");
        }
    }
}
