use super::shell::program;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Judgement {
    Local,
    Unknown(String),
}

const LOCAL: &[&str] = &[
    "aclocal",
    "asv",
    "lscpu",
    "php-cs-fixer",
    "pint",
    "rector",
    "build",
    "compileall",
    "doctest",
    "ensurepip",
    "griffe",
    "json.tool",
    "nose2",
    "pip-compile",
    "pip-sync",
    "platform",
    "site",
    "sw_vers",
    "sysctl",
    "timeit",
    "unittest",
    "venv",
    "virtualenv",
    "zipfile",
    ":",
    "[",
    "[[",
    "}",
    "((",
    "actionlint",
    "addlicense",
    "ajv",
    "ansible-lint",
    "ar",
    "astro",
    "attw",
    "autoconf",
    "autoflake",
    "autoheader",
    "automake",
    "autopep8",
    "autopoint",
    "autoreconf",
    "ava",
    "awk",
    "babel",
    "bandit",
    "base64",
    "basedpyright",
    "basename",
    "bats",
    "bc",
    "biome",
    "black",
    "brakeman",
    "break",
    "bundle-audit",
    "bunzip2",
    "busted",
    "bzip2",
    "c++",
    "c8",
    "cal",
    "case",
    "cat",
    "cbindgen",
    "cc",
    "ccache",
    "cd",
    "checkmake",
    "checkov",
    "chgrp",
    "chmod",
    "cjson",
    "cksum",
    "clang",
    "clang++",
    "clang-format",
    "clang-tidy",
    "clear",
    "clippy-driver",
    "clj-kondo",
    "cloc",
    "cmake",
    "cmp",
    "codespell",
    "column",
    "comm",
    "command",
    "compgen",
    "commitlint",
    "concurrently",
    "conftest",
    "continue",
    "coverage",
    "cp",
    "cpack",
    "cppcheck",
    "cpplint",
    "cspell",
    "ctest",
    "curl",
    "cut",
    "cygpath",
    "cwebp",
    "cypress",
    "cython",
    "date",
    "dd",
    "declare",
    "del",
    "del-cli",
    "depcheck",
    "deptry",
    "detekt",
    "df",
    "dialyzer",
    "diff",
    "diff-cover",
    "dir",
    "dirname",
    "disown",
    "djlint",
    "dmypy",
    "do",
    "done",
    "doxygen",
    "dpdm",
    "dprint",
    "du",
    "dub",
    "echo",
    "egrep",
    "elif",
    "else",
    "elm-test",
    "env",
    "erb_lint",
    "erlc",
    "errcheck",
    "esac",
    "esbuild",
    "eslint",
    "eval",
    "exit",
    "expand",
    "export",
    "expr",
    "false",
    "fc-list",
    "fgrep",
    "fi",
    "file",
    "find",
    "flake8",
    "fold",
    "for",
    "free",
    "g++",
    "gatsby",
    "gawk",
    "gcc",
    "gcov",
    "gcovr",
    "gdb",
    "getconf",
    "getent",
    "getopts",
    "gfortran",
    "ghc",
    "ginkgo",
    "gitleaks",
    "gmake",
    "gofmt",
    "gofumpt",
    "goimports",
    "golangci-lint",
    "golint",
    "gosec",
    "gotestsum",
    "govulncheck",
    "grcov",
    "greadlink",
    "grep",
    "groups",
    "gsed",
    "gunzip",
    "gzip",
    "hadolint",
    "hash",
    "head",
    "hexdump",
    "hlint",
    "hostname",
    "html-validate",
    "http-server",
    "iconv",
    "id",
    "ineffassign",
    "infection",
    "interrogate",
    "isort",
    "jar",
    "java",
    "javac",
    "jest",
    "jobs",
    "join",
    "jq",
    "jscpd",
    "karma",
    "kill",
    "knip",
    "ktlint",
    "kubeconform",
    "kubeval",
    "kotlinc",
    "ld",
    "ldd",
    "less",
    "let",
    "libtoolize",
    "license-checker",
    "llvm-cov",
    "llvm-profdata",
    "ln",
    "local",
    "locale",
    "ls",
    "lsof",
    "lua",
    "luac",
    "luacheck",
    "lychee",
    "m4",
    "madge",
    "make",
    "man",
    "mapfile",
    "markdownlint",
    "markdownlint-cli2",
    "md5",
    "md5sum",
    "mdl",
    "meson",
    "misspell",
    "mkdir",
    "mkdirp",
    "mktemp",
    "mocha",
    "mv",
    "mypy",
    "nc",
    "ng",
    "next",
    "nilaway",
    "ninja",
    "nl",
    "nm",
    "nproc",
    "nuxi",
    "nuxt",
    "nyc",
    "objcopy",
    "objdump",
    "obuild",
    "ocamlfind",
    "od",
    "openssl",
    "ormolu",
    "otool",
    "oxlint",
    "parcel",
    "paste",
    "perlcritic",
    "pest",
    "pgrep",
    "phpcs",
    "phpstan",
    "phpunit",
    "phpmd",
    "ping",
    "pip-audit",
    "pkg-config",
    "playwright",
    "popd",
    "pr",
    "prettier",
    "printenv",
    "printf",
    "promtool",
    "protoc",
    "protolint",
    "prove",
    "ps",
    "psalm",
    "publint",
    "pushd",
    "pwd",
    "pycodestyle",
    "pydocstyle",
    "pyflakes",
    "pylint",
    "pyright",
    "pyroma",
    "pytest",
    "py.test",
    "radon",
    "ranlib",
    "read",
    "readarray",
    "readelf",
    "readlink",
    "readonly",
    "realpath",
    "reek",
    "regal",
    "remark",
    "remix",
    "return",
    "rev",
    "revive",
    "rg",
    "rimraf",
    "rm",
    "rmdir",
    "rollup",
    "rspec",
    "rstcheck",
    "rubocop",
    "ruff",
    "rustc",
    "rustdoc",
    "rustfmt",
    "scalafmt",
    "sed",
    "select",
    "semgrep",
    "seq",
    "serve",
    "set",
    "sh",
    "sha1sum",
    "sha256sum",
    "sha512sum",
    "shasum",
    "shellcheck",
    "shfmt",
    "shift",
    "shopt",
    "size",
    "size-limit",
    "sleep",
    "solhint",
    "sort",
    "sphinx-build",
    "split",
    "spectral",
    "standard",
    "standardrb",
    "stat",
    "staticcheck",
    "strings",
    "strip",
    "stty",
    "stylelint",
    "stylua",
    "svelte-check",
    "svelte-kit",
    "swc",
    "swiftformat",
    "swiftlint",
    "sync",
    "syft",
    "tac",
    "tail",
    "tap",
    "tar",
    "tarpaulin",
    "tee",
    "test",
    "tflint",
    "tfsec",
    "then",
    "time",
    "times",
    "touch",
    "tput",
    "tr",
    "trap",
    "tree",
    "trivy",
    "true",
    "truncate",
    "ts-prune",
    "tsc",
    "tsd",
    "tsdown",
    "tslint",
    "tsup",
    "tty",
    "tw",
    "twine",
    "type",
    "type-coverage",
    "typeset",
    "typedoc",
    "typos",
    "ulimit",
    "umask",
    "unalias",
    "uname",
    "unbuild",
    "unexpand",
    "uniq",
    "unlink",
    "unset",
    "until",
    "unxz",
    "unzip",
    "uptime",
    "valgrind",
    "vale",
    "vint",
    "vite",
    "vite-node",
    "vitepress",
    "vitest",
    "vue-cli-service",
    "vue-tsc",
    "vuepress",
    "vulture",
    "wait",
    "wait-on",
    "wasm-objdump",
    "wasm-validate",
    "wasm2wat",
    "wat2wasm",
    "wc",
    "webpack",
    "webpack-cli",
    "wget",
    "which",
    "while",
    "whoami",
    "xcbeautify",
    "xcpretty",
    "xmllint",
    "xo",
    "xxd",
    "xz",
    "yamllint",
    "yapf",
    "yes",
    "yq",
    "zcat",
    "zip",
    "zstd",
    "zstdcat",
    "Write-Host",
    "Write-Output",
    "Get-ChildItem",
    "Test-Path",
    "New-Item",
    "Remove-Item",
    "Copy-Item",
    "Move-Item",
    "Get-Content",
    "Set-Location",
    "npm-run-all",
    "run-s",
    "run-p",
    "taplo",
    "7z",
    "pinact",
    "zizmor",
    "xcodebuild",
    "xcrun",
    "swiftc",
    "mkdocs",
    "goreleaser",
    "in",
    "fuser",
    "bear",
    "tsgo",
    "oxfmt",
    "rasp",
    "cross-env",
    "nix-instantiate",
    "statix",
    "deadnix",
    "nixfmt",
    "alejandra",
    "erl",
    "rebar3",
    "ktfmt",
    "javadoc",
    "sbt",
    "yard-junk",
];

const VERBS: &[(&str, &[&str])] = &[
    ("docusaurus", &["build"]),
    ("flow", &["check", "status", "version"]),
    ("jsr", &["publish"]),
    ("kcd-scripts", &["build", "lint", "test", "typecheck"]),
    ("pip cache", &["dir", "info", "list"]),
    ("ty", &["check", "version"]),
    (
        "vp",
        &["build", "check", "fmt", "install", "lint", "pack", "test"],
    ),
    ("wrangler", &["check", "deploy", "types"]),
    (
        "cargo",
        &[
            "about",
            "asm",
            "audit",
            "auditable",
            "b",
            "bench",
            "bloat",
            "build",
            "c",
            "careful",
            "check",
            "clippy",
            "component",
            "criterion",
            "crev",
            "cyclonedx",
            "deadlinks",
            "deny",
            "doc",
            "d",
            "expand",
            "fetch",
            "fmt",
            "fuzz",
            "generate-lockfile",
            "geiger",
            "hack",
            "hakari",
            "insta",
            "license",
            "license-fmt",
            "llvm-cov",
            "locate-project",
            "machete",
            "make",
            "metadata",
            "minimal-versions",
            "miri",
            "msrv",
            "mutants",
            "ndk",
            "nextest",
            "outdated",
            "package",
            "pkgid",
            "public-api",
            "publish",
            "r",
            "rdme",
            "read-manifest",
            "readme",
            "run",
            "rustc",
            "rustdoc",
            "semver-checks",
            "shear",
            "sort",
            "spellcheck",
            "supply-chain",
            "sync-readme",
            "t",
            "tarpaulin",
            "test",
            "tree",
            "udeps",
            "vendor",
            "verify-project",
            "version",
            "vet",
            "xtask",
            "zigbuild",
            "help",
            "search",
            "config",
            "docs-rs",
            "rail",
            "all-features",
            "test-all-features",
            "check-all-features",
            "build-all-features",
            "no-dev-deps",
            "component",
            "cinstall",
            "cbuild",
            "ctest",
        ],
    ),
    (
        "cross",
        &[
            "build", "check", "clippy", "test", "run", "bench", "rustc", "doc",
        ],
    ),
    ("wasm-pack", &["build", "test"]),
    ("maturin", &["build", "develop", "sdist"]),
    (
        "docker",
        &[
            "build", "buildx", "compose", "context", "cp", "create", "exec", "history", "image",
            "images", "info", "inspect", "load", "logs", "manifest", "network", "port", "ps",
            "pull", "run", "save", "start", "tag", "version", "volume", "wait",
        ],
    ),
    (
        "docker buildx",
        &["build", "bake", "inspect", "ls", "version", "create", "use"],
    ),
    (
        "docker compose",
        &[
            "build", "config", "convert", "create", "events", "exec", "images", "logs", "ls",
            "port", "ps", "pull", "run", "start", "top", "up", "version", "wait",
        ],
    ),
    (
        "docker image",
        &[
            "build", "history", "inspect", "ls", "pull", "save", "load", "tag",
        ],
    ),
    ("docker context", &["ls", "show", "inspect"]),
    ("docker manifest", &["inspect"]),
    ("docker network", &["create", "ls", "inspect", "connect"]),
    ("docker volume", &["create", "ls", "inspect"]),
    (
        "docker-compose",
        &[
            "build", "config", "create", "events", "exec", "images", "logs", "port", "ps", "pull",
            "run", "start", "top", "up", "version",
        ],
    ),
    (
        "npm",
        &[
            "audit",
            "bin",
            "cache",
            "ci",
            "clean-install",
            "explain",
            "dedupe",
            "explore",
            "fund",
            "help",
            "i",
            "install",
            "install-ci-test",
            "install-test",
            "it",
            "cit",
            "list",
            "ls",
            "ll",
            "outdated",
            "pack",
            "ping",
            "prefix",
            "query",
            "rb",
            "rebuild",
            "restart",
            "root",
            "run",
            "run-script",
            "sbom",
            "search",
            "start",
            "stop",
            "t",
            "test",
            "view",
            "why",
            "exec",
            "x",
        ],
    ),
    (
        "pnpm",
        &[
            "approve-builds",
            "audit",
            "dedupe",
            "bin",
            "fetch",
            "help",
            "i",
            "install",
            "install-test",
            "it",
            "licenses",
            "list",
            "ls",
            "ll",
            "outdated",
            "pack",
            "rebuild",
            "rb",
            "root",
            "run",
            "run-script",
            "start",
            "store",
            "t",
            "test",
            "why",
            "exec",
            "dlx",
            "recursive",
            "multi",
            "m",
        ],
    ),
    (
        "yarn",
        &[
            "audit",
            "bin",
            "cache",
            "check",
            "dedupe",
            "constraints",
            "exec",
            "dlx",
            "explain",
            "help",
            "info",
            "install",
            "licenses",
            "list",
            "node",
            "npm",
            "outdated",
            "pack",
            "rebuild",
            "run",
            "test",
            "versions",
            "why",
            "workspace",
            "workspaces",
        ],
    ),
    (
        "bun",
        &[
            "build", "i", "install", "outdated", "pm", "run", "test", "x",
        ],
    ),
    (
        "deno",
        &[
            "bench", "cache", "check", "compile", "coverage", "doc", "fmt", "info", "install",
            "lint", "publish", "run", "test", "types",
        ],
    ),
    (
        "go",
        &[
            "build", "doc", "env", "help", "list", "mod", "run", "test", "tool", "version", "vet",
        ],
    ),
    ("go mod", &["download", "graph", "tidy", "verify", "why"]),
    (
        "dotnet",
        &[
            "build", "list", "msbuild", "pack", "publish", "restore", "run", "test", "tool",
            "vstest", "format", "clean", "workload",
        ],
    ),
    ("dotnet tool", &["restore", "run", "list"]),
    ("dotnet workload", &["list"]),
    (
        "flutter",
        &[
            "analyze", "assemble", "build", "clean", "doctor", "gen-l10n", "pub", "test",
            "precache", "devices",
        ],
    ),
    (
        "dart",
        &[
            "analyze", "compile", "doc", "format", "info", "pub", "run", "test",
        ],
    ),
    (
        "mix",
        &[
            "assets.build",
            "compile",
            "coveralls",
            "credo",
            "deps.audit",
            "deps.compile",
            "deps.get",
            "deps.unlock",
            "dialyzer",
            "do",
            "docs",
            "escript.build",
            "format",
            "help",
            "hex.audit",
            "hex.build",
            "local.hex",
            "local.rebar",
            "run",
            "sobelow",
            "test",
            "xref",
            "loadconfig",
        ],
    ),
    (
        "composer",
        &[
            "audit",
            "check-platform-reqs",
            "diagnose",
            "dump-autoload",
            "dumpautoload",
            "install",
            "i",
            "licenses",
            "outdated",
            "show",
            "u",
            "update",
            "upgrade",
            "validate",
            "run",
            "run-script",
            "exec",
            "u",
            "update",
            "upgrade",
        ],
    ),
    (
        "bundle",
        &[
            "audit", "check", "exec", "help", "info", "install", "list", "outdated", "platform",
            "show",
        ],
    ),
    (
        "gem",
        &[
            "build",
            "check",
            "contents",
            "dependency",
            "env",
            "help",
            "info",
            "list",
            "specification",
            "which",
        ],
    ),
    (
        "poetry",
        &[
            "build", "check", "env", "install", "lock", "run", "show", "sync", "about",
        ],
    ),
    (
        "pdm",
        &[
            "build", "info", "install", "list", "lock", "run", "sync", "venv", "use",
        ],
    ),
    (
        "hatch",
        &[
            "build", "dep", "env", "fmt", "project", "run", "status", "test", "version",
        ],
    ),
    (
        "rye",
        &[
            "build", "fmt", "lint", "list", "run", "show", "sync", "test",
        ],
    ),
    ("flit", &["build", "install"]),
    (
        "pipenv",
        &[
            "check",
            "graph",
            "install",
            "run",
            "sync",
            "verify",
            "requirements",
        ],
    ),
    (
        "uv",
        &[
            "audit", "build", "export", "lock", "pip", "run", "sync", "tree", "venv", "version",
            "tool", "python", "format",
        ],
    ),
    ("uv tool", &["run", "list", "dir"]),
    ("uv python", &["find", "list", "dir"]),
    (
        "uv pip",
        &[
            "install", "sync", "compile", "list", "show", "check", "tree", "freeze",
        ],
    ),
    (
        "pip",
        &[
            "cache", "check", "debug", "download", "freeze", "help", "install", "list", "show",
            "wheel", "index", "inspect", "hash",
        ],
    ),
    ("conda", &["info", "list", "run", "env"]),
    ("conda env", &["list"]),
    (
        "terraform",
        &[
            "fmt",
            "get",
            "graph",
            "init",
            "output",
            "plan",
            "providers",
            "show",
            "test",
            "validate",
            "version",
        ],
    ),
    ("srb", &["tc", "typecheck"]),
    ("steep", &["check", "stats", "validate", "version"]),
    ("tapioca", &["check-shims"]),
    ("yard", &["doc", "list", "stats"]),
    (
        "helm",
        &[
            "dependency",
            "dep",
            "env",
            "help",
            "lint",
            "package",
            "show",
            "template",
            "unittest",
            "version",
            "verify",
        ],
    ),
    ("kustomize", &["build", "version"]),
    ("packer", &["fmt", "validate", "version", "inspect"]),
    (
        "bazel",
        &[
            "analyze-profile",
            "aquery",
            "build",
            "coverage",
            "cquery",
            "help",
            "info",
            "query",
            "test",
            "version",
        ],
    ),
    ("buck2", &["build", "cquery", "query", "targets", "test"]),
    (
        "nix",
        &[
            "build",
            "eval",
            "flake",
            "fmt",
            "log",
            "path-info",
            "search",
            "show-config",
        ],
    ),
    ("nix flake", &["check", "metadata", "show"]),
    ("nix-build", &[]),
    (
        "buf",
        &["breaking", "build", "config", "format", "lint", "ls-files"],
    ),
    (
        "artisan",
        &[
            "about",
            "config:show",
            "env",
            "help",
            "inspire",
            "list",
            "route:list",
            "test",
            "view:cache",
            "view:clear",
            "dusk",
        ],
    ),
    (
        "console",
        &[
            "about",
            "debug:container",
            "debug:router",
            "lint:container",
            "lint:twig",
            "lint:xliff",
            "lint:yaml",
            "list",
            "doctrine:schema:validate",
        ],
    ),
    (
        "manage.py",
        &[
            "check",
            "collectstatic",
            "compilemessages",
            "diffsettings",
            "help",
            "makemigrations",
            "showmigrations",
            "spectacular",
            "test",
            "validate_templates",
            "version",
        ],
    ),
    (
        "setup.py",
        &[
            "bdist",
            "bdist_wheel",
            "build",
            "build_ext",
            "check",
            "sdist",
            "test",
        ],
    ),
    (
        "rails",
        &[
            "about",
            "assets:precompile",
            "initializers",
            "middleware",
            "routes",
            "rubocop",
            "stats",
            "test",
            "test:all",
            "test:system",
            "zeitwerk:check",
        ],
    ),
    (
        "swift",
        &["build", "format", "package", "run", "sdk", "test"],
    ),
    (
        "swift package",
        &[
            "describe",
            "dump-package",
            "resolve",
            "show-dependencies",
            "generate-documentation",
        ],
    ),
    (
        "zig",
        &[
            "ast-check",
            "build",
            "build-exe",
            "build-lib",
            "build-obj",
            "c++",
            "cc",
            "env",
            "fmt",
            "run",
            "test",
            "version",
        ],
    ),
    (
        "cabal",
        &[
            "bench",
            "build",
            "check",
            "configure",
            "haddock",
            "outdated",
            "run",
            "sdist",
            "test",
            "update",
            "freeze",
            "exec",
            "list-bin",
        ],
    ),
    (
        "stack",
        &[
            "bench", "build", "exec", "haddock", "path", "runghc", "sdist", "setup", "test",
        ],
    ),
    ("opam", &["exec", "install", "lint", "list", "show", "var"]),
    (
        "dune",
        &[
            "build", "describe", "exec", "fmt", "install", "runtest", "test",
        ],
    ),
    (
        "lein",
        &[
            "check",
            "compile",
            "deps",
            "eastwood",
            "jar",
            "javac",
            "kibit",
            "run",
            "test",
            "uberjar",
            "with-profile",
            "classpath",
            "version",
        ],
    ),
    (
        "nimble",
        &["build", "check", "test", "tasks", "c", "develop", "install"],
    ),
    ("crystal", &["build", "docs", "env", "spec", "tool"]),
    ("shards", &["build", "check", "install", "list"]),
    (
        "ng",
        &["analytics", "build", "e2e", "lint", "test", "version"],
    ),
    ("storybook", &["build"]),
    ("changeset", &["status"]),
    (
        "lerna",
        &[
            "changed",
            "diff",
            "exec",
            "info",
            "list",
            "ls",
            "run",
            "bootstrap",
        ],
    ),
    (
        "nx",
        &[
            "affected",
            "format:check",
            "graph",
            "lint",
            "report",
            "run",
            "run-many",
            "show",
            "sync:check",
            "test",
            "build",
            "print-affected",
        ],
    ),
    (
        "turbo",
        &[
            "build",
            "check",
            "lint",
            "ls",
            "query",
            "run",
            "test",
            "typecheck",
            "check-types",
            "prune",
            "boundaries",
        ],
    ),
    ("moon", &["check", "ci", "query", "run"]),
    ("prisma", &["format", "generate", "validate", "version"]),
    ("drizzle-kit", &["check", "generate"]),
    ("sqlx", &["prepare"]),
    ("graphql-codegen", &[]),
    ("dprint", &["check", "output-file-paths"]),
    ("ggshield", &["secret"]),
    ("expo", &["config", "export", "lint", "prebuild", "start"]),
    ("trunk", &["build", "check"]),
    ("mdbook", &["build", "test"]),
    ("zola", &["build", "check"]),
    ("hugo", &["build", "version", "config", "list", "mod"]),
    ("jekyll", &["build", "doctor"]),
    ("git-cliff", &[]),
    ("wasm-bindgen", &[]),
    ("wasm-opt", &[]),
    ("wasmtime", &["run"]),
    ("vsce", &["ls", "package"]),
    ("pre-commit", &["validate-config", "validate-manifest"]),
];

const SAME: &[(&str, &str)] = &[
    ("pip3", "pip"),
    ("podman", "docker"),
    ("podman-compose", "docker-compose"),
    ("bunx", "npx"),
    ("tofu", "terraform"),
    ("bazelisk", "bazel"),
    ("nodejs", "node"),
    ("changesets", "changeset"),
    ("mamba", "conda"),
    ("micromamba", "conda"),
];

const TAKE_A_VALUE: &[&str] = &[
    "-C",
    "-p",
    "-f",
    "-H",
    "-c",
    "--context",
    "--project-name",
    "--file",
    "--profile",
    "--project-directory",
    "--directory",
    "--project",
    "--cwd",
    "--prefix",
    "--dir",
    "--filter",
    "--workspace",
    "-w",
    "-F",
    "--scope",
    "--chdir",
    "--color",
    "--config",
    "--manifest-path",
    "--env-file",
    "--log-level",
    "--loglevel",
    "-Z",
];

fn verbs<'a>(name: &str, rest: &'a [String]) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut words = rest.iter().map(String::as_str);
    while let Some(word) = words.next() {
        if name == "cargo" && word.starts_with('+') {
            continue;
        }
        if TAKE_A_VALUE.contains(&word) {
            _ = words.next();
        } else if !word.starts_with('-') {
            found.push(word);
        } else if word == "--" {
            break;
        }
    }
    found
}

fn tokens(word: &str) -> Vec<String> {
    let mut found = vec![String::new()];
    let mut was_lower = false;
    for c in word.chars() {
        if !c.is_ascii_alphanumeric() || c.is_ascii_uppercase() && was_lower {
            found.push(String::new());
        }
        if c.is_ascii_alphanumeric()
            && let Some(last) = found.last_mut()
        {
            last.push(c.to_ascii_lowercase());
        }
        was_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
    }
    found.retain(|token| !token.is_empty());
    found
}

const CHANGE: &[&str] = &[
    "apply",
    "bump",
    "close",
    "commit",
    "cut",
    "deploy",
    "deployment",
    "drop",
    "fix",
    "flash",
    "install",
    "jib",
    "login",
    "migrate",
    "promote",
    "publish",
    "push",
    "reset",
    "seed",
    "set",
    "ship",
    "sonatype",
    "tag",
    "uninstall",
    "update",
    "upgrade",
    "upload",
    "write",
];

fn changes(word: &str) -> bool {
    let tokens = tokens(word);
    tokens.first().is_some_and(|token| token == "release")
        || tokens.iter().any(|token| CHANGE.contains(&token.as_str()))
}

const GOALS: &[&str] = &[
    "aggregate",
    "analyze",
    "analyze-only",
    "check",
    "check-format",
    "compile",
    "copy",
    "copy-dependencies",
    "describe",
    "display-dependency-updates",
    "display-plugin-updates",
    "effective-pom",
    "enforce",
    "evaluate",
    "go-offline",
    "help",
    "integration-test",
    "jar",
    "javadoc",
    "list",
    "prepare-agent",
    "properties",
    "report",
    "resolve",
    "resolve-plugins",
    "spotbugs",
    "test",
    "test-compile",
    "testCompile",
    "tree",
    "validate",
    "verify",
    "wrapper",
];

fn rewrites(word: &str) -> bool {
    const REWRITE: &[&str] = &[
        "autocorrect",
        "baseline",
        "dump",
        "fmt",
        "format",
        "scalafix",
        "scalafmt",
        "snapshots",
    ];
    let tokens = tokens(word);
    let has = |wanted: &[&str]| tokens.iter().any(|token| wanted.contains(&token.as_str()));
    has(REWRITE) && !has(&["check", "lint", "test", "verify"])
}

const INSTALL_LESS: &[&str] = &["--install-only", "--no-install", "--skip-pkg-install"];

fn runs_known_goals(name: &str, words: &[&str]) -> Option<String> {
    let has_a_prefix = words.iter().any(|word| word.starts_with("--prefix"));
    let is_fine = |word: &&str| match name {
        "cmake" if *word == "--install" => has_a_prefix,
        "mvn" => word
            .rsplit_once(':')
            .is_none_or(|(_, goal)| GOALS.contains(&goal)),
        "cmake" | "ninja" | "meson" => !matches!(
            *word,
            "--install" | "install" | "uninstall" | "deploy" | "upload" | "flash" | "publish"
        ),
        "tox" | "nox" if INSTALL_LESS.contains(word) => true,
        "tox" | "nox" => {
            !rewrites(word)
                && !tokens(word)
                    .iter()
                    .any(|token| CHANGE.contains(&token.as_str()) || token == "release")
        }
        "gradle" if word.starts_with("flyway") || word.contains(":flyway") => {
            word.ends_with("Info") || word.ends_with("Validate")
        }
        "gradle" | "sbt" => !changes(word) && !rewrites(word),
        _ => !changes(word),
    };
    words
        .iter()
        .find(|word| !is_fine(word))
        .map(|word| (*word).to_owned())
}

pub(super) fn judge(name: &str, rest: &[String], allowed: &[String]) -> Judgement {
    let given = verbs(name, rest);
    let known = SAME
        .iter()
        .find(|(other, _)| *other == name)
        .map_or(name, |(_, known)| known);
    let is_allowed = |label: &str| allowed.iter().any(|allowed| allowed == label);
    if is_allowed(name) {
        return Judgement::Local;
    }
    let unknown = |label: String| {
        if is_allowed(&label) {
            Judgement::Local
        } else {
            Judgement::Unknown(label)
        }
    };
    if matches!(known, "nx" | "turbo" | "moon" | "lerna")
        && let Some(word) = given.iter().find(|word| changes(word))
    {
        return unknown(format!("{name} {word}"));
    }
    let runner = match known {
        "gradlew" => "gradle",
        "mvnw" => "mvn",
        other => other,
    };
    if matches!(
        runner,
        "gradle" | "mvn" | "tox" | "nox" | "ant" | "sbt" | "rake" | "ninja" | "cmake" | "meson"
    ) {
        let all: Vec<&str> = if matches!(runner, "tox" | "nox" | "cmake" | "ninja") {
            rest.iter().map(String::as_str).collect()
        } else {
            given
        };
        return runs_known_goals(runner, &all)
            .map_or(Judgement::Local, |word| unknown(format!("{name} {word}")));
    }
    let mut label = name.to_owned();
    let mut words = given.iter();
    let Some(mut allowed_verbs) = VERBS
        .iter()
        .find(|(program, _)| *program == known)
        .map(|(_, verbs)| *verbs)
    else {
        return if LOCAL.contains(&known) {
            Judgement::Local
        } else {
            unknown(name.to_owned())
        };
    };
    loop {
        let Some(verb) = words.next() else {
            return Judgement::Local;
        };
        if allowed_verbs.is_empty() {
            return Judgement::Local;
        }
        if !allowed_verbs.contains(verb) {
            return unknown(format!("{label} {verb}"));
        }
        label = format!("{label} {verb}");
        let next = VERBS.iter().find(|(program, _)| *program == label);
        let Some((_, verbs)) = next else {
            return Judgement::Local;
        };
        allowed_verbs = verbs;
    }
}

pub(super) const CHECKING: &[&str] = &[
    "--check",
    "--check-only",
    "--check-formatted",
    "--diff",
    "--dry-run",
    "--dryrun",
    "--lint",
    "--list-different",
    "--set-exit-if-changed=none",
    "--test",
    "--verify",
    "--verify-no-changes",
    "--version",
    "-check",
    "-d",
    "-n",
    "-c",
    "-l",
    "--help",
    "--exit-code",
    "--error-exitcode",
    "--output=none",
    "--fail",
];

const WRITE_UNLESS_TOLD: &[(&str, &str)] = &[
    ("alejandra", ""),
    ("black", ""),
    ("buf", "format"),
    ("cargo", "fmt"),
    ("cargo", "sort"),
    ("cargo", "rdme"),
    ("cargo", "readme"),
    ("cargo", "license-fmt"),
    ("dart", "format"),
    ("deno", "fmt"),
    ("dotnet", "format"),
    ("dune", "fmt"),
    ("golangci-lint", "fmt"),
    ("hatch", "fmt"),
    ("isort", ""),
    ("ktfmt", ""),
    ("mix", "format"),
    ("nix", "fmt"),
    ("nixfmt", ""),
    ("oxfmt", ""),
    ("packer", "fmt"),
    ("php-cs-fixer", "fix"),
    ("pint", ""),
    ("pip-compile", ""),
    ("prisma", "format"),
    ("pyupgrade", ""),
    ("rasp", "fmt"),
    ("rector", ""),
    ("ruff", "format"),
    ("rustfmt", ""),
    ("rye", "fmt"),
    ("scalafmt", ""),
    ("stylua", ""),
    ("swiftformat", ""),
    ("manage.py", "makemigrations"),
    ("taplo", "fmt"),
    ("taplo", "format"),
    ("terraform", "fmt"),
    ("tofu", "fmt"),
    ("uv", "format"),
    ("vp", "fmt"),
    ("zig", "fmt"),
];

const WRITE_WHEN_TOLD: &[(&str, &[&str])] = &[
    ("addlicense", &[]),
    ("autoflake", &["-i"]),
    ("autopep8", &["-i"]),
    ("buf", &["-w"]),
    ("clang-format", &["-i"]),
    (
        "clang-tidy",
        &["-fix", "-fix-errors", "--fix-errors", "--fix-notes"],
    ),
    ("codespell", &["-w", "--write-changes"]),
    ("djlint", &["--reformat"]),
    ("erb_lint", &["-a"]),
    ("erblint", &["-a"]),
    ("cargo", &["--accept"]),
    ("swift", &["-i"]),
    ("swift-format", &["-i"]),
    ("gofmt", &["-w"]),
    ("gofumpt", &["-w"]),
    ("goimports", &["-w"]),
    ("jest", &["-u"]),
    ("ktlint", &["-F", "--format"]),
    ("misspell", &["-w"]),
    ("ormolu", &["-i"]),
    ("oxlint", &["--fix-suggestions", "--fix-dangerously"]),
    ("prettier", &["-w"]),
    ("rubocop", &["-a", "-A", "-x"]),
    ("shfmt", &["-w"]),
    ("srb", &["-a", "--autocorrect"]),
    ("standardrb", &["--fix-unsafely"]),
    ("steep", &["--save-expectations"]),
    ("typos", &["-w"]),
    ("vitest", &["-u", "--update"]),
    ("yapf", &["-i"]),
    ("yq", &["-i", "--inplace"]),
];

const WRITE_ANYWHERE: &[&str] = &[
    "--allow-remote-publish",
    "--apply",
    "--apply-unsafe",
    "--auto-correct",
    "--auto-correct-all",
    "--autocorrect",
    "--autocorrect-all",
    "--autofix",
    "--fix",
    "--fixit",
    "--in-place",
    "--inplace",
    "--snapshot-update",
    "--unsafe-fixes",
    "--update-goldens",
    "--update-snapshot",
    "--update-snapshots",
    "--updateSnapshot",
    "--write",
    "--write-changes",
];

const EDIT: &[(&str, &[&str])] = &[
    (
        "bun",
        &["add", "remove", "update", "upgrade", "patch", "init"],
    ),
    (
        "bundle",
        &["add", "lock", "remove", "update", "clean", "init"],
    ),
    (
        "cargo",
        &[
            "add",
            "fix",
            "generate-lockfile",
            "init",
            "new",
            "remove",
            "rm",
            "set-version",
            "update",
            "upgrade",
            "workspaces",
            "vendor",
        ],
    ),
    (
        "composer",
        &[
            "bump",
            "normalize",
            "remove",
            "require",
            "u",
            "update",
            "upgrade",
        ],
    ),
    ("dart", &["fix"]),
    ("dotnet", &["add", "new", "remove", "sln"]),
    ("go", &["fix", "fmt", "generate", "get", "work"]),
    (
        "npm",
        &[
            "add",
            "dedupe",
            "init",
            "pkg",
            "prune",
            "remove",
            "rm",
            "shrinkwrap",
            "un",
            "uninstall",
            "up",
            "update",
            "upgrade",
        ],
    ),
    ("pdm", &["add", "remove", "update"]),
    (
        "pnpm",
        &[
            "add",
            "dedupe",
            "import",
            "init",
            "patch",
            "prune",
            "remove",
            "rm",
            "un",
            "uninstall",
            "up",
            "update",
            "upgrade",
            "pkg",
        ],
    ),
    ("poetry", &["add", "remove", "self", "update"]),
    ("uv", &["add", "init", "remove"]),
    (
        "yarn",
        &[
            "add",
            "dedupe",
            "import",
            "init",
            "patch",
            "plugin",
            "prune",
            "remove",
            "set",
            "up",
            "upgrade",
            "upgrade-interactive",
            "autoclean",
        ],
    ),
];

const ADD_WHAT_THEY_ARE_GIVEN: &[&str] = &["npm", "pnpm", "bun", "pipenv"];
const LOCK: &[&str] = &["poetry", "uv", "pdm"];

pub(super) const UV_VALUES: &[&str] = &[
    "--from",
    "--upgrade-package",
    "-P",
    "--resolution",
    "--prerelease",
    "--exclude-newer",
    "--fork-strategy",
    "--python",
    "-p",
    "--with",
    "--with-editable",
    "--with-requirements",
    "--extra",
    "--no-extra",
    "--group",
    "--no-group",
    "--only-group",
    "--package",
    "--directory",
    "--project",
    "--env-file",
    "--index",
    "--default-index",
    "--index-url",
    "-i",
    "--extra-index-url",
    "--index-strategy",
    "--find-links",
    "-f",
    "--link-mode",
    "--python-platform",
    "--config-setting",
    "-C",
    "--config-file",
    "--cache-dir",
    "--color",
    "--refresh-package",
    "--reinstall-package",
    "--no-binary-package",
    "--no-build-package",
];

pub(super) fn locks_anew<'a>(
    rest: &'a [String],
    set_to: impl Fn(&str) -> Option<&'a str>,
) -> Option<String> {
    const CAUSES: &[(&str, &str)] = &[
        ("--upgrade", ""),
        ("-U", ""),
        ("--upgrade-package", ""),
        ("-P", ""),
        ("--resolution", "UV_RESOLUTION"),
        ("--prerelease", "UV_PRERELEASE"),
        ("--exclude-newer", "UV_EXCLUDE_NEWER"),
        ("--fork-strategy", "UV_FORK_STRATEGY"),
    ];
    const USUAL: &[&str] = &["highest", "if-necessary-or-explicit", "requires-python"];
    let mut words = rest.iter().map(String::as_str);
    let mut verb = "";
    let mut flags: Vec<(&str, &str)> = Vec::new();
    while let Some(word) = words.next() {
        if word.starts_with('-') {
            let value = if UV_VALUES.contains(&word) {
                words.next().map(|value| (word, value))
            } else {
                word.split_once('=')
            };
            flags.push(value.unwrap_or((word, "")));
        } else if verb.is_empty() {
            verb = word;
        } else if verb == "run" {
            break;
        }
    }
    if !matches!(verb, "sync" | "run" | "export" | "tree") {
        return None;
    }
    let has = |wanted: &str| flags.iter().any(|(flag, _)| *flag == wanted);
    let keeps = ["--frozen", "--locked", "--no-project"]
        .iter()
        .any(|flag| has(flag))
        || ["UV_FROZEN", "UV_LOCKED"]
            .iter()
            .any(|name| set_to(name).is_some())
        || verb == "run" && (has("--no-sync") || set_to("UV_NO_SYNC").is_some());
    if keeps {
        return None;
    }
    CAUSES.iter().find_map(|(cause, name)| {
        let given = flags.iter().find(|(flag, _)| flag == cause);
        if let Some((_, value)) = given {
            return (!USUAL.contains(value)).then(|| (*cause).to_owned());
        }
        set_to(name)
            .filter(|value| !USUAL.contains(value))
            .map(|_| (*name).to_owned())
    })
}

pub(super) fn edits_sources(name: &str, rest: &[String]) -> bool {
    let is_hidden = rest.iter().any(|word| word.starts_with('$'));
    let has = |flags: &[&str]| {
        rest.iter().any(|word| {
            let (flag, value) = word.split_once('=').unwrap_or((word, ""));
            flags.contains(&word.as_str()) || flags.contains(&flag) && value != "false"
        })
    };
    let given = verbs(name, rest);
    let verb = given.first().copied().unwrap_or_default();
    let is_formatter = WRITE_UNLESS_TOLD
        .iter()
        .any(|(program, wanted)| *program == name && (wanted.is_empty() || *wanted == verb));
    let writes_without_words = matches!(name, "oxfmt" | "pint" | "pip-compile" | "scalafmt");
    if is_formatter && (!rest.is_empty() || writes_without_words) && !has(CHECKING) {
        return true;
    }
    let is_told = WRITE_WHEN_TOLD.iter().any(|(program, flags)| {
        *program == name && (flags.is_empty() && !has(&["-check"]) || has(flags))
    });
    let is_fixed = has(WRITE_ANYWHERE)
        && !has(&["--fix-dry-run", "--dry-run", "--test"])
        && !matches!(name, "mvn" | "mvnw");
    let relocks = name == "yarn" && rest.iter().any(|word| word.contains("update-lockfile"))
        || matches!(name, "yarn" | "pnpm")
            && has(&[
                "--no-immutable",
                "--no-frozen-lockfile",
                "--immutable=false",
                "--frozen-lockfile=false",
                "--fix-lockfile",
            ]);
    let edits = EDIT
        .iter()
        .any(|(program, verbs)| *program == name && verbs.contains(&verb))
        && !(verb == "dedupe" && has(&["--check", "-c"]));
    let adds = ADD_WHAT_THEY_ARE_GIVEN.contains(&name)
        && matches!(verb, "install" | "i")
        && given.len() > 1
        && !has(&["--no-save", "-g", "--global"]);
    let locks =
        LOCK.contains(&name) && verb == "lock" && !has(&["--check", "--locked", "--frozen"]);
    let fixes = matches!(name, "npm" | "pnpm") && verb == "audit" && (given.contains(&"fix"));
    let accepts = name == "cargo" && verb == "insta" && !has(CHECKING) && {
        let how = given.get(1).copied().unwrap_or_default();
        !matches!(how, "test" | "pending-snapshots" | "show")
    } || name == "cargo"
        && verb == "hakari"
        && !matches!(given.get(1), None | Some(&("verify" | "explain")))
        && !has(&["--diff", "--dry-run"]);
    let unlocks = name == "mix" && verb == "deps.unlock" && !has(&["--check-unused"])
        || matches!(name, "terraform" | "tofu") && given.contains(&"lock")
        || name == "uv" && verb == "version" && has(&["--bump"]);
    let tidies = name == "go"
        && verb == "mod"
        && !has(&["-diff"])
        && given
            .get(1)
            .is_some_and(|word| matches!(*word, "tidy" | "vendor" | "edit" | "init"));
    let may_fix = is_hidden && is_formatter;
    is_told
        || accepts
        || unlocks
        || is_fixed
        || edits
        || adds
        || locks
        || fixes
        || tidies
        || may_fix
        || relocks
}

const RUN_OTHERS: &[(&str, &[&str])] = &[
    ("bun", &["x"]),
    ("bundle", &["exec"]),
    ("cabal", &["exec"]),
    ("composer", &["exec"]),
    ("conda", &["run"]),
    ("dune", &["exec"]),
    ("hatch", &["run"]),
    ("lerna", &["exec"]),
    ("npm", &["exec", "x"]),
    ("opam", &["exec"]),
    ("pdm", &["run"]),
    ("pipenv", &["run"]),
    ("pnpm", &["dlx", "exec"]),
    ("poetry", &["run"]),
    ("rye", &["run"]),
    ("stack", &["exec"]),
    ("uv", &["run"]),
    ("yarn", &["dlx", "exec"]),
];

pub(super) fn wrapped<'a>(name: &str, rest: &'a [String]) -> Option<&'a [String]> {
    let rest = match rest {
        [tool, after @ ..] if name == "uv" && tool == "tool" => after,
        _ => rest,
    };
    let (_, verbs) = RUN_OTHERS.iter().find(|(program, _)| *program == name)?;
    let at = rest
        .iter()
        .position(|word| verbs.contains(&word.as_str()))?;
    let is_first = rest
        .iter()
        .take(at)
        .all(|word| word.starts_with('-') || word.starts_with('.') || word.contains('/'));
    let mut inner = rest.get(at + 1..).filter(|_| is_first)?;
    while let Some((first, after)) = inner.split_first() {
        if !first.starts_with('-') {
            break;
        }
        let takes_a_value = TAKE_A_VALUE.contains(&first.as_str());
        inner = after.get(usize::from(takes_a_value)..).unwrap_or_default();
    }
    (!inner.is_empty()).then_some(inner)
}

pub(super) fn only_builds_a_release(rest: &[String]) -> bool {
    const LOCAL: &[&str] = &[
        "--help",
        "--snapshot",
        "--version",
        "-h",
        "-v",
        "build",
        "check",
        "completion",
        "healthcheck",
        "help",
        "init",
        "jsonschema",
        "man",
    ];
    rest.iter().any(|word| LOCAL.contains(&word.as_str()))
}

pub(super) fn changes_a_package(rest: &[String]) -> bool {
    let given = verbs("yarn", rest);
    given.first() == Some(&"npm")
        && !matches!(given.get(1), None | Some(&("audit" | "info" | "whoami")))
}

pub(super) fn is_known(name: &str) -> bool {
    LOCAL.contains(&name) || VERBS.iter().any(|(program, _)| *program == name)
}

pub(super) fn has_verb(name: &str, verb: &str) -> bool {
    VERBS
        .iter()
        .any(|(program, verbs)| *program == name && verbs.contains(&verb))
}

pub(super) fn only_looks_at_versions(name: &str, rest: &[String]) -> bool {
    const MANAGERS: &[&str] = &[
        "rustup", "nvm", "fnm", "pyenv", "rbenv", "asdf", "mise", "sdk", "volta",
    ];
    const LOOKS: &[&str] = &[
        "current", "help", "list", "ls", "version", "versions", "where", "which",
    ];
    if !MANAGERS.contains(&name) {
        return false;
    }
    let words: Vec<&str> = rest
        .iter()
        .map(String::as_str)
        .filter(|word| !word.starts_with('-'))
        .collect();
    match words.as_slice() {
        [] => {
            matches!(rest, [flag] if matches!(flag.as_str(), "-V" | "-v" | "--version" | "--help"))
        }
        ["default"] | ["toolchain" | "target" | "component", "list", ..] => name == "rustup",
        [first, ..] => LOOKS.contains(first),
    }
}

pub(super) const SHIMS: &[&str] = &[
    "artisan",
    "brakeman",
    "bundle",
    "console",
    "gradlew",
    "manage.py",
    "mvnw",
    "rails",
    "rake",
    "rspec",
    "rubocop",
    "setup.py",
];

pub(super) fn is_installed(path: &str) -> bool {
    path.split('/').any(|part| {
        matches!(
            part,
            "node_modules" | "vendor" | ".venv" | "venv" | "env" | ".tox"
        )
    }) || SHIMS.contains(&program(path))
}

#[cfg(test)]
mod tests {
    use super::{Judgement, edits_sources, judge};

    fn split(command: &str) -> (String, Vec<String>) {
        let mut words = command.split_whitespace().map(str::to_owned);
        (words.next().unwrap(), words.collect())
    }

    #[test]
    fn only_known_commands_are_local() {
        for (command, unknown) in [
            ("cargo +nightly test --all", None),
            ("cargo --locked build", None),
            ("cargo frobnicate", Some("cargo frobnicate")),
            ("frobnicate", Some("frobnicate")),
            ("docker compose -f x.yml up -d", None),
            ("docker compose cp a b", Some("docker compose cp")),
            (
                "docker buildx imagetools create",
                Some("docker buildx imagetools"),
            ),
            ("pip3 install x", None),
            ("gradlew test assembleRelease", None),
            (
                "gradlew :lib:publishToSonatype",
                Some("gradlew :lib:publishToSonatype"),
            ),
            ("gradle jib", Some("gradle jib")),
            ("mvn -B verify", None),
            ("mvn spotless:apply", Some("mvn spotless:apply")),
            ("mvn checkstyle:check", None),
            ("tox -e py312", None),
            ("tox -e release", Some("tox release")),
            ("tox run --skip-pkg-install -e py", None),
            ("tox -e install", Some("tox install")),
            (
                "cmake --build build --target install",
                Some("cmake install"),
            ),
            ("uv python install", Some("uv python install")),
        ] {
            let (name, rest) = split(command);
            let wanted = unknown.map_or(Judgement::Local, |label| {
                Judgement::Unknown(label.to_owned())
            });
            assert_eq!(judge(&name, &rest, &[]), wanted, "{command}");
        }
        let (name, rest) = split("cargo frobnicate --all");
        let allowed = ["cargo frobnicate".to_owned()];
        assert_eq!(judge(&name, &rest, &allowed), Judgement::Local, "allowed");
    }

    #[test]
    fn commands_that_edit_sources_are_told_from_checks() {
        for command in [
            "cargo +nightly fmt",
            "cargo +nightly clippy --fix",
            "eslint --fix .",
            "prettier --write .",
            "prettier -w .",
            "black .",
            "ruff format",
            "npm install left-pad",
            "npm audit fix",
            "uv lock",
            "go mod tidy",
            "go generate ./...",
            "mix format",
            "deno fmt",
            "zig fmt .",
            "jest -u",
            "yq -i .a x.yml",
            "composer update --prefer-lowest",
            "ruff format $FLAGS",
        ] {
            let (name, rest) = split(command);
            assert!(edits_sources(&name, &rest), "{command}");
        }
        for command in [
            "cargo fmt --all -- --check",
            "cargo +nightly fmt --check",
            "eslint --fix-dry-run .",
            "eslint --fix=false .",
            "black --check .",
            "npm install",
            "npm install --prefix web",
            "npm ci",
            "uv lock --check",
            "terraform fmt -check",
            "mix format --check-formatted",
            "dart format --output=none .",
            "jest",
        ] {
            let (name, rest) = split(command);
            assert!(!edits_sources(&name, &rest), "{command}");
        }
    }
}
