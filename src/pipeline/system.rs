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
