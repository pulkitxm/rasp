use std::cell::OnceCell;
use std::collections::HashSet;
use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::comments;
use crate::lang::Lang;

#[derive(Debug, Clone, Copy)]
struct Quote {
    open: &'static str,
    close: &'static str,
    escapes: bool,
}

const fn quote(mark: &'static str) -> Quote {
    Quote {
        open: mark,
        close: mark,
        escapes: true,
    }
}

const fn raw(open: &'static str, close: &'static str) -> Quote {
    Quote {
        open,
        close,
        escapes: false,
    }
}

#[derive(Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent per-language syntax switches"
)]
struct Grammar {
    line_comments: &'static [&'static str],
    block_comments: &'static [(&'static str, &'static str)],
    long: &'static [Quote],
    short: &'static [u8],
    chars: bool,
    spaced_hash: bool,
    heredocs: bool,
    shifts: bool,
    inline_html: bool,
}

const SLASHES: &[(&str, &str)] = &[("/*", "*/")];
const DOUBLE_TRIPLE: &[Quote] = &[quote("\"\"\"")];
const TRIPLES: &[Quote] = &[quote("\"\"\""), quote("'''")];

const BRACED: Grammar = Grammar {
    line_comments: &["//"],
    block_comments: SLASHES,
    long: DOUBLE_TRIPLE,
    short: b"\"",
    chars: true,
    spaced_hash: false,
    heredocs: false,
    shifts: false,
    inline_html: false,
};
const PYTHON: Grammar = Grammar {
    line_comments: &["#"],
    block_comments: &[],
    long: TRIPLES,
    short: b"\"'",
    chars: false,
    spaced_hash: false,
    heredocs: false,
    shifts: false,
    inline_html: false,
};
const SHELL: Grammar = Grammar {
    line_comments: &["#"],
    block_comments: &[],
    long: &[quote("$'"), raw("'", "'"), quote("\"")],
    short: b"",
    chars: false,
    spaced_hash: true,
    heredocs: true,
    shifts: false,
    inline_html: false,
};
const RUBY: Grammar = Grammar {
    line_comments: &["#"],
    block_comments: &[("\n=begin", "\n=end")],
    long: &[quote("'"), quote("\""), quote("`")],
    short: b"",
    chars: false,
    spaced_hash: true,
    heredocs: true,
    shifts: true,
    inline_html: false,
};
const LISP: Grammar = Grammar {
    line_comments: &[";"],
    block_comments: &[("#|", "|#")],
    long: &[quote("\"")],
    short: b"",
    chars: false,
    spaced_hash: false,
    heredocs: false,
    shifts: false,
    inline_html: false,
};

fn grammar(lang: Lang, ext: &str) -> Option<Grammar> {
    Some(match lang {
        Lang::Java | Lang::Kotlin | Lang::Swift => BRACED,
        Lang::C | Lang::Cpp => Grammar {
            long: const { &[quote("\"")] },
            short: b"",
            ..BRACED
        },
        Lang::CSharp => Grammar {
            long: const {
                &[
                    quote("\"\"\""),
                    raw("@$\"", "\""),
                    raw("$@\"", "\""),
                    raw("@\"", "\""),
                ]
            },
            ..BRACED
        },
        Lang::Php => Grammar {
            line_comments: &["//", "#"],
            block_comments: SLASHES,
            chars: false,
            spaced_hash: false,
            inline_html: true,
            ..RUBY
        },
        Lang::Ruby => RUBY,
        Lang::Shell => SHELL,
        Lang::PowerShell => Grammar {
            block_comments: &[("<#", "#>")],
            long: const {
                &[
                    raw("@\"", "\"@"),
                    raw("@'", "'@"),
                    raw("\"", "\""),
                    raw("'", "'"),
                ]
            },
            ..PYTHON
        },
        Lang::Terraform => Grammar {
            line_comments: &["#", "//"],
            block_comments: SLASHES,
            long: &[],
            heredocs: true,
            short: b"\"",
            ..PYTHON
        },
        Lang::Nix => Grammar {
            block_comments: SLASHES,
            long: const { &[raw("''", "''"), quote("\"")] },
            short: b"",
            ..PYTHON
        },
        Lang::Toml | Lang::Python => PYTHON,
        Lang::Sql => Grammar {
            line_comments: &["--"],
            block_comments: SLASHES,
            long: const {
                &[
                    raw("$$", "$$"),
                    raw("'", "'"),
                    raw("\"", "\""),
                    raw("`", "`"),
                ]
            },
            short: b"",
            ..BRACED
        },
        Lang::Dockerfile => Grammar {
            long: &[],
            short: b"",
            heredocs: true,
            ..PYTHON
        },
        Lang::Text => other(ext)?,
        _ => return None,
    })
}

fn other(ext: &str) -> Option<Grammar> {
    Some(match ext {
        "scala" | "sc" | "sbt" | "groovy" | "gradle" | "dart" | "fs" | "fsx" | "cr" => Grammar {
            long: TRIPLES,
            ..BRACED
        },
        "ex" | "exs" | "jl" | "nim" | "coffee" | "bzl" | "bazel" | "star" | "pyx" | "pxd"
        | "pyw" | "gd" => PYTHON,
        "mm" | "m" | "cu" | "cuh" | "inc" | "inl" | "ino" | "ixx" | "hxx" | "d" => Grammar {
            long: const { &[quote("\"")] },
            short: b"",
            ..BRACED
        },
        "lua" => Grammar {
            line_comments: &["--"],
            long: const {
                &[
                    raw("[[", "]]"),
                    raw("[=[", "]=]"),
                    raw("[==[", "]==]"),
                    raw("[===[", "]===]"),
                ]
            },
            ..PYTHON
        },
        "cmake" => Grammar {
            long: const { &[raw("[[", "]]"), raw("[=[", "]=]"), quote("\"")] },
            short: b"",
            ..PYTHON
        },
        "clj" | "cljs" | "cljc" | "edn" | "el" | "lisp" | "cl" | "scm" | "ss" | "rkt" => LISP,
        "r" | "pl" | "pm" | "t" | "tcl" | "cgi" | "gemspec" | "podspec" | "ru" | "thor"
        | "jbuilder" | "rbw" => RUBY,
        "awk" | "jq" | "bats" | "ksh" | "csh" | "tcsh" => SHELL,
        "ml" | "mli" | "hs" => Grammar {
            line_comments: &[],
            block_comments: &[("(*", "*)"), ("{-", "-}")],
            long: const { &[raw("{|", "|}"), raw("|]", "|]"), quote("\"")] },
            short: b"",
            ..BRACED
        },
        "erl" | "hrl" => Grammar {
            line_comments: &["%"],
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
    "spec",
    "mk",
    "am",
    "ac",
    "m4",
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

fn shebang(text: &str) -> Option<Lang> {
    let line = text.strip_prefix("#!")?.lines().next()?;
    let program = line
        .split_whitespace()
        .map(|word| word.rsplit('/').next().unwrap_or(word))
        .find(|word| *word != "env" && !word.starts_with('-') && !word.contains('='))?;
    let program = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    Some(match program {
        "sh" | "bash" | "zsh" | "dash" | "ksh" | "ash" | "awk" | "gawk" | "bats" => Lang::Shell,
        "python" | "pypy" | "uv" => Lang::Python,
        "ruby" | "perl" => Lang::Ruby,
        "node" | "deno" | "bun" => Lang::JavaScript,
        "php" => Lang::Php,
        "make" => Lang::Makefile,
        _ => return None,
    })
}

fn language(rel: &str, text: &str) -> (Lang, String) {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_ascii_lowercase();
    let ext = name
        .rsplit_once('.')
        .map_or_default(|(_, ext)| ext.to_owned());
    let detected = Lang::detect(rel);
    let lang = if detected == Lang::Text {
        match name.as_str() {
            "gemfile" | "rakefile" | "podfile" | "fastfile" | "vagrantfile" | "brewfile"
            | "guardfile" | "capfile" | "dangerfile" | "appfile" | "berksfile" | "thorfile"
            | "puppetfile" => Lang::Ruby,
            "sconstruct" | "sconscript" | "build" | "workspace" | "tiltfile" | "snakefile" => {
                Lang::Python
            }
            "jenkinsfile" => Lang::Java,
            "pipfile" => Lang::Toml,
            _ if matches!(ext.as_str(), "mk" | "mak" | "make" | "am") => Lang::Makefile,
            _ => shebang(text).unwrap_or(detected),
        }
    } else {
        detected
    };
    (lang, ext)
}

fn rule(lang: Lang, rel: &str, ext: &str, text: &str) -> Rule {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_ascii_lowercase();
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
    let start = text.trim_start_matches('\u{feff}');
    if start.starts_with("<?xml") || XML.contains(&ext) {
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
        || other(ext).is_some();
    if known { Rule::Known } else { Rule::Never }
}

impl Literals {
    pub(crate) fn find(rel: &str, text: &str) -> Self {
        let (lang, ext) = language(rel, text);
        let ext = if rel.ends_with("CMakeLists.txt") {
            "cmake"
        } else {
            &ext
        };
        let rule = rule(lang, rel, ext, text);
        let mut ranges = Vec::new();
        let mut lost = false;
        if lang.is_js_family() || matches!(lang, Lang::Go | Lang::Rust) {
            ranges.extend(
                comments::lex(text, lang)
                    .strings
                    .iter()
                    .map(|&(start, end)| start..end),
            );
        } else if lang == Lang::Yaml {
            ranges.extend(yaml_blocks(text));
        } else if lang == Lang::Makefile {
            ranges.extend(make_values(text));
        } else if let Some(grammar) = grammar(lang, ext) {
            (ranges, lost) = scan(text, grammar);
        }
        let has_markup = matches!(
            lang,
            Lang::Vue | Lang::Svelte | Lang::Astro | Lang::Markdown
        );
        if has_markup || matches!(rule, Rule::Markup | Rule::Xml) {
            ranges.extend(kept_elements(text));
        }
        if rule == Rule::Xml {
            ranges.extend(xml_content(text));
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
            || self.rule != Rule::Xml && self.ranges.iter().any(|range| range.end >= text.len())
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

static KEPT_ELEMENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?is)<pre\b.*?(?:</pre\s*>|\z)|<textarea\b.*?(?:</textarea\s*>|\z)|<!\[CDATA\[.*?(?:\]\]>|\z)|<(?:\w+:)?\w+\b[^<>]*\bxml:space\s*=\s*.preserve[^<>]*>[^<]*<").ok()
});

fn kept_elements(text: &str) -> Vec<Range<usize>> {
    KEPT_ELEMENT
        .iter()
        .flat_map(|re| re.find_iter(text).map(|found| found.range()))
        .collect()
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

static MAKE_ASSIGNMENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?m)^ *(?:(?:export|override|private) +)*[^\s:#=]+ *(?:\+|\?|::?:?|!)?= *[^\n]*$|^[^\t\n#][^\n:=]*:[^\n=]*[?+:]?=[^\n]*$|^ *define\b(?s:.*?)(?:^ *endef\b|\z)")
        .ok()
});

fn make_values(text: &str) -> Vec<Range<usize>> {
    MAKE_ASSIGNMENT
        .iter()
        .flat_map(|re| re.find_iter(text))
        .map(|found| {
            found.start()..found.end() + usize::from(!found.as_str().ends_with(char::is_whitespace))
        })
        .collect()
}

fn yaml_blocks(text: &str) -> Vec<Range<usize>> {
    let mut kept = Vec::new();
    for block in crate::rules::yaml_blocks(text) {
        let body = text.get(block.clone()).unwrap_or("");
        let indent = body
            .lines()
            .find(|line| !line.trim().is_empty())
            .map_or(0, |line| line.len() - line.trim_start_matches(' ').len());
        let mut at = block.start;
        for line in body.split_inclusive('\n') {
            let content = line.trim_end_matches(['\n', '\r']);
            if content.len() > indent || !content.trim().is_empty() {
                kept.push(at..at + line.len());
            }
            at += line.len();
        }
    }
    kept
}

fn starts(bytes: &[u8], at: usize, mark: &str) -> bool {
    bytes
        .get(at..)
        .is_some_and(|rest| rest.starts_with(mark.as_bytes()))
}

#[derive(Debug)]
struct Heredoc {
    word: String,
    indented: bool,
    maybe: bool,
}

struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    grammar: Grammar,
    found: Vec<Range<usize>>,
    waiting: Vec<Heredoc>,
    lines: OnceCell<HashSet<&'a str>>,
    lost: bool,
}

fn scan(text: &str, grammar: Grammar) -> (Vec<Range<usize>>, bool) {
    let mut scanner = Scanner {
        text,
        bytes: text.as_bytes(),
        grammar,
        found: Vec::new(),
        waiting: Vec::new(),
        lines: OnceCell::new(),
        lost: false,
    };
    scanner.run();
    (scanner.found, scanner.lost)
}

impl Scanner<'_> {
    fn run(&mut self) {
        let mut at = if self.grammar.inline_html {
            self.inline_html(0)
        } else {
            0
        };
        while let Some(&byte) = self.bytes.get(at) {
            at = if byte == b'\n' && !self.waiting.is_empty() {
                self.heredoc_bodies(at + 1)
            } else {
                self.step(at, byte)
            };
        }
    }

    fn step(&mut self, at: usize, byte: u8) -> usize {
        let grammar = self.grammar;
        if byte == b'\\' {
            return at + 2;
        }
        if grammar.inline_html && starts(self.bytes, at, "?>") {
            return self.inline_html(at + 2);
        }
        if let Some(end) = self.comment(at, byte) {
            return end;
        }
        if grammar.heredocs && starts(self.bytes, at, "<<") {
            return self.heredoc(at);
        }
        for quote in grammar.long {
            if starts(self.bytes, at, quote.open) {
                return self.long(at, *quote);
            }
        }
        if grammar.short.contains(&byte) {
            return self.short(at, byte);
        }
        if grammar.chars && byte == b'\'' {
            return self.character(at);
        }
        at + 1
    }

    fn comment(&self, at: usize, byte: u8) -> Option<usize> {
        for (open, close) in self.grammar.block_comments {
            if starts(self.bytes, at, open) {
                let from = at + open.len();
                return Some(
                    self.bytes
                        .get(from..)
                        .and_then(|rest| memchr::memmem::find(rest, close.as_bytes()))
                        .map_or(self.bytes.len(), |end| from + end + close.len()),
                );
            }
        }
        let marker = self
            .grammar
            .line_comments
            .iter()
            .any(|mark| starts(self.bytes, at, mark));
        let alone = at == 0
            || self
                .bytes
                .get(at - 1)
                .is_some_and(|before| before.is_ascii_whitespace() || *before == b';');
        (marker && !(self.grammar.spaced_hash && byte == b'#' && !alone)).then(|| {
            let end = self.line_end(at);
            let comment = self.bytes.get(at..end).unwrap_or(&[]);
            memchr::memmem::find(comment, b"?>")
                .filter(|_| self.grammar.inline_html)
                .map_or(end, |close| at + close)
        })
    }

    fn inline_html(&mut self, at: usize) -> usize {
        let rest = self.bytes.get(at..).unwrap_or(&[]);
        let eaten = if rest.starts_with(b"\r\n") {
            2
        } else {
            usize::from(rest.starts_with(b"\n"))
        };
        let end = memchr::memmem::find(rest, b"<?").map_or(self.bytes.len(), |open| at + open);
        if at > 0 && at + eaten < end {
            self.found.push(at + eaten..end);
        } else if at == 0 && end > 0 {
            self.found.push(0..end);
        }
        end + 2
    }

    fn line_end(&self, at: usize) -> usize {
        self.bytes
            .get(at..)
            .and_then(|rest| memchr::memchr(b'\n', rest))
            .map_or(self.bytes.len(), |end| at + end)
    }

    fn long(&mut self, at: usize, quote: Quote) -> usize {
        let mut i = at + quote.open.len();
        while let Some(&byte) = self.bytes.get(i) {
            if quote.escapes && byte == b'\\' {
                i += 2;
            } else if starts(self.bytes, i, quote.close) {
                let end = i + quote.close.len();
                self.found.push(at..end);
                return end;
            } else {
                i += 1;
            }
        }
        self.lost = true;
        self.bytes.len()
    }

    fn short(&self, at: usize, mark: u8) -> usize {
        let mut i = at + 1;
        while let Some(&byte) = self.bytes.get(i) {
            match byte {
                b'\\' => i += 2,
                b'\n' => return i,
                _ if byte == mark => return i + 1,
                _ => i += 1,
            }
        }
        i
    }

    fn character(&self, at: usize) -> usize {
        let end = if self.bytes.get(at + 1) == Some(&b'\\') {
            at + 3
        } else {
            at + 2
        };
        if self.bytes.get(end) == Some(&b'\'') {
            end + 1
        } else {
            at + 1
        }
    }

    fn heredoc(&mut self, at: usize) -> usize {
        let mut i = at + 2;
        let mut indented = false;
        while matches!(self.bytes.get(i), Some(b'<' | b'-' | b'~')) && i < at + 4 {
            indented = true;
            i += 1;
        }
        let spaced = self.bytes.get(i) == Some(&b' ');
        while self.bytes.get(i) == Some(&b' ') {
            i += 1;
        }
        let quoted = self
            .bytes
            .get(i)
            .copied()
            .filter(|byte| matches!(byte, b'\'' | b'"' | b'`' | b'\\'));
        if quoted.is_some() {
            i += 1;
        }
        let word: String = self
            .text
            .get(i..)
            .unwrap_or("")
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '!' | '%' | '+'))
            .collect();
        let starts_word = word
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || matches!(c, '_' | '!' | '%' | '+'));
        if !starts_word {
            return at + 2;
        }
        i += word.len();
        if quoted.is_some_and(|mark| mark != b'\\' && self.bytes.get(i) == Some(&mark)) {
            i += 1;
        }
        let maybe = spaced && self.grammar.shifts;
        let text = self.text;
        let lines = || text.lines().map(str::trim_start).collect();
        if maybe && !self.lines.get_or_init(lines).contains(word.as_str()) {
            return at + 2;
        }
        self.waiting.push(Heredoc {
            word,
            indented,
            maybe,
        });
        i
    }

    fn heredoc_bodies(&mut self, from: usize) -> usize {
        let mut at = from;
        let inline_html = self.grammar.inline_html;
        for heredoc in std::mem::take(&mut self.waiting) {
            let start = at;
            let mut closed = false;
            while at < self.bytes.len() {
                let end = self.line_end(at);
                let line = self.text.get(at..end).unwrap_or("");
                let line = if heredoc.indented {
                    line.trim_start()
                } else {
                    line
                };
                let ends = line
                    .strip_prefix(heredoc.word.as_str())
                    .is_some_and(|rest| {
                        matches!(rest, "" | "\r")
                            || inline_html
                                && !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
                    });
                if ends {
                    closed = true;
                    break;
                }
                at = end + 1;
            }
            if !closed && heredoc.maybe {
                at = start;
                continue;
            }
            self.found.push(start..at.min(self.bytes.len()));
            self.lost |= !closed;
            at = self.line_end(at.min(self.bytes.len()));
        }
        at
    }
}

#[cfg(test)]
pub(super) fn patterns_compile() -> bool {
    KEPT_ELEMENT.is_some() && MAKE_ASSIGNMENT.is_some()
}
