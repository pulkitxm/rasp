const LANGUAGES: &[&str] = &[
    "awk",
    "bun",
    "csh",
    "deno",
    "elixir",
    "elvish",
    "emacs",
    "escript",
    "expect",
    "fish",
    "gawk",
    "gmake",
    "gnuplot",
    "groovy",
    "guile",
    "jimsh",
    "jruby",
    "julia",
    "lua",
    "luajit",
    "make",
    "mawk",
    "nawk",
    "node",
    "nodejs",
    "nu",
    "osascript",
    "perl",
    "php",
    "pwsh",
    "pypy",
    "python",
    "racket",
    "Rscript",
    "ruby",
    "runghc",
    "runhaskell",
    "sbcl",
    "scala",
    "sed",
    "swift",
    "tclsh",
    "tcsh",
    "ts-node",
    "tsx",
    "ucode",
    "uv",
    "wish",
    "xonsh",
];

pub(super) fn is_other_language(text: &str) -> bool {
    let text = text.trim_start_matches('\u{feff}');
    let line = text.lines().next().and_then(|line| line.strip_prefix("#!"));
    let words = line.unwrap_or_default().split_whitespace();
    let mut names = words.map(|word| word.rsplit('/').next().unwrap_or(word));
    let program =
        names.find(|word| *word != "env" && !word.starts_with('-') && !word.contains('='));
    program.is_some_and(|program| {
        let name = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        LANGUAGES.contains(&name)
    })
}

#[cfg(test)]
mod tests {
    use super::is_other_language;

    #[test]
    fn the_first_line_tells_a_shell_from_another_language() {
        for line in [
            "#!/usr/bin/perl",
            "#!/usr/bin/perl -w\r",
            "#! /usr/bin/env python3.14",
            "#!/usr/bin/env -S uv run --script",
            "#!/usr/bin/env -S A=1 node",
            "#!/usr/bin/expect -f",
            "#!/usr/bin/tclsh8.6",
            "#!/usr/bin/ucode",
            "\u{feff}#!/usr/bin/awk -f",
            "#!/bin/csh",
            "#!/usr/bin/fish",
        ] {
            assert!(is_other_language(&format!("{line}\na b\n")), "{line}");
        }
        for line in [
            "",
            "#!",
            "#!/usr/bin/env",
            "#!/bin/sh",
            "#!/bin/sh -e",
            "#!/usr/bin/env bash",
            "#!/usr/bin/env zsh",
            "#!/bin/busybox sh",
            "#!/bin/ksh93",
            "#!/usr/bin/env nix-shell",
            "#!/usr/bin/with-contenv bash",
            "#!/sbin/openrc-run",
            "#!@PREFIX@/bin/sh",
            "# perl",
            "perl",
            " #!/usr/bin/perl",
        ] {
            assert!(!is_other_language(&format!("{line}\na b\n")), "{line}");
        }
    }
}
