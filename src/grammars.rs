use crate::lang::Lang;
use crate::plain::{self, Plain};

#[derive(Clone, Copy)]
pub(crate) struct Quote {
    pub(crate) open: &'static str,
    pub(crate) close: &'static str,
    pub(crate) escape: Option<u8>,
    pub(crate) one_line: bool,
    pub(crate) interpolates: bool,
}

pub(crate) const fn quote(open: &'static str, close: &'static str) -> Quote {
    Quote {
        open,
        close,
        escape: None,
        one_line: false,
        interpolates: false,
    }
}

impl Quote {
    pub(crate) const fn escaped_by(mut self, byte: u8) -> Self {
        self.escape = Some(byte);
        self
    }

    pub(crate) const fn on_one_line(mut self) -> Self {
        self.one_line = true;
        self
    }

    pub(crate) const fn interpolated(mut self) -> Self {
        self.interpolates = true;
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dialect {
    Shell,
    Ruby,
    Php,
    Terraform,
    Dollar,
    Yaml,
}

pub(crate) struct Interpolation {
    pub(crate) open: &'static str,
    pub(crate) nests: u8,
    pub(crate) close: u8,
}

pub(crate) struct Grammar {
    pub(crate) line_comments: &'static [&'static str],
    pub(crate) hash_after: Option<&'static [u8]>,
    pub(crate) block_comments: &'static [(&'static str, &'static str)],
    pub(crate) quotes: &'static [Quote],
    pub(crate) escape: Option<u8>,
    pub(crate) interpolation: &'static [Interpolation],
    pub(crate) dialect: Option<Dialect>,
    pub(crate) own_line_comments: bool,
}

pub(crate) const PLAIN: Grammar = Grammar {
    line_comments: &["#"],
    hash_after: None,
    block_comments: &[],
    quotes: &[],
    escape: None,
    interpolation: &[],
    dialect: None,
    own_line_comments: false,
};

pub(crate) const COMMAND: &[Interpolation] = &[Interpolation {
    open: "$(",
    nests: b'(',
    close: b')',
}];

const SHELL_COMMAND: &[Interpolation] = &[
    Interpolation {
        open: "$(",
        nests: b'(',
        close: b')',
    },
    Interpolation {
        open: "`",
        nests: 0,
        close: b'`',
    },
];

const BRACES: &[Interpolation] = &[Interpolation {
    open: "${",
    nests: b'{',
    close: b'}',
}];

pub(crate) const SHELL: Grammar = Grammar {
    hash_after: Some(b";&"),
    quotes: &[
        quote("$'", "'").escaped_by(b'\\'),
        quote("'", "'"),
        quote("\"", "\"").escaped_by(b'\\').interpolated(),
    ],
    escape: Some(b'\\'),
    interpolation: SHELL_COMMAND,
    dialect: Some(Dialect::Shell),
    ..PLAIN
};

pub(crate) const FISH_SHELL: Grammar = Grammar {
    hash_after: Some(b";&|("),
    quotes: &[
        quote("'", "'").escaped_by(b'\\'),
        quote("\"", "\"").escaped_by(b'\\').interpolated(),
    ],
    escape: Some(b'\\'),
    interpolation: COMMAND,
    ..PLAIN
};

pub(crate) const DOCKERFILE: Grammar = Grammar {
    own_line_comments: true,
    quotes: &[
        quote("'", "'").escaped_by(b'\\').on_one_line(),
        quote("\"", "\"").escaped_by(b'\\').on_one_line(),
    ],
    escape: Some(b'\\'),
    dialect: Some(Dialect::Shell),
    ..PLAIN
};

pub(crate) const MAKEFILE: Grammar = Grammar {
    dialect: None,
    ..DOCKERFILE
};

pub(crate) const RUBY: Grammar = Grammar {
    block_comments: &[("\n=begin", "\n=end")],
    quotes: &[
        quote("'", "'").escaped_by(b'\\'),
        quote("\"", "\"").escaped_by(b'\\').interpolated(),
        quote("`", "`").escaped_by(b'\\').interpolated(),
        quote("\n__END__\n", "\0"),
        quote("\n__END__\r\n", "\0"),
    ],
    escape: Some(b'\\'),
    interpolation: &[Interpolation {
        open: "#{",
        nests: b'{',
        close: b'}',
    }],
    dialect: Some(Dialect::Ruby),
    ..PLAIN
};

pub(crate) const PHP: Grammar = Grammar {
    line_comments: &["//", "#"],
    block_comments: &[("/*", "*/")],
    quotes: &[
        quote("'", "'").escaped_by(b'\\'),
        quote("\"", "\"").escaped_by(b'\\').interpolated(),
        quote("`", "`").escaped_by(b'\\'),
    ],
    interpolation: &[
        Interpolation {
            open: "{$",
            nests: b'{',
            close: b'}',
        },
        Interpolation {
            open: "${",
            nests: b'{',
            close: b'}',
        },
    ],
    dialect: Some(Dialect::Php),
    ..PLAIN
};

pub(crate) const POWERSHELL: Grammar = Grammar {
    hash_after: Some(b";(){}|&,"),
    block_comments: &[("<#", "#>")],
    quotes: &[
        quote("@\"", "\n\"@"),
        quote("@'", "\n'@"),
        quote("\"", "\"").escaped_by(b'`').interpolated(),
        quote("'", "'"),
    ],
    escape: Some(b'`'),
    interpolation: COMMAND,
    ..PLAIN
};

pub(crate) const TERRAFORM: Grammar = Grammar {
    line_comments: &["#", "//"],
    block_comments: &[("/*", "*/")],
    quotes: &[quote("\"", "\"")
        .escaped_by(b'\\')
        .on_one_line()
        .interpolated()],
    interpolation: &[
        Interpolation {
            open: "${",
            nests: b'{',
            close: b'}',
        },
        Interpolation {
            open: "%{",
            nests: b'{',
            close: b'}',
        },
    ],
    dialect: Some(Dialect::Terraform),
    ..PLAIN
};

pub(crate) const NIX: Grammar = Grammar {
    block_comments: &[("/*", "*/")],
    quotes: &[
        quote("''", "''").interpolated(),
        quote("\"", "\"").escaped_by(b'\\').interpolated(),
    ],
    interpolation: BRACES,
    ..PLAIN
};

pub(crate) const SQL: Grammar = Grammar {
    line_comments: &["--"],
    block_comments: &[("/*", "*/")],
    quotes: &[quote("'", "'"), quote("\"", "\""), quote("`", "`")],
    ..PLAIN
};

pub(crate) const MYSQL: Grammar = Grammar {
    quotes: &[
        quote("'", "'").escaped_by(b'\\'),
        quote("\"", "\"").escaped_by(b'\\'),
        quote("`", "`"),
    ],
    ..SQL
};

pub(crate) const POSTGRES: Grammar = Grammar {
    dialect: Some(Dialect::Dollar),
    ..SQL
};

pub(crate) const TOML: Grammar = Grammar {
    quotes: &[
        quote("\"\"\"", "\"\"\"").escaped_by(b'\\'),
        quote("'''", "'''"),
        quote("\"", "\"").escaped_by(b'\\').on_one_line(),
        quote("'", "'").on_one_line(),
    ],
    ..PLAIN
};

pub(crate) const MYSQL_COMMENTS: Grammar = Grammar {
    line_comments: &["--", "#"],
    ..MYSQL
};

pub(crate) const TSQL: Grammar = Grammar {
    quotes: &[
        quote("'", "'"),
        quote("\"", "\""),
        quote("[", "]").on_one_line(),
    ],
    ..SQL
};

const LUA: Grammar = Grammar {
    line_comments: &["--"],
    block_comments: &[
        ("--[[", "]]"),
        ("--[=[", "]=]"),
        ("--[==[", "]==]"),
        ("--[===[", "]===]"),
        ("--[====[", "]====]"),
        ("--[=====[", "]=====]"),
    ],
    quotes: &[
        quote("[[", "]]"),
        quote("[=[", "]=]"),
        quote("[==[", "]==]"),
        quote("[===[", "]===]"),
        quote("[====[", "]====]"),
        quote("[=====[", "]=====]"),
        quote("'", "'").escaped_by(b'\\'),
        quote("\"", "\"").escaped_by(b'\\'),
        quote("`", "`").escaped_by(b'\\'),
    ],
    ..PLAIN
};

pub(crate) const YAML: Grammar = Grammar {
    hash_after: Some(b""),
    dialect: Some(Dialect::Yaml),
    ..PLAIN
};

#[expect(
    variant_size_differences,
    reason = "a reference next to one byte, made once a file"
)]
pub(crate) enum Known {
    Plain(&'static Plain),
    Like(Lang),
    Prose,
    Markup,
}

const PROSE_NAMES: &[&str] = &[
    "authors",
    "changelog",
    "changes",
    "code_of_conduct",
    "contributing",
    "contributors",
    "copying",
    "credits",
    "history",
    "install",
    "licence",
    "license",
    "maintainers",
    "news",
    "notice",
    "readme",
    "security",
    "thanks",
    "todo",
];

const MAKEFILES: &[&str] = &["am", "common", "in", "inc", "include", "linux", "win"];

fn from_name(name: &str) -> Option<Known> {
    Some(match name {
        "cmakelists.txt" => Known::Plain(&plain::CMAKE),
        "jenkinsfile" => Known::Plain(&plain::GROOVY),
        "rakefile" | "gemfile" | "podfile" | "fastfile" | "appfile" | "vagrantfile"
        | "brewfile" | "guardfile" | "capfile" | "dangerfile" => Known::Like(Lang::Ruby),
        "build.bazel" | "workspace.bazel" | "module.bazel" | "sconstruct" | "sconscript"
        | "wscript" | "tiltfile" | "snakefile" => Known::Like(Lang::Python),
        ".bashrc" | ".bash_profile" | ".bash_aliases" | ".bash_logout" | ".profile" | ".zshrc"
        | ".zshenv" | ".zprofile" | ".envrc" | "pkgbuild" => Known::Like(Lang::Shell),
        ".gitattributes" | ".gitmodules" | ".gitconfig" | ".editorconfig" | ".mailmap"
        | "codeowners" => Known::Plain(&plain::INI),
        _ if name.starts_with('.') && name.ends_with("ignore") => Known::Plain(&plain::INI),
        _ if name
            .strip_prefix("makefile.")
            .is_some_and(|ext| MAKEFILES.contains(&ext)) =>
        {
            Known::Like(Lang::Makefile)
        }
        _ if PROSE_NAMES.contains(&name) => Known::Prose,
        _ => return None,
    })
}

fn from_extension(ext: &str) -> Option<Known> {
    Some(match ext {
        "txt" | "rst" | "adoc" | "asciidoc" => Known::Prose,
        "svg" | "xsl" | "xslt" | "xsd" | "wsdl" | "dtd" | "csproj" | "vbproj" | "fsproj"
        | "vcxproj" | "props" | "targets" | "nuspec" | "plist" | "xaml" | "axaml" | "resx"
        | "pom" | "rss" | "atom" | "storyboard" | "xib" | "xhtml" | "iml" | "slnx" => Known::Markup,
        "lua" | "luau" => Known::Plain(&plain::LUA),
        "dart" => Known::Plain(&plain::DART),
        "scala" | "sbt" => Known::Plain(&plain::SCALA),
        "groovy" | "gradle" | "gvy" => Known::Plain(&plain::GROOVY),
        "erl" | "hrl" => Known::Plain(&plain::ERLANG),
        "ex" | "exs" => Known::Plain(&plain::ELIXIR),
        "clj" | "cljs" | "cljc" | "edn" | "el" | "lisp" | "scm" | "ss" | "rkt" => {
            Known::Plain(&plain::LISP)
        }
        "nim" | "nims" => Known::Plain(&plain::NIM),
        "jl" => Known::Plain(&plain::JULIA),
        "r" => Known::Plain(&plain::R),
        "cmake" => Known::Plain(&plain::CMAKE),
        "graphql" | "gql" => Known::Plain(&plain::GRAPHQL),
        "zig" | "zon" => Known::Plain(&plain::ZIG),
        "hs" => Known::Plain(&plain::HASKELL),
        "proto" | "thrift" => Known::Plain(&plain::INTERFACE),
        "ini" | "cfg" => Known::Plain(&plain::INI),
        "ksh" | "bats" | "ebuild" => Known::Like(Lang::Shell),
        "mk" | "mak" => Known::Like(Lang::Makefile),
        "gemspec" | "podspec" | "ru" | "jbuilder" => Known::Like(Lang::Ruby),
        "phtml" | "inc" => Known::Like(Lang::Php),
        "bzl" | "star" | "pyx" | "pxd" | "pxi" => Known::Like(Lang::Python),
        "hxx" | "inl" | "ipp" | "tpp" | "ino" | "cu" | "cuh" | "glsl" | "frag" | "vert"
        | "hlsl" | "metal" | "mm" => Known::Like(Lang::Cpp),
        "ets" => Known::Like(Lang::TypeScript),
        _ => return None,
    })
}

fn from_first_line(line: &str) -> Option<Known> {
    let program = line
        .split(['/', ' ', '\t'])
        .rfind(|part| !part.is_empty() && !part.starts_with('-'))?;
    Some(Known::Like(
        match program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.') {
            "sh" | "bash" | "zsh" | "ksh" | "dash" => Lang::Shell,
            "python" => Lang::Python,
            "ruby" => Lang::Ruby,
            "node" => Lang::JavaScript,
            "php" => Lang::Php,
            _ => return None,
        },
    ))
}

pub(crate) fn instead_of(path: &str, lang: Lang) -> Option<&'static Plain> {
    match lang {
        Lang::Makefile if path.to_ascii_lowercase().ends_with("justfile") => Some(&plain::JUST),
        Lang::Shell if path.to_ascii_lowercase().ends_with(".fish") => Some(&plain::FISH),
        _ => None,
    }
}

pub(crate) fn known(path: &str, text: &str) -> Option<Known> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let name = path.rsplit('/').next().unwrap_or(path);
    let lower = name.to_ascii_lowercase();
    let first_line = text.lines().next().and_then(|line| line.strip_prefix("#!"));
    let found = match lower.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()) {
        Some((_, ext)) => from_name(&lower).or_else(|| from_extension(ext)),
        None if first_line.is_some() => from_first_line(first_line?),
        None => from_name(&lower)
            .or_else(|| matches!(name, "BUILD" | "WORKSPACE").then_some(Known::Like(Lang::Python))),
    };
    let is_licence = || crate::keep::is_licence(path, text).then_some(Known::Prose);
    found.or_else(is_licence).filter(|known| match known {
        Known::Markup => text.trim_start().starts_with('<'),
        Known::Like(Lang::Php) => text.contains("<?php"),
        _ => true,
    })
}

pub(crate) fn scanned(path: &str) -> Option<&'static Grammar> {
    let (_, ext) = path.rsplit_once('.')?;
    ["lua", "luau"]
        .iter()
        .any(|lua| ext.eq_ignore_ascii_case(lua))
        .then_some(&LUA)
}

pub(crate) fn read_as(path: &str, text: &str, lang: Lang) -> Lang {
    match known(path, text) {
        Some(Known::Like(like)) if lang == Lang::Text => like,
        _ => lang,
    }
}
