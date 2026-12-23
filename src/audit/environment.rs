use std::ffi::{OsStr, OsString};
use std::process::Command;

const KEPT: [&str; 62] = [
    "ALLUSERSPROFILE",
    "APPDATA",
    "COMMONPROGRAMFILES",
    "COMMONPROGRAMFILES(X86)",
    "COMMONPROGRAMW6432",
    "COMPUTERNAME",
    "COMSPEC",
    "DBUS_SESSION_BUS_ADDRESS",
    "DISPLAY",
    "DYLD_FALLBACK_LIBRARY_PATH",
    "FONTCONFIG_FILE",
    "FONTCONFIG_PATH",
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "ALL_PROXY",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "LANG",
    "LANGUAGE",
    "LD_LIBRARY_PATH",
    "LOCALAPPDATA",
    "LOGNAME",
    "NIX_LD",
    "NIX_LD_LIBRARY_PATH",
    "NODE_EXTRA_CA_CERTS",
    "NODE_USE_ENV_PROXY",
    "NODE_USE_SYSTEM_CA",
    "NUMBER_OF_PROCESSORS",
    "OS",
    "PATH",
    "PATHEXT",
    "PROCESSOR_ARCHITECTURE",
    "PROCESSOR_IDENTIFIER",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "PUBLIC",
    "SHELL",
    "SSL_CERT_DIR",
    "SSL_CERT_FILE",
    "SYSTEMDRIVE",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "TMPDIR",
    "TZ",
    "USER",
    "USERDOMAIN",
    "USERNAME",
    "USERPROFILE",
    "WAYLAND_DISPLAY",
    "WINDIR",
    "XAUTHORITY",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_DIRS",
    "XDG_CONFIG_HOME",
    "XDG_DATA_DIRS",
    "XDG_DATA_HOME",
    "XDG_RUNTIME_DIR",
];

fn kept(name: &OsStr) -> bool {
    name.to_str().is_some_and(|name| {
        KEPT.iter().any(|kept| kept.eq_ignore_ascii_case(name))
            || name
                .get(..3)
                .is_some_and(|start| start.eq_ignore_ascii_case("LC_"))
    })
}

fn needed(all: impl Iterator<Item = (OsString, OsString)>) -> Vec<(OsString, OsString)> {
    all.filter(|(name, _)| kept(name)).collect()
}

pub(crate) fn clean(command: &mut Command) {
    _ = command.env_clear().envs(needed(std::env::vars_os()));
}

#[cfg(test)]
mod tests {
    use super::needed;

    #[test]
    fn a_child_gets_what_a_browser_needs_and_no_secret() {
        let given = [
            "Path",
            "http_proxy",
            "LC_ALL",
            "HOME",
            "SystemRoot",
            "GITHUB_TOKEN",
            "RASP_GITHUB_TOKEN",
            "PREVIEW_SECRET",
            "ACTIONS_RUNTIME_TOKEN",
            "NODE_OPTIONS",
            "NPM_TOKEN",
            "LC",
            "é",
        ];
        let kept = needed(given.iter().map(|name| ((*name).into(), "x".into())));
        let names: Vec<_> = kept.iter().filter_map(|(name, _)| name.to_str()).collect();
        assert_eq!(names, given[..5]);
    }
}
