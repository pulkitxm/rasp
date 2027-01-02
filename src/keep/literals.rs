use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

mod embedded;
pub(crate) use embedded::is_a_word_list;
#[cfg(feature = "js")]
mod script;
#[cfg(not(feature = "js"))]
mod script {
    pub(super) const fn of_script(_: &str, _: &str) -> Option<Vec<std::ops::Range<usize>>> {
        None
    }
}

use super::scanner::scan;
use crate::lang::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Inside {
    Escapes,
    Doubled,
    Nothing,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Quote {
    pub(super) open: &'static str,
    pub(super) close: &'static str,
    pub(super) inside: Inside,
}

const fn quote(mark: &'static str) -> Quote {
    Quote {
        open: mark,
        close: mark,
        inside: Inside::Escapes,
    }
}

const fn raw(open: &'static str, close: &'static str) -> Quote {
    Quote {
        open,
        close,
        inside: Inside::Nothing,
    }
}

const fn verbatim(open: &'static str) -> Quote {
    Quote {
        open,
        close: "\"",
        inside: Inside::Doubled,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialect {
    Plain,
    Shell,
    Ruby,
    Perl,
    Php,
    Sql,
    Cpp,
    Nix,
    PowerShell,
    Awk,
    Erlang,
    Haskell,
    Ocaml,
    Elixir,
    Brackets,
    Racket,
    Terraform,
    Groovy,
    Just,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Grammar {
    pub(super) line_comments: &'static [&'static str],
    pub(super) block_comments: &'static [(&'static str, &'static str)],
    pub(super) long: &'static [Quote],
    pub(super) short: &'static [u8],
    pub(super) escape: u8,
    pub(super) chars: bool,
    pub(super) spaced_hash: bool,
    pub(super) heredocs: bool,
    pub(super) dialect: Dialect,
}

const SLASHES: &[(&str, &str)] = &[("/*", "*/")];
const DOUBLE_TRIPLE: &[Quote] = &[quote("\"\"\"")];
const RAW_TRIPLE: &[Quote] = &[raw("\"\"\"", "\"\"\"")];
const TRIPLES: &[Quote] = &[quote("\"\"\""), quote("'''")];
const TRIPLES_AND_DOUBLE: &[Quote] = &[quote("\"\"\""), quote("'''"), quote("\"")];

const BRACED: Grammar = Grammar {
    line_comments: &["//"],
    block_comments: SLASHES,
    long: DOUBLE_TRIPLE,
    short: b"\"",
    escape: b'\\',
    chars: true,
    spaced_hash: false,
    heredocs: false,
    dialect: Dialect::Plain,
};
const PYTHON: Grammar = Grammar {
    line_comments: &["#"],
    block_comments: &[],
    long: TRIPLES,
    short: b"\"'",
    chars: false,
    ..BRACED
};
const SCRIPTED: Grammar = Grammar {
    long: TRIPLES_AND_DOUBLE,
    short: b"'",
    ..PYTHON
};
const GROOVY: Grammar = Grammar {
    long: TRIPLES,
    short: b"\"'",
    chars: false,
    ..BRACED
};
const SHELL: Grammar = Grammar {
    long: &[
        Quote {
            open: "$'",
            close: "'",
            inside: Inside::Escapes,
        },
        raw("'", "'"),
        quote("\""),
    ],
    short: b"",
    spaced_hash: true,
    heredocs: true,
    dialect: Dialect::Shell,
    ..PYTHON
};
const RUBY: Grammar = Grammar {
    block_comments: &[("\n=begin", "\n=end")],
    long: &[quote("'"), quote("\""), quote("`")],
    dialect: Dialect::Ruby,
    ..SHELL
};
const PERL: Grammar = Grammar {
    block_comments: &[
        ("\n=pod", "\n=cut"),
        ("\n=head", "\n=cut"),
        ("\n=over", "\n=cut"),
        ("\n=item", "\n=cut"),
        ("\n=begin", "\n=cut"),
        ("\n=for", "\n=cut"),
        ("\n=encoding", "\n=cut"),
    ],
    dialect: Dialect::Perl,
    ..RUBY
};
const LISP: Grammar = Grammar {
    line_comments: &[";"],
    block_comments: &[("#|", "|#")],
    long: &[quote("\"")],
    short: b"",
    chars: false,
    ..BRACED
};

fn grammar(lang: Lang, ext: &str) -> Option<Grammar> {
    Some(match lang {
        Lang::Java | Lang::Swift => BRACED,
        Lang::Go => Grammar {
            long: const { &[raw("`", "`")] },
            ..BRACED
        },
        Lang::Kotlin => Grammar {
            long: RAW_TRIPLE,
            ..BRACED
        },
        Lang::C | Lang::Cpp => Grammar {
            long: &[],
            dialect: Dialect::Cpp,
            ..BRACED
        },
        Lang::CSharp => Grammar {
            long: const {
                &[
                    raw("\"\"\"", "\"\"\""),
                    verbatim("@$\""),
                    verbatim("$@\""),
                    verbatim("@\""),
                ]
            },
            ..BRACED
        },
        Lang::Php => Grammar {
            line_comments: &["//", "#"],
            block_comments: SLASHES,
            spaced_hash: false,
            dialect: Dialect::Php,
            ..RUBY
        },
        Lang::Ruby => RUBY,
        Lang::Shell => SHELL,
        Lang::PowerShell => Grammar {
            block_comments: &[("<#", "#>")],
            long: const {
                &[
                    raw("@\"", "\n\"@"),
                    raw("@'", "\n'@"),
                    quote("\""),
                    raw("'", "'"),
                ]
            },
            short: b"",
            escape: b'`',
            dialect: Dialect::PowerShell,
            ..PYTHON
        },
        Lang::Terraform => Grammar {
            line_comments: &["#", "//"],
            block_comments: SLASHES,
            long: &[],
            heredocs: true,
            dialect: Dialect::Terraform,
            short: b"\"",
            ..PYTHON
        },
        Lang::Nix => Grammar {
            block_comments: SLASHES,
            dialect: Dialect::Nix,
            long: const { &[raw("''", "''"), quote("\"")] },
            short: b"",
            ..PYTHON
        },
        Lang::Toml => Grammar {
            long: const { &[quote("\"\"\""), raw("'''", "'''")] },
            ..PYTHON
        },
        Lang::Python => PYTHON,
        Lang::Sql => Grammar {
            line_comments: &["--", "# "],
            long: const { &[raw("'", "'"), raw("\"", "\""), raw("`", "`")] },
            short: b"",
            chars: false,
            dialect: Dialect::Sql,
            ..BRACED
        },
        Lang::Dockerfile => Grammar {
            long: &[],
            spaced_hash: true,
            heredocs: true,
            dialect: Dialect::Shell,
            ..PYTHON
        },
        Lang::Text => other(ext)?,
        _ => return None,
    })
}

fn other(ext: &str) -> Option<Grammar> {
    Some(match ext {
        "groovy" | "gradle" => Grammar {
            dialect: Dialect::Groovy,
            long: const { &[quote("\"\"\""), quote("'''"), raw("$/", "/$")] },
            ..GROOVY
        },
        "dart" => GROOVY,
        "r" => Grammar {
            long: const {
                &[
                    raw("r\"(", ")\""),
                    raw("r'(", ")'"),
                    raw("R\"(", ")\""),
                    raw("R'(", ")'"),
                    quote("\""),
                    quote("'"),
                    quote("`"),
                ]
            },
            short: b"",
            ..PYTHON
        },
        "fs" | "fsx" => Grammar {
            long: TRIPLES_AND_DOUBLE,
            short: b"",
            ..BRACED
        },
        "scala" | "sc" | "sbt" => Grammar {
            long: RAW_TRIPLE,
            ..BRACED
        },
        "ex" | "exs" => Grammar {
            dialect: Dialect::Elixir,
            long: const { &[quote("\"\"\""), quote("'''"), quote("\""), quote("'")] },
            short: b"",
            ..SCRIPTED
        },
        "jl" => Grammar {
            block_comments: &[("#=", "=#")],
            ..SCRIPTED
        },
        "just" => Grammar {
            long: const {
                &[
                    quote("\"\"\""),
                    raw("'''", "'''"),
                    quote("\""),
                    raw("'", "'"),
                ]
            },
            short: b"",
            spaced_hash: true,
            heredocs: true,
            dialect: Dialect::Just,
            ..PYTHON
        },
        "coffee" | "gd" => SCRIPTED,
        "nim" | "bzl" | "bazel" | "star" | "pyx" | "pxd" | "pyw" | "graphql" | "gql" => PYTHON,
        "mm" | "m" | "cu" | "cuh" | "inl" | "ino" | "ixx" | "hxx" => Grammar {
            long: &[],
            dialect: Dialect::Cpp,
            ..BRACED
        },
        "inc" | "d" => Grammar {
            long: const { &[quote("\""), raw("`", "`")] },
            short: b"",
            ..BRACED
        },
        "lua" => Grammar {
            line_comments: &["--"],
            long: &[],
            dialect: Dialect::Brackets,
            ..PYTHON
        },
        "cmake" => Grammar {
            long: const { &[quote("\"")] },
            short: b"",
            dialect: Dialect::Brackets,
            ..PYTHON
        },
        "scm" | "ss" | "rkt" => Grammar {
            dialect: Dialect::Racket,
            ..LISP
        },
        "clj" | "cljs" | "cljc" | "edn" | "el" | "lisp" | "cl" => LISP,
        "pl" | "pm" | "t" | "cgi" => PERL,
        "cr" | "gemspec" | "podspec" | "ru" | "thor" | "jbuilder" | "rbw" => RUBY,
        "awk" => Grammar {
            long: &[],
            short: b"\"",
            dialect: Dialect::Awk,
            ..PYTHON
        },
        "jq" => Grammar {
            long: const { &[quote("\"")] },
            short: b"",
            ..PYTHON
        },
        "bats" | "ksh" | "csh" | "tcsh" => SHELL,
        _ => return rare(ext),
    })
}

pub(super) fn is_code(ext: &str) -> bool {
    other(ext).is_some() || PLAIN.contains(&ext)
}

fn rare(ext: &str) -> Option<Grammar> {
    Some(match ext {
        "vb" | "vbs" | "bas" => Grammar {
            line_comments: &["'"],
            block_comments: &[],
            long: const { &[verbatim("\"")] },
            short: b"",
            escape: 0,
            ..PYTHON
        },
        "gv" | "dot" => Grammar {
            long: const { &[quote("\"")] },
            short: b"",
            chars: false,
            ..BRACED
        },
        "ml" | "mli" => Grammar {
            line_comments: &[],
            block_comments: &[("(*", "*)")],
            long: const { &[quote("\"")] },
            short: b"",
            dialect: Dialect::Ocaml,
            ..BRACED
        },
        "hs" => Grammar {
            line_comments: &["--"],
            block_comments: &[("{-", "-}")],
            long: const { &[quote("\"")] },
            short: b"",
            dialect: Dialect::Haskell,
            ..BRACED
        },
        "erl" | "hrl" => Grammar {
            line_comments: &["%"],
            block_comments: &[],
            dialect: Dialect::Erlang,
            ..LISP
        },
        _ => return None,
    })
}

const PROSE: &[&str] = &["txt", "rst", "adoc", "asciidoc", "org", "tex"];
const PLAIN: &[&str] = &[
    "cfg",
    "conf",
    "ini",
    "proto",
    "sln",
    "csproj",
    "props",
    "targets",
    "vcxproj",
    "service",
    "zig",
    "v",
    "sv",
    "vhd",
    "vhdl",
    "f90",
    "f95",
    "pas",
    "ada",
    "adb",
    "ads",
    "asm",
    "s",
    "sol",
    "csv",
    "tsv",
    "tab",
    "psv",
    "mk",
    "am",
    "gn",
    "gni",
    "bib",
    "sty",
    "cls",
    "glsl",
    "vert",
    "frag",
    "hlsl",
    "wgsl",
    "metal",
    "vb",
    "vbs",
    "gv",
    "dot",
    "puml",
    "mmd",
    "po",
    "pot",
    "styl",
    "graphql",
    "gql",
    "prisma",
    "xsd",
    "xsl",
    "xslt",
    "svg",
    "qml",
    "ui",
    "qrc",
    "desktop",
    "editorconfig",
    "gitignore",
    "gitattributes",
    "dockerignore",
    "npmignore",
    "eslintignore",
    "prettierignore",
    "gitmodules",
    "gitconfig",
    "mailmap",
    "browserslistrc",
    "npmrc",
    "yarnrc",
    "wat",
    "nsi",
    "iss",
    "plist",
    "storyboard",
    "xib",
    "xaml",
    "pro",
    "pri",
];
const XML: &[&str] = &[
    "xml",
    "xsd",
    "xsl",
    "xslt",
    "svg",
    "plist",
    "resx",
    "xlf",
    "xliff",
    "rng",
    "wsdl",
    "xaml",
    "csproj",
    "props",
    "targets",
    "vcxproj",
    "storyboard",
    "xib",
    "docbook",
    "dbk",
    "opml",
    "rss",
    "atom",
    "gpx",
    "kml",
    "ui",
    "qrc",
];
const PLAIN_NAMES: &[&str] = &[
    "readme",
    "changelog",
    "changes",
    "news",
    "authors",
    "contributors",
    "maintainers",
    "todo",
    "history",
    "install",
    "codeowners",
    "owners",
    "notice",
    "copyright",
    "thanks",
    "credits",
    "faq",
    "hacking",
    "contributing",
];
const TEMPLATES: &[&str] = &[
    "j2",
    "jinja",
    "jinja2",
    "tmpl",
    "tpl",
    "gotmpl",
    "erb",
    "epp",
    "mustache",
    "hbs",
    "handlebars",
    "ejs",
    "eta",
    "liquid",
    "twig",
    "ftl",
    "vm",
    "mako",
    "njk",
    "tt",
];
const PAGE_TEMPLATES: &[&str] = &[
    "ejs",
    "erb",
    "hbs",
    "handlebars",
    "twig",
    "liquid",
    "njk",
    "eta",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    Known,
    Never,
    AfterAssignment,
    Markup,
    Xml,
    ZigLines,
}

#[derive(Debug)]
pub(crate) struct Literals {
    ranges: Vec<Range<usize>>,
    lost: bool,
    rule: Rule,
}

fn shebang(text: &str) -> Option<(Lang, &'static str)> {
    let line = text.strip_prefix("#!")?.lines().next()?;
    let program = line
        .split_whitespace()
        .map(|word| word.rsplit('/').next().unwrap_or(word))
        .find(|word| *word != "env" && !word.starts_with('-') && !word.contains('='))?;
    let program = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    Some(match program {
        "sh" | "bash" | "zsh" | "dash" | "ksh" | "ash" | "bats" => (Lang::Shell, ""),
        "python" | "pypy" | "uv" => (Lang::Python, ""),
        "ruby" => (Lang::Ruby, ""),
        "node" | "deno" | "bun" => (Lang::JavaScript, ""),
        "php" => (Lang::Php, ""),
        "make" => (Lang::Makefile, ""),
        "perl" => (Lang::Text, "pl"),
        "awk" | "gawk" | "mawk" | "nawk" => (Lang::Text, "awk"),
        "lua" | "luajit" => (Lang::Text, "lua"),
        "Rscript" => (Lang::Text, "r"),
        "elixir" => (Lang::Text, "exs"),
        "groovy" => (Lang::Text, "groovy"),
        _ => return None,
    })
}

fn language(rel: &str, text: &str) -> (Lang, String) {
    let name = super::rel_name(rel).to_ascii_lowercase();
    let ext = name
        .rsplit_once('.')
        .map_or_default(|(_, ext)| ext.to_owned());
    let detected = Lang::detect(rel);
    if name == "jenkinsfile" {
        return (Lang::Text, "groovy".to_owned());
    }
    if matches!(name.as_str(), "justfile" | ".justfile") {
        return (Lang::Text, "just".to_owned());
    }
    let program =
        shebang(text).filter(|_| ext.is_empty() || detected == Lang::Text && other(&ext).is_none());
    if let Some((lang, known)) = program {
        let ext = if known.is_empty() {
            ext
        } else {
            known.to_owned()
        };
        return (lang, ext);
    }
    let lang = if ext == "inc" && text.contains("<?php") {
        Lang::Php
    } else if detected == Lang::Text {
        match name.as_str() {
            "gemfile" | "rakefile" | "podfile" | "fastfile" | "vagrantfile" | "brewfile"
            | "guardfile" | "capfile" | "dangerfile" | "appfile" | "berksfile" | "thorfile"
            | "puppetfile" => Lang::Ruby,
            "sconstruct" | "sconscript" | "build" | "workspace" | "tiltfile" | "snakefile" => {
                Lang::Python
            }
            "pipfile" => Lang::Toml,
            _ if matches!(ext.as_str(), "mk" | "mak" | "make" | "am") => Lang::Makefile,
            _ => detected,
        }
    } else {
        detected
    };
    (lang, ext)
}

fn rule(lang: Lang, rel: &str, ext: &str, text: &str) -> Rule {
    let name = super::rel_name(rel).to_ascii_lowercase();
    if name.starts_with(".env") || matches!(ext, "properties" | "env" | "envrc") {
        return Rule::AfterAssignment;
    }
    if TEMPLATES.contains(&ext) {
        let page = name.contains(".html.") || name.contains(".htm.");
        return if page
            || PAGE_TEMPLATES.contains(&ext)
                && !name
                    .trim_end_matches(ext)
                    .trim_end_matches('.')
                    .contains('.')
        {
            Rule::Markup
        } else {
            Rule::Never
        };
    }
    if ext == "zig" {
        return Rule::ZigLines;
    }
    if ext == "t" && (text.starts_with("  $ ") || text.contains("\n  $ ")) {
        return Rule::Never;
    }
    let start = text.trim_start_matches('\u{feff}');
    let is_page = matches!(ext, "html" | "htm");
    if start.starts_with("<?xml") && !is_page || XML.contains(&ext) {
        return Rule::Xml;
    }
    if lang == Lang::Html {
        return Rule::Markup;
    }
    if lang != Lang::Text {
        return Rule::Known;
    }
    let stem = name.split('.').next().unwrap_or(&name);
    let hidden = name.strip_prefix('.').unwrap_or("");
    let known = PROSE.contains(&ext)
        || PLAIN.contains(&ext)
        || PLAIN.contains(&hidden)
        || PLAIN_NAMES.contains(&stem)
        || name == "cmakelists.txt"
        || other(ext).is_some()
        || super::is_licence(rel, text);
    if known { Rule::Known } else { Rule::Never }
}

fn has_one_line_strings(lang: Lang, ext: &str, text: &str) -> bool {
    match lang {
        Lang::Go => !text.contains('`'),
        Lang::TypeScript if matches!(ext, "ts" | "mts" | "cts") => {
            !["`", "\\\n", "\\\r"].iter().any(|mark| text.contains(mark))
        }
        _ => false,
    }
}

fn between_ticks(text: &str) -> Option<Range<usize>> {
    let first = memchr::memchr(b'`', text.as_bytes())?;
    let last = memchr::memrchr(b'`', text.as_bytes())?;
    (first < last).then_some(first..last)
}

fn is_of_nginx(text: &str) -> bool {
    const DIRECTIVES: &[&str] = &[
        "add_header",
        "geo",
        "http",
        "if",
        "location",
        "log_format",
        "map",
        "return",
        "rewrite",
        "server",
        "set",
        "sub_filter",
        "upstream",
    ];
    const MODULES: &[&str] = &["fastcgi_", "grpc_", "more_", "proxy_", "uwsgi_"];
    let lines = || text.lines().map(str::trim_end);
    lines().any(|line| line.ends_with(';'))
        && lines()
            .filter_map(|line| line.split([' ', '\t', '{']).find(|word| !word.is_empty()))
            .any(|first| {
                let of_module = |name: &&str| first.starts_with(name);
                DIRECTIVES.contains(&first) || MODULES.iter().any(of_module)
            })
}

fn nginx_values(text: &str) -> (Vec<Range<usize>>, bool) {
    let mut found = Vec::new();
    let mut at_start = true;
    let mut bytes = text.bytes().enumerate();
    while let Some((start, byte)) = bytes.next() {
        match byte {
            b'\\' => _ = bytes.next(),
            b'#' if at_start => _ = bytes.find(|(_, byte)| *byte == b'\n'),
            b'"' | b'\'' if at_start => {
                let end = loop {
                    match bytes.next() {
                        Some((_, b'\\')) => _ = bytes.next(),
                        Some((end, close)) if close == byte => break end,
                        Some(_) => {}
                        None => return (found, true),
                    }
                };
                let value = text.get(start..end).unwrap_or("");
                if value.contains(['\n', '\r']) {
                    found.push(start..end + 1);
                }
            }
            _ => {}
        }
        at_start = byte.is_ascii_whitespace() || matches!(byte, b'#' | b';' | b'{' | b'}' | b'(');
    }
    (found, false)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Literals {
    #[cfg(test)]
    pub(crate) fn find(rel: &str, text: &str) -> Self {
        Self::with(rel, text, |lang| crate::comments::lex(text, lang).strings)
    }

    pub(crate) fn with(
        rel: &str,
        text: &str,
        strings: impl Fn(Lang) -> Vec<(usize, usize)>,
    ) -> Self {
        let (lang, ext) = language(rel, text);
        let ext = if rel.ends_with("CMakeLists.txt") {
            "cmake"
        } else {
            &ext
        };
        let rule = rule(lang, rel, ext, text);
        let mut ranges = Vec::new();
        let mut lost = false;
        if has_one_line_strings(lang, ext, text) {
            return Self { ranges, lost, rule };
        }
        if lang.is_js_family() || lang == Lang::Rust {
            let strings = strings(lang).into_iter();
            ranges.extend(strings.map(|(start, end)| start..end));
            if matches!(lang, Lang::JavaScript | Lang::TypeScript) {
                ranges.extend(embedded::open_values(text));
                ranges.extend(between_ticks(text));
                ranges.retain(|range| {
                    let held = text.get(range.clone());
                    held.is_none_or(|held| held.contains(['\n', '\r']))
                });
                if !ranges.is_empty()
                    && let Some(exact) = script::of_script(rel, text)
                {
                    ranges = exact;
                }
            }
        } else if lang == Lang::Yaml {
            ranges.extend(yaml_blocks(text));
        } else if lang == Lang::Makefile {
            ranges.extend(make_values(text));
        } else if let Some(grammar) = grammar(lang, ext) {
            (ranges, lost) = scan(text, grammar);
            lost |= lang == Lang::Terraform && embedded::has_a_nested_heredoc(text)
                || lang == Lang::CSharp && embedded::has_a_nested_text(text)
                || ranges.iter().any(|range| {
                    let before = text.get(..range.start).unwrap_or("");
                    let string = text.get(range.clone()).unwrap_or("");
                    embedded::opens_code(lang, ext, before, string)
                });
        }
        if lang == Lang::Php {
            let halted = embedded::after_the_halt(text, &ranges);
            ranges.extend(halted);
        }
        if ext == "conf" && is_of_nginx(text) {
            (ranges, lost) = nginx_values(text);
        }
        let has_markup = matches!(
            lang,
            Lang::Vue | Lang::Svelte | Lang::Astro | Lang::Markdown
        );
        if has_markup || matches!(rule, Rule::Markup | Rule::Xml) {
            ranges.extend(kept_elements(
                text,
                has_markup && lang != Lang::Markdown || rule == Rule::Xml,
            ));
        }
        if has_markup && lang != Lang::Markdown || matches!(rule, Rule::Markup | Rule::Xml) {
            ranges.extend(embedded::attributes(text));
            if matches!(lang, Lang::Svelte | Lang::Astro) {
                ranges.extend(embedded::braces(text));
            } else {
                let is_template = PAGE_TEMPLATES.contains(&ext);
                ranges.extend(embedded::double_braces(text, is_template));
            }
            ranges.extend(embedded::tags(text));
        }
        if rule == Rule::Xml {
            ranges.extend(xml_content(text));
        }
        if lang == Lang::Html || rule == Rule::Markup && PAGE_TEMPLATES.contains(&ext) {
            let strings = strings(Lang::Vue).into_iter();
            ranges.extend(strings.map(|(start, end)| start..end));
        }
        if lang == Lang::Sql {
            ranges.extend(copied_rows(text));
        }
        if matches!(lang, Lang::Ruby) || matches!(ext, "pl" | "pm" | "t") {
            ranges.extend(data_section(text));
        }
        Self {
            ranges: merged(ranges),
            lost,
            rule,
        }
    }

    pub(crate) fn reason(&self) -> &'static str {
        if self.rule == Rule::Never {
            super::UNKNOWN
        } else {
            super::VALUE
        }
    }

    pub(crate) fn is_of_a_known_language(&self) -> bool {
        self.rule == Rule::Known
    }

    pub(crate) fn is_of_a_page(&self) -> bool {
        self.rule == Rule::Markup
    }

    pub(crate) fn holds(&self, at: usize) -> bool {
        let next = self.ranges.partition_point(|range| range.end <= at);
        self.lost || self.ranges.get(next).is_some_and(|range| range.start <= at)
    }

    pub(crate) fn keeps_blank(&self, text: &str, at: usize) -> bool {
        if self.holds(at) {
            return true;
        }
        let line_start = text
            .get(..at)
            .and_then(|before| memchr::memrchr(b'\n', before.as_bytes()))
            .map_or(0, |newline| newline + 1);
        let line = text.get(line_start..at).unwrap_or("");
        if line.ends_with('\\') {
            return true;
        }
        let blank = line.trim().is_empty();
        match self.rule {
            Rule::Known | Rule::Markup | Rule::Xml => false,
            Rule::Never => true,
            Rule::AfterAssignment => !blank && !line.trim_start().starts_with(['#', '!', ';']),
            Rule::ZigLines => line.trim_start().starts_with("\\\\"),
        }
    }

    pub(crate) fn keeps_end(&self, text: &str) -> bool {
        self.lost
            || self.rule == Rule::Never
            || self.rule != Rule::Xml && self.ranges.iter().any(|range| range.end > text.len())
    }

    pub(crate) fn keeps_carriage_returns(&self, rel: &str, text: &str) -> bool {
        let ext = Path::new(rel)
            .extension()
            .map_or_default(|ext| ext.to_string_lossy().to_ascii_lowercase());
        if matches!(
            ext.as_str(),
            "bat" | "cmd" | "http" | "rest" | "reg" | "inf" | "vcf" | "ics"
        ) {
            return true;
        }
        let normalizes = matches!(
            Lang::detect(rel),
            Lang::Python
                | Lang::Rust
                | Lang::Go
                | Lang::Java
                | Lang::Kotlin
                | Lang::Ruby
                | Lang::Yaml
                | Lang::Toml
                | Lang::Html
        ) || Lang::detect(rel).is_js_family();
        self.rule == Rule::Never
            || !(normalizes || self.rule == Rule::Xml)
                && (self.lost
                    || self.ranges.iter().any(|range| {
                        text.get(range.clone())
                            .is_some_and(|held| held.contains("\r\n"))
                    }))
    }
}

fn merged(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|range| (range.start, range.end));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

fn data_section(text: &str) -> Option<Range<usize>> {
    ["__END__", "__DATA__"]
        .iter()
        .filter_map(|marker| {
            memchr::memmem::find_iter(text.as_bytes(), marker).find(|&at| {
                let starts = at == 0 || text.as_bytes().get(at - 1) == Some(&b'\n');
                let rest = text.get(at + marker.len()..).unwrap_or("");
                starts && (rest.is_empty() || rest.starts_with(['\n', '\r']))
            })
        })
        .min()
        .map(|at| at..text.len() + 1)
}

static KEPT_SPACE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?is)<(?:\w+:)?\w+\b[^<>]*\bxml:space\s*=\s*.preserve[^<>]*>[^<]*<").ok()
});

const KEPT_ELEMENTS: &[(&str, &str)] = &[
    ("<pre", "</pre"),
    ("<textarea", "</textarea"),
    ("<i18n", "</i18n"),
    ("<docs", "</docs"),
    ("<xsl:text", "</xsl:text"),
    ("<![cdata[", "]]>"),
];

fn kept_elements(text: &str, can_close_itself: bool) -> Vec<Range<usize>> {
    let find = |text: &str, mark: &str| memchr::memmem::find(text.as_bytes(), mark.as_bytes());
    let lower = text.to_ascii_lowercase();
    let mut left = 2 * lower.len();
    let mut found = Vec::new();
    for (open, close) in KEPT_ELEMENTS {
        let mut from = 0;
        while let Some(at) = lower.get(from..).and_then(|rest| find(rest, open)) {
            let start = from + at;
            from = start + open.len();
            let rest = lower.get(from..).unwrap_or("");
            if open.ends_with(|c: char| c.is_ascii_alphabetic())
                && rest.starts_with(|c| c == '-' || is_word(c))
            {
                continue;
            }
            if can_close_itself
                && *close != "]]>"
                && let Some(end) = embedded::end_of_tag(rest, &mut left)
                && rest.get(..end).is_some_and(|tag| tag.ends_with('/'))
            {
                from += end;
                continue;
            }
            let is_whole = |end: &usize| {
                let after = lower.get(*end..).unwrap_or("");
                !close.starts_with('<') || after.trim_ascii_start().starts_with('>')
            };
            let ends = memchr::memmem::find_iter(rest.as_bytes(), close);
            let mut ends = ends.map(|at| from + at + close.len());
            from = ends.find(is_whole).unwrap_or(text.len());
            found.push(start..from);
        }
    }
    if find(&lower, "xml:space").is_some() {
        let kept = KEPT_SPACE.iter().flat_map(|re| re.find_iter(text));
        found.extend(kept.map(|found| found.range()));
    }
    found
}

fn xml_content(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    for close in memchr::memchr_iter(b'>', bytes) {
        let after = bytes.get(close + 1..).unwrap_or(&[]);
        let blank = after
            .iter()
            .position(|byte| !byte.is_ascii_whitespace())
            .unwrap_or(after.len());
        if matches!(after.get(blank), None | Some(b'<')) {
            found.push(from..close + 1);
            from = close + 1 + blank;
        }
    }
    if from < bytes.len() {
        found.push(from..bytes.len());
    }
    found
}

static COPIED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?im)^copy\b[^;]*\bfrom\s+stdin\b[^;]*;[ \t]*\r?\n(?s:.*?)(?:^\\\.\r?$|\z)").ok()
});

fn copied_rows(text: &str) -> Vec<Range<usize>> {
    COPIED
        .iter()
        .flat_map(|re| re.find_iter(text))
        .map(|found| found.range())
        .collect()
}

static MAKE_ASSIGNMENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?m)^ *(?:(?:export|override|private) +)*[^\s:#=]+ *(?:\+|\?|::?:?|!)?= *[^\n]*$|^[^\t\n#][^\n:=]*:[^\n=]*[?+:]?=[^\n]*$|^ *(?:(?:export|override|private) +)*define\b(?s:.*?)(?:^ *endef\b|\z)")
        .ok()
});

fn make_values(text: &str) -> Vec<Range<usize>> {
    MAKE_ASSIGNMENT
        .iter()
        .flat_map(|re| re.find_iter(text))
        .map(|found| found.range())
        .collect()
}

fn yaml_blocks(text: &str) -> Vec<Range<usize>> {
    let mut kept = Vec::new();
    for block in super::yaml_blocks(text) {
        let body = text.get(block.clone()).unwrap_or("");
        let indent = body
            .lines()
            .find(|line| !line.trim().is_empty())
            .map_or(0, |line| line.len() - line.trim_start_matches(' ').len());
        let header = text.get(..block.start).unwrap_or("").lines().next_back();
        let sized = header
            .and_then(|line| line.rsplit(['|', '>']).next())
            .is_some_and(|size| size.contains(|c: char| c.is_ascii_digit()));
        let mut at = block.start;
        for line in body.split_inclusive('\n') {
            let content = line.trim_end_matches(['\n', '\r']);
            if sized || content.len() > indent || !content.trim().is_empty() {
                kept.push(at..at + line.len());
            }
            at += line.len();
        }
    }
    kept
}

#[cfg(test)]
pub(super) fn patterns_compile() -> bool {
    KEPT_SPACE.is_some() && MAKE_ASSIGNMENT.is_some() && COPIED.is_some()
}
