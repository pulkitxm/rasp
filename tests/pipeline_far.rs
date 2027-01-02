use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

type File = (&'static str, &'static str);

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    root: &'static str,
    at: &'static str,
    config: &'static str,
    files: &'static [File],
    links: &'static [File],
    changes: &'static [&'static str],
    keeps: &'static [&'static str],
}

const APP: Case = Case {
    name: "",
    root: "",
    at: "app",
    config: "",
    files: &[],
    links: &[],
    changes: &[],
    keeps: &[],
};

const IN_A: Case = Case {
    at: "packages/a",
    ..APP
};

const AS_A: Case = Case {
    at: "packages/a",
    config: "[tasks.test]\nrun = \"git --version\"\ncache = true\nworkspaces = [\"a\"]\n",
    ..APP
};

const OTHER: &str = "other/a.txt";

macro_rules! swift {
    ($before:literal, $needs:literal) => {
        concat!(
            "// swift-tools-version: 5.9\nimport PackageDescription\n\n",
            $before,
            "\nlet package = Package(\n    name: \"Package\",\n    dependencies: [\n        ",
            $needs,
            "\n    ],\n    targets: [.target(name: \"Package\")]\n)\n"
        )
    };
}

const SWIFT_SHARED: File = ("shared/Package.swift", swift!("", ""));
const SWIFT_SOURCE: File = ("shared/Sources/Shared/a.swift", "public let a = 1\n");
const SWIFT_FAR: &[&str] = &[
    "shared/Package.swift",
    "shared/Sources/Shared/a.swift",
    "shared/Sources/Shared/new.swift",
];

const SWIFT: &[Case] = &[
    Case {
        name: "swift: path",
        files: &[
            (
                "app/Package.swift",
                swift!("", r#".package(path: "../shared"),"#),
            ),
            SWIFT_SHARED,
            SWIFT_SOURCE,
        ],
        changes: SWIFT_FAR,
        ..APP
    },
    Case {
        name: "swift: name and path",
        files: &[
            (
                "app/Package.swift",
                swift!("", r#".package(name: "Shared", path: "../shared"),"#),
            ),
            SWIFT_SHARED,
            SWIFT_SOURCE,
        ],
        changes: SWIFT_FAR,
        ..APP
    },
    Case {
        name: "swift: a constant and a text",
        files: &[
            (
                "app/Package.swift",
                swift!(
                    "let root = \"..\"\n",
                    r#".package(path: root + "/shared"),"#
                ),
            ),
            SWIFT_SHARED,
            SWIFT_SOURCE,
        ],
        changes: SWIFT_FAR,
        ..APP
    },
    Case {
        name: "swift: a constant inside a text",
        files: &[
            (
                "app/Package.swift",
                swift!(
                    "let root = \"..\"\n",
                    r#".package(path: "\(root)/shared"),"#
                ),
            ),
            SWIFT_SHARED,
            SWIFT_SOURCE,
        ],
        changes: SWIFT_FAR,
        ..APP
    },
    Case {
        name: "swift: a call over several lines",
        files: &[
            (
                "app/Package.swift",
                swift!(
                    "",
                    ".package(\n            name: \"Shared\",\n            path: \"../shared\"\n        ),"
                ),
            ),
            SWIFT_SHARED,
            SWIFT_SOURCE,
        ],
        changes: SWIFT_FAR,
        ..APP
    },
    Case {
        name: "swift: the folder of the package",
        files: &[
            (
                "app/Package.swift",
                swift!(
                    "",
                    r#".package(path: Context.packageDirectory + "/../shared"),"#
                ),
            ),
            SWIFT_SHARED,
            SWIFT_SOURCE,
        ],
        changes: SWIFT_FAR,
        ..APP
    },
    Case {
        name: "swift: a variable of the environment or a text",
        files: &[
            (
                "app/Package.swift",
                swift!(
                    "import Foundation\n\nlet shared = ProcessInfo.processInfo.environment[\"FAR_SHARED\"] ?? \"../shared\"\n",
                    ".package(path: shared),"
                ),
            ),
            SWIFT_SHARED,
            SWIFT_SOURCE,
        ],
        changes: SWIFT_FAR,
        ..APP
    },
    Case {
        name: "swift: a variable of the context or a text",
        files: &[
            (
                "app/Package.swift",
                swift!(
                    "",
                    r#".package(path: Context.environment["FAR_SHARED"] ?? "../shared"),"#
                ),
            ),
            SWIFT_SHARED,
            SWIFT_SOURCE,
        ],
        changes: SWIFT_FAR,
        ..APP
    },
    Case {
        name: "swift: two steps",
        files: &[
            (
                "app/Package.swift",
                swift!("", r#".package(path: "../shared"),"#),
            ),
            (
                "shared/Package.swift",
                swift!("", r#".package(path: "../base"),"#),
            ),
            SWIFT_SOURCE,
            ("base/Package.swift", swift!("", "")),
            ("base/Sources/Base/a.swift", "public let b = 1\n"),
        ],
        changes: &[
            "shared/Package.swift",
            "shared/Sources/Shared/a.swift",
            "base/Package.swift",
            "base/Sources/Base/a.swift",
        ],
        ..APP
    },
    Case {
        name: "swift: a circle",
        files: &[
            (
                "app/Package.swift",
                swift!("", r#".package(path: "../shared"),"#),
            ),
            (
                "shared/Package.swift",
                swift!("", r#".package(path: "../app"),"#),
            ),
            SWIFT_SOURCE,
        ],
        changes: SWIFT_FAR,
        ..APP
    },
    Case {
        name: "swift: an example of the package above",
        at: "examples",
        files: &[
            (
                "examples/Package.swift",
                swift!("", r#".package(path: ".."),"#),
            ),
            ("Package.swift", swift!("", "")),
            ("Sources/Top/a.swift", "public let a = 1\n"),
            (".gitignore", ".build/\n"),
            (".build/debug/a.o", "made\n"),
        ],
        changes: &["Package.swift", "Sources/Top/a.swift", OTHER],
        keeps: &[".build/debug/a.o"],
        ..APP
    },
    Case {
        name: "swift: a package in a comment",
        files: &[
            (
                "app/Package.swift",
                swift!(
                    "",
                    "// .package(path: \"../shared\"),\n        /* .package(path: \"../base\"), */"
                ),
            ),
            SWIFT_SHARED,
            SWIFT_SOURCE,
            ("base/Package.swift", swift!("", "")),
        ],
        keeps: &[
            "shared/Package.swift",
            "shared/Sources/Shared/a.swift",
            "base/Package.swift",
        ],
        ..APP
    },
];

const PATCH: &str = "diff --git a/index.js b/index.js\n--- a/index.js\n+++ b/index.js\n@@ -1 +1 @@\n-module.exports = 1;\n+module.exports = 2;\n";
const NEEDS_LEFT: File = (
    "packages/a/package.json",
    r#"{"name": "a", "version": "1.0.0", "dependencies": {"left": "1.0.0"}}"#,
);
const BUN: &[File] = &[
    (
        "package.json",
        r#"{"name": "shop", "private": true, "workspaces": ["packages/*"], "patchedDependencies": {"left@1.0.0": "patches/left@1.0.0.patch"}}"#,
    ),
    ("bun.lock", "{\n  \"lockfileVersion\": 1,\n}\n"),
    NEEDS_LEFT,
    ("patches/left@1.0.0.patch", PATCH),
];
const PNPM: &[File] = &[
    (
        "package.json",
        r#"{"name": "shop", "private": true, "pnpm": {"patchedDependencies": {"left@1.0.0": "patches/left@1.0.0.patch"}}}"#,
    ),
    ("pnpm-workspace.yaml", "packages:\n  - packages/*\n"),
    ("pnpm-lock.yaml", "lockfileVersion: '9.0'\n"),
    NEEDS_LEFT,
    ("patches/left@1.0.0.patch", PATCH),
];
const PNPM_WORKSPACE: &[File] = &[
    ("package.json", r#"{"name": "shop", "private": true}"#),
    (
        "pnpm-workspace.yaml",
        "packages:\n  - packages/*\npatchedDependencies:\n  left@1.0.0: patches/left@1.0.0.patch\n",
    ),
    ("pnpm-lock.yaml", "lockfileVersion: '9.0'\n"),
    NEEDS_LEFT,
    ("patches/left@1.0.0.patch", PATCH),
];
const YARN_LOCK: File = ("yarn.lock", "__metadata:\n  version: 8\n");
const YARN_HOME: &[File] = &[
    (
        "package.json",
        r#"{"name": "shop", "private": true, "workspaces": ["packages/*"], "resolutions": {"left@npm:1.0.0": "patch:left@npm%3A1.0.0#~/.yarn/patches/left.patch"}}"#,
    ),
    YARN_LOCK,
    NEEDS_LEFT,
    (".yarn/patches/left.patch", PATCH),
];
const YARN_HERE: &[File] = &[
    (
        "package.json",
        r#"{"name": "shop", "private": true, "workspaces": ["packages/*"], "resolutions": {"left@npm:1.0.0": "patch:left@npm%3A1.0.0#./.yarn/patches/left.patch"}}"#,
    ),
    YARN_LOCK,
    NEEDS_LEFT,
    (".yarn/patches/left.patch", PATCH),
];
const YARN_NEED: &[File] = &[
    (
        "package.json",
        r#"{"name": "shop", "private": true, "workspaces": ["packages/*"]}"#,
    ),
    YARN_LOCK,
    (
        "packages/a/package.json",
        r#"{"name": "a", "dependencies": {"left": "patch:left@npm%3A1.0.0#~/.yarn/patches/left.patch"}}"#,
    ),
    (".yarn/patches/left.patch", PATCH),
];
const PATCH_PACKAGE: &[File] = &[
    (
        "package.json",
        r#"{"name": "shop", "private": true, "workspaces": ["packages/*"], "scripts": {"postinstall": "patch-package"}, "devDependencies": {"patch-package": "8.0.0"}}"#,
    ),
    ("package-lock.json", "{\"lockfileVersion\": 3}\n"),
    NEEDS_LEFT,
    ("patches/left+1.0.0.patch", PATCH),
];
const PATCH_FOLDER: &[File] = &[
    (
        "package.json",
        r#"{"name": "shop", "private": true, "workspaces": ["packages/*"], "scripts": {"postinstall": "patch-package --patch-dir fixes"}, "devDependencies": {"patch-package": "8.0.0"}}"#,
    ),
    ("package-lock.json", "{\"lockfileVersion\": 3}\n"),
    NEEDS_LEFT,
    ("fixes/left+1.0.0.patch", PATCH),
];

const PATCHES: &[Case] = &[
    Case {
        name: "bun patch: workspaces",
        files: BUN,
        changes: &["patches/left@1.0.0.patch"],
        ..AS_A
    },
    Case {
        name: "bun patch: cwd",
        files: BUN,
        changes: &["patches/left@1.0.0.patch"],
        ..IN_A
    },
    Case {
        name: "pnpm patch: workspaces",
        files: PNPM,
        changes: &["patches/left@1.0.0.patch"],
        ..AS_A
    },
    Case {
        name: "pnpm patch: cwd",
        files: PNPM,
        changes: &["patches/left@1.0.0.patch"],
        ..IN_A
    },
    Case {
        name: "pnpm-workspace.yaml patch: workspaces",
        files: PNPM_WORKSPACE,
        changes: &["patches/left@1.0.0.patch"],
        ..AS_A
    },
    Case {
        name: "pnpm-workspace.yaml patch: cwd",
        files: PNPM_WORKSPACE,
        changes: &["patches/left@1.0.0.patch"],
        ..IN_A
    },
    Case {
        name: "yarn patch ~/: workspaces",
        files: YARN_HOME,
        changes: &[".yarn/patches/left.patch"],
        ..AS_A
    },
    Case {
        name: "yarn patch ~/: cwd",
        files: YARN_HOME,
        changes: &[".yarn/patches/left.patch"],
        ..IN_A
    },
    Case {
        name: "yarn patch ./: workspaces",
        files: YARN_HERE,
        changes: &[".yarn/patches/left.patch"],
        ..AS_A
    },
    Case {
        name: "yarn patch ./: cwd",
        files: YARN_HERE,
        changes: &[".yarn/patches/left.patch"],
        ..IN_A
    },
    Case {
        name: "yarn patch as a dependency: cwd",
        files: YARN_NEED,
        changes: &[".yarn/patches/left.patch"],
        ..IN_A
    },
    Case {
        name: "patch-package: workspaces",
        files: PATCH_PACKAGE,
        changes: &["patches/left+1.0.0.patch"],
        ..AS_A
    },
    Case {
        name: "patch-package: cwd",
        files: PATCH_PACKAGE,
        changes: &["patches/left+1.0.0.patch", "patches/new+1.0.0.patch"],
        ..IN_A
    },
    Case {
        name: "patch-package --patch-dir: workspaces",
        files: PATCH_FOLDER,
        changes: &["fixes/left+1.0.0.patch"],
        ..AS_A
    },
    Case {
        name: "patch-package --patch-dir: cwd",
        files: PATCH_FOLDER,
        changes: &["fixes/left+1.0.0.patch"],
        ..IN_A
    },
];

const TWO: File = ("two/package.json", r#"{"name": "two", "version": "1.0.0"}"#);
const TWO_SOURCE: File = ("two/index.js", "module.exports = 2;\n");
const TWO_FAR: &[&str] = &["two/package.json", "two/index.js", "two/new.js"];
const LEFT: File = (
    "left/package.json",
    r#"{"name": "left", "version": "1.0.0"}"#,
);
const LEFT_SOURCE: File = ("left/index.js", "module.exports = 1;\n");
const LEFT_FAR: &[&str] = &["left/package.json", "left/index.js"];

const NPM: &[Case] = &[
    Case {
        name: "npm workspace: cwd",
        files: &[
            (
                "package.json",
                r#"{"name": "shop", "private": true, "workspaces": ["packages/*"]}"#,
            ),
            ("package-lock.json", "{\"lockfileVersion\": 3}\n"),
            (
                "packages/a/package.json",
                r#"{"name": "a", "dependencies": {"b": "*"}}"#,
            ),
            (
                "packages/b/package.json",
                r#"{"name": "b", "version": "1.0.0", "dependencies": {"c": "*"}}"#,
            ),
            ("packages/b/index.js", "module.exports = 1;\n"),
            (
                "packages/c/package.json",
                r#"{"name": "c", "version": "1.0.0"}"#,
            ),
            ("packages/c/index.js", "module.exports = 1;\n"),
            (
                "packages/d/package.json",
                r#"{"name": "d", "version": "1.0.0"}"#,
            ),
            ("packages/d/index.js", "module.exports = 1;\n"),
        ],
        changes: &[
            "packages/b/package.json",
            "packages/b/index.js",
            "packages/b/new.js",
            "packages/c/index.js",
        ],
        keeps: &["packages/d/index.js", "packages/d/package.json"],
        ..IN_A
    },
    Case {
        name: "npm: file:",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "dependencies": {"two": "file:../two"}}"#,
            ),
            TWO,
            TWO_SOURCE,
        ],
        changes: TWO_FAR,
        ..APP
    },
    Case {
        name: "npm: link:",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "devDependencies": {"two": "link:../two"}}"#,
            ),
            TWO,
            TWO_SOURCE,
        ],
        changes: TWO_FAR,
        ..APP
    },
    Case {
        name: "npm: portal:",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "dependencies": {"two": "portal:../two"}}"#,
            ),
            TWO,
            TWO_SOURCE,
        ],
        changes: TWO_FAR,
        ..APP
    },
    Case {
        name: "npm: a plain path",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "dependencies": {"two": "../two"}}"#,
            ),
            TWO,
            TWO_SOURCE,
        ],
        changes: TWO_FAR,
        ..APP
    },
    Case {
        name: "npm: two steps",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "dependencies": {"two": "file:../two"}}"#,
            ),
            (
                "two/package.json",
                r#"{"name": "two", "version": "1.0.0", "dependencies": {"left": "file:../left"}}"#,
            ),
            TWO_SOURCE,
            LEFT,
            LEFT_SOURCE,
        ],
        changes: &["two/index.js", "left/package.json", "left/index.js"],
        ..APP
    },
    Case {
        name: "npm: a circle",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "dependencies": {"two": "file:../two"}}"#,
            ),
            (
                "two/package.json",
                r#"{"name": "two", "version": "1.0.0", "dependencies": {"app": "file:../app"}}"#,
            ),
            TWO_SOURCE,
        ],
        changes: TWO_FAR,
        ..APP
    },
    Case {
        name: "npm: overrides",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "dependencies": {"middle": "1.0.0"}, "overrides": {"left": "file:../left"}}"#,
            ),
            LEFT,
            LEFT_SOURCE,
        ],
        changes: LEFT_FAR,
        ..APP
    },
    Case {
        name: "npm: nested overrides",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "dependencies": {"middle": "1.0.0"}, "overrides": {"middle": {"left": "file:../left"}}}"#,
            ),
            LEFT,
            LEFT_SOURCE,
        ],
        changes: LEFT_FAR,
        ..APP
    },
    Case {
        name: "pnpm: overrides",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "dependencies": {"middle": "1.0.0"}, "pnpm": {"overrides": {"left": "link:../left"}}}"#,
            ),
            LEFT,
            LEFT_SOURCE,
        ],
        changes: LEFT_FAR,
        ..APP
    },
    Case {
        name: "yarn: resolutions",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "dependencies": {"middle": "1.0.0"}, "resolutions": {"left": "file:../left"}}"#,
            ),
            LEFT,
            LEFT_SOURCE,
        ],
        changes: LEFT_FAR,
        ..APP
    },
    Case {
        name: "npm: a packed file",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "dependencies": {"two": "file:../two.tgz"}}"#,
            ),
            ("two.tgz", "packed\n"),
        ],
        changes: &["two.tgz"],
        ..APP
    },
];

macro_rules! cargo {
    ($name:literal, $more:literal) => {
        concat!(
            "[package]\nname = \"",
            $name,
            "\"\nversion = \"1.0.0\"\nedition = \"2024\"\n",
            $more
        )
    };
}

const CARGO_SHARED: File = ("shared/Cargo.toml", cargo!("shared", ""));
const CARGO_SOURCE: File = ("shared/src/lib.rs", "pub fn a() {}\n");
const CARGO_FAR: &[&str] = &[
    "shared/Cargo.toml",
    "shared/src/lib.rs",
    "shared/src/new.rs",
];

const CARGO: &[Case] = &[
    Case {
        name: "cargo: path",
        files: &[
            (
                "app/Cargo.toml",
                cargo!(
                    "app",
                    "\n[dependencies]\nshared = { path = \"../shared\" }\n"
                ),
            ),
            CARGO_SHARED,
            CARGO_SOURCE,
        ],
        changes: CARGO_FAR,
        ..APP
    },
    Case {
        name: "cargo: path in a table of its own",
        files: &[
            (
                "app/Cargo.toml",
                cargo!("app", "\n[dev-dependencies.shared]\npath = \"../shared\"\n"),
            ),
            CARGO_SHARED,
            CARGO_SOURCE,
        ],
        changes: CARGO_FAR,
        ..APP
    },
    Case {
        name: "cargo: patch",
        files: &[
            (
                "app/Cargo.toml",
                cargo!(
                    "app",
                    "\n[dependencies]\nshared = \"1\"\n\n[patch.crates-io]\nshared = { path = \"../shared\" }\n"
                ),
            ),
            CARGO_SHARED,
            CARGO_SOURCE,
        ],
        changes: CARGO_FAR,
        ..APP
    },
    Case {
        name: "cargo: target",
        files: &[
            (
                "app/Cargo.toml",
                cargo!(
                    "app",
                    "\n[target.'cfg(unix)'.dependencies]\nshared = { path = \"../shared\" }\n"
                ),
            ),
            CARGO_SHARED,
            CARGO_SOURCE,
        ],
        changes: CARGO_FAR,
        ..APP
    },
    Case {
        name: "cargo: workspace = true",
        files: &[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"3\"\nmembers = [\"app\", \"shared\", \"lone\"]\n\n[workspace.dependencies]\nshared = { path = \"shared\" }\n",
            ),
            (
                "app/Cargo.toml",
                cargo!("app", "\n[dependencies]\nshared = { workspace = true }\n"),
            ),
            CARGO_SHARED,
            CARGO_SOURCE,
            ("lone/Cargo.toml", cargo!("lone", "")),
            ("lone/src/lib.rs", "pub fn b() {}\n"),
        ],
        changes: &[
            "shared/Cargo.toml",
            "shared/src/lib.rs",
            "shared/src/new.rs",
            "Cargo.toml",
        ],
        keeps: &["lone/src/lib.rs"],
        ..APP
    },
    Case {
        name: "cargo: patch of the workspace",
        files: &[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"3\"\nmembers = [\"app\"]\nexclude = [\"shared\"]\n\n[patch.crates-io]\nshared = { path = \"shared\" }\n",
            ),
            (
                "app/Cargo.toml",
                cargo!("app", "\n[dependencies]\nshared = \"1\"\n"),
            ),
            CARGO_SHARED,
            CARGO_SOURCE,
        ],
        changes: CARGO_FAR,
        ..APP
    },
    Case {
        name: "cargo: two steps",
        files: &[
            (
                "app/Cargo.toml",
                cargo!(
                    "app",
                    "\n[dependencies]\nshared = { path = \"../shared\" }\n"
                ),
            ),
            (
                "shared/Cargo.toml",
                cargo!(
                    "shared",
                    "\n[dependencies]\nbase = { path = \"../base\" }\n"
                ),
            ),
            CARGO_SOURCE,
            ("base/Cargo.toml", cargo!("base", "")),
            ("base/src/lib.rs", "pub fn b() {}\n"),
        ],
        changes: &["shared/src/lib.rs", "base/Cargo.toml", "base/src/lib.rs"],
        ..APP
    },
    Case {
        name: "cargo: path of the library",
        files: &[
            (
                "app/Cargo.toml",
                cargo!("app", "\n[lib]\npath = \"../shared/lib.rs\"\n"),
            ),
            ("shared/lib.rs", "pub fn a() {}\n"),
        ],
        changes: &["shared/lib.rs"],
        ..APP
    },
];

const GO_LIB: File = ("lib/go.mod", "module example.com/lib\n\ngo 1.22\n");
const GO_SOURCE: File = ("lib/a.go", "package lib\n");
const GO_FAR: &[&str] = &["lib/go.mod", "lib/a.go", "lib/new.go"];
const GO_APP: File = (
    "app/go.mod",
    "module example.com/app\n\ngo 1.22\n\nrequire example.com/lib v0.0.0\n",
);

const GO: &[Case] = &[
    Case {
        name: "go: replace",
        files: &[
            (
                "app/go.mod",
                "module example.com/app\n\ngo 1.22\n\nrequire example.com/lib v0.0.0\n\nreplace example.com/lib => ../lib\n",
            ),
            GO_LIB,
            GO_SOURCE,
        ],
        changes: GO_FAR,
        ..APP
    },
    Case {
        name: "go: replace in a block",
        files: &[
            (
                "app/go.mod",
                "module example.com/app\n\ngo 1.22\n\nrequire (\n\texample.com/lib v0.0.0\n)\n\nreplace (\n\texample.com/lib v0.0.0 => ../lib\n)\n",
            ),
            GO_LIB,
            GO_SOURCE,
        ],
        changes: GO_FAR,
        ..APP
    },
    Case {
        name: "go: replace over two steps",
        files: &[
            (
                "app/go.mod",
                "module example.com/app\n\ngo 1.22\n\nrequire example.com/lib v0.0.0\n\nrequire example.com/base v0.0.0 // indirect\n\nreplace (\n\texample.com/lib => ../lib\n\texample.com/base => ../base\n)\n",
            ),
            (
                "lib/go.mod",
                "module example.com/lib\n\ngo 1.22\n\nrequire example.com/base v0.0.0\n\nreplace example.com/base => ../base\n",
            ),
            GO_SOURCE,
            ("base/go.mod", "module example.com/base\n\ngo 1.22\n"),
            ("base/a.go", "package base\n"),
        ],
        changes: &["lib/a.go", "base/go.mod", "base/a.go"],
        ..APP
    },
    Case {
        name: "go: replace in a comment",
        files: &[
            (
                "app/go.mod",
                "module example.com/app\n\ngo 1.22\n\n// replace example.com/lib => ../lib\n",
            ),
            GO_LIB,
            GO_SOURCE,
        ],
        keeps: GO_FAR,
        ..APP
    },
    Case {
        name: "go.work: use",
        files: &[
            (
                "go.work",
                "go 1.22\n\nuse (\n\t./app\n\t./lib\n\t./lone\n)\n",
            ),
            GO_APP,
            GO_LIB,
            GO_SOURCE,
            ("lone/go.mod", "module example.com/lone\n\ngo 1.22\n"),
            ("lone/a.go", "package lone\n"),
        ],
        changes: &["lib/go.mod", "lib/a.go", "lib/new.go", "go.work"],
        keeps: &["lone/a.go"],
        ..APP
    },
    Case {
        name: "go.work: replace",
        files: &[
            (
                "go.work",
                "go 1.22\n\nuse ./app\n\nreplace example.com/lib => ./lib\n",
            ),
            GO_APP,
            GO_LIB,
            GO_SOURCE,
        ],
        changes: GO_FAR,
        ..APP
    },
];

const DART_SHARED: File = (
    "shared/pubspec.yaml",
    "name: shared\nversion: 1.0.0\nenvironment:\n  sdk: ^3.6.0\n",
);
const DART_SOURCE: File = ("shared/lib/shared.dart", "const a = 1;\n");
const DART_FAR: &[&str] = &[
    "shared/pubspec.yaml",
    "shared/lib/shared.dart",
    "shared/lib/new.dart",
];
const DART_APP: File = (
    "app/pubspec.yaml",
    "name: app\nenvironment:\n  sdk: ^3.6.0\ndependencies:\n  shared: ^1.0.0\n",
);
const DART_OVERRIDES: File = (
    "app/pubspec_overrides.yaml",
    "dependency_overrides:\n  shared:\n    path: ../shared\n",
);

const DART: &[Case] = &[
    Case {
        name: "dart: dependencies",
        files: &[
            (
                "app/pubspec.yaml",
                "name: app\nenvironment:\n  sdk: ^3.6.0\ndependencies:\n  shared:\n    path: ../shared\n",
            ),
            DART_SHARED,
            DART_SOURCE,
        ],
        changes: DART_FAR,
        ..APP
    },
    Case {
        name: "dart: dependencies on one line",
        files: &[
            (
                "app/pubspec.yaml",
                "name: app\nenvironment:\n  sdk: ^3.6.0\ndependencies:\n  shared: {path: ../shared}\n",
            ),
            DART_SHARED,
            DART_SOURCE,
        ],
        changes: DART_FAR,
        ..APP
    },
    Case {
        name: "dart: dev_dependencies",
        files: &[
            (
                "app/pubspec.yaml",
                "name: app\nenvironment:\n  sdk: ^3.6.0\ndev_dependencies:\n  shared:\n    path: ../shared\n",
            ),
            DART_SHARED,
            DART_SOURCE,
        ],
        changes: DART_FAR,
        ..APP
    },
    Case {
        name: "dart: dependency_overrides",
        files: &[
            (
                "app/pubspec.yaml",
                "name: app\nenvironment:\n  sdk: ^3.6.0\ndependencies:\n  shared: ^1.0.0\ndependency_overrides:\n  shared:\n    path: ../shared\n",
            ),
            DART_SHARED,
            DART_SOURCE,
        ],
        changes: DART_FAR,
        ..APP
    },
    Case {
        name: "dart: pubspec_overrides.yaml",
        files: &[DART_APP, DART_OVERRIDES, DART_SHARED, DART_SOURCE],
        changes: DART_FAR,
        ..APP
    },
    Case {
        name: "dart: pubspec_overrides.yaml that git ignores",
        files: &[
            (".gitignore", "pubspec_overrides.yaml\n"),
            DART_APP,
            DART_OVERRIDES,
            DART_SHARED,
            DART_SOURCE,
        ],
        changes: DART_FAR,
        ..APP
    },
    Case {
        name: "dart: workspace",
        files: &[
            (
                "pubspec.yaml",
                "name: _\npublish_to: none\nenvironment:\n  sdk: ^3.6.0\nworkspace:\n  - app\n  - shared\n  - lone\n",
            ),
            (
                "app/pubspec.yaml",
                "name: app\nenvironment:\n  sdk: ^3.6.0\nresolution: workspace\ndependencies:\n  shared: ^1.0.0\n",
            ),
            (
                "shared/pubspec.yaml",
                "name: shared\nversion: 1.0.0\nenvironment:\n  sdk: ^3.6.0\nresolution: workspace\n",
            ),
            DART_SOURCE,
            (
                "lone/pubspec.yaml",
                "name: lone\nversion: 1.0.0\nenvironment:\n  sdk: ^3.6.0\nresolution: workspace\n",
            ),
            ("lone/lib/lone.dart", "const b = 1;\n"),
        ],
        changes: DART_FAR,
        keeps: &["lone/lib/lone.dart"],
        ..APP
    },
];

const GRADLE_SHARED: File = (
    "shared/build.gradle.kts",
    "plugins {\n    `java-library`\n}\n",
);
const GRADLE_SOURCE: File = ("shared/src/main/java/A.java", "class A {}\n");
const GRADLE_FAR: &[&str] = &[
    "shared/build.gradle.kts",
    "shared/src/main/java/A.java",
    "shared/src/main/java/New.java",
];
const GRADLE_APP: File = (
    "app/build.gradle.kts",
    "plugins {\n    `java-library`\n}\n\ndependencies {\n    implementation(project(\":shared\"))\n}\n",
);
const GRADLE_BUILT: File = (
    "app/build.gradle",
    "plugins {\n    id 'java-library'\n}\n\ndependencies {\n    implementation 'com.example:shared:1.0'\n}\n",
);

const GRADLE: &[Case] = &[
    Case {
        name: "gradle: includeBuild",
        files: &[
            (
                "app/settings.gradle",
                "rootProject.name = \"app\"\nincludeBuild(\"../shared\")\n",
            ),
            GRADLE_BUILT,
            ("shared/settings.gradle", "rootProject.name = \"shared\"\n"),
            GRADLE_SHARED,
            GRADLE_SOURCE,
        ],
        changes: GRADLE_FAR,
        ..APP
    },
    Case {
        name: "gradle: includeBuild without brackets",
        files: &[
            (
                "app/settings.gradle",
                "rootProject.name = 'app'\nincludeBuild '../shared'\n",
            ),
            GRADLE_BUILT,
            ("shared/settings.gradle", "rootProject.name = 'shared'\n"),
            GRADLE_SHARED,
            GRADLE_SOURCE,
        ],
        changes: GRADLE_FAR,
        ..APP
    },
    Case {
        name: "gradle: projectDir with file",
        files: &[
            (
                "app/settings.gradle.kts",
                "rootProject.name = \"app\"\ninclude(\":shared\")\nproject(\":shared\").projectDir = file(\"../shared\")\n",
            ),
            GRADLE_APP,
            GRADLE_SHARED,
            GRADLE_SOURCE,
        ],
        changes: GRADLE_FAR,
        ..APP
    },
    Case {
        name: "gradle: projectDir with File",
        files: &[
            (
                "app/settings.gradle.kts",
                "rootProject.name = \"app\"\ninclude(\":shared\")\nproject(\":shared\").projectDir = File(settingsDir, \"../shared\")\n",
            ),
            GRADLE_APP,
            GRADLE_SHARED,
            GRADLE_SOURCE,
        ],
        changes: GRADLE_FAR,
        ..APP
    },
    Case {
        name: "gradle: projectDir with new File",
        files: &[
            (
                "app/settings.gradle",
                "rootProject.name = 'app'\ninclude ':shared'\nproject(':shared').projectDir = new File(settingsDir, '../shared')\n",
            ),
            (
                "app/build.gradle",
                "plugins {\n    id 'java-library'\n}\n\ndependencies {\n    implementation project(':shared')\n}\n",
            ),
            GRADLE_SHARED,
            GRADLE_SOURCE,
        ],
        changes: GRADLE_FAR,
        ..APP
    },
    Case {
        name: "gradle: a project of the build above",
        files: &[
            (
                "settings.gradle.kts",
                "rootProject.name = \"shop\"\ninclude(\":app\", \":shared\", \":lone\")\n",
            ),
            (
                "build.gradle.kts",
                "allprojects {\n    group = \"com.example\"\n}\n",
            ),
            (
                "gradle/libs.versions.toml",
                "[versions]\nleft = \"1.0.0\"\n",
            ),
            ("gradle.properties", "org.gradle.caching=true\n"),
            (
                "buildSrc/build.gradle.kts",
                "plugins {\n    `kotlin-dsl`\n}\n\nrepositories {\n    mavenCentral()\n}\n",
            ),
            (
                "buildSrc/src/main/kotlin/Rules.kt",
                "const val LEVEL = 17\n",
            ),
            GRADLE_APP,
            GRADLE_SHARED,
            GRADLE_SOURCE,
            (
                "lone/build.gradle.kts",
                "plugins {\n    `java-library`\n}\n",
            ),
            ("lone/src/main/java/B.java", "class B {}\n"),
        ],
        changes: &[
            "shared/build.gradle.kts",
            "shared/src/main/java/A.java",
            "settings.gradle.kts",
            "build.gradle.kts",
            "gradle/libs.versions.toml",
            "gradle.properties",
            "buildSrc/build.gradle.kts",
            "buildSrc/src/main/kotlin/Rules.kt",
        ],
        keeps: &["lone/src/main/java/B.java"],
        ..APP
    },
];

macro_rules! pom {
    ($name:literal, $more:literal) => {
        concat!(
            "<project xmlns=\"http://maven.apache.org/POM/4.0.0\">\n  <modelVersion>4.0.0</modelVersion>\n  <groupId>com.example</groupId>\n  <artifactId>",
            $name,
            "</artifactId>\n  <version>1.0</version>\n",
            $more,
            "</project>\n"
        )
    };
}

macro_rules! module {
    ($name:literal, $parent:literal, $more:literal) => {
        concat!(
            "<project xmlns=\"http://maven.apache.org/POM/4.0.0\">\n  <modelVersion>4.0.0</modelVersion>\n  <parent>\n    <groupId>com.example</groupId>\n    <artifactId>shop</artifactId>\n    <version>1.0</version>\n",
            $parent,
            "  </parent>\n  <artifactId>",
            $name,
            "</artifactId>\n",
            $more,
            "</project>\n"
        )
    };
}

const MAVEN: &[Case] = &[
    Case {
        name: "maven: parent with relativePath",
        files: &[
            (
                "app/pom.xml",
                module!("app", "    <relativePath>../pom.xml</relativePath>\n", ""),
            ),
            ("pom.xml", pom!("shop", "  <packaging>pom</packaging>\n")),
        ],
        changes: &["pom.xml"],
        ..APP
    },
    Case {
        name: "maven: parent in a folder beside",
        files: &[
            (
                "app/pom.xml",
                module!(
                    "app",
                    "    <relativePath>../parent/pom.xml</relativePath>\n",
                    ""
                ),
            ),
            (
                "parent/pom.xml",
                pom!("shop", "  <packaging>pom</packaging>\n"),
            ),
        ],
        changes: &["parent/pom.xml"],
        ..APP
    },
    Case {
        name: "maven: parent without relativePath",
        files: &[
            ("app/pom.xml", module!("app", "", "")),
            ("pom.xml", pom!("shop", "  <packaging>pom</packaging>\n")),
        ],
        changes: &["pom.xml"],
        ..APP
    },
    Case {
        name: "maven: a module of the parent",
        files: &[
            (
                "pom.xml",
                pom!(
                    "shop",
                    "  <packaging>pom</packaging>\n  <modules>\n    <module>app</module>\n    <module>lib</module>\n    <module>lone</module>\n  </modules>\n"
                ),
            ),
            (
                "app/pom.xml",
                module!(
                    "app",
                    "",
                    "  <dependencies>\n    <dependency>\n      <groupId>com.example</groupId>\n      <artifactId>lib</artifactId>\n      <version>1.0</version>\n    </dependency>\n  </dependencies>\n"
                ),
            ),
            ("lib/pom.xml", module!("lib", "", "")),
            ("lib/src/main/java/A.java", "class A {}\n"),
            ("lone/pom.xml", module!("lone", "", "")),
            ("lone/src/main/java/B.java", "class B {}\n"),
        ],
        changes: &[
            "pom.xml",
            "lib/pom.xml",
            "lib/src/main/java/A.java",
            "lib/src/main/java/New.java",
        ],
        keeps: &["lone/src/main/java/B.java"],
        ..APP
    },
];

const GEM: File = (
    "shared/shared.gemspec",
    "Gem::Specification.new do |spec|\n  spec.name = \"shared\"\n  spec.version = \"1.0.0\"\n  spec.summary = \"Shared\"\n  spec.authors = [\"Dev\"]\n  spec.files = Dir[\"lib/**/*.rb\"]\nend\n",
);
const GEM_SOURCE: File = ("shared/lib/shared.rb", "module Shared; end\n");
const GEM_FAR: &[&str] = &[
    "shared/shared.gemspec",
    "shared/lib/shared.rb",
    "shared/lib/new.rb",
];

const RUBY: &[Case] = &[
    Case {
        name: "bundler: path:",
        files: &[
            (
                "app/Gemfile",
                "source \"https://rubygems.org\"\n\ngem \"shared\", path: \"../shared\"\n",
            ),
            GEM,
            GEM_SOURCE,
        ],
        changes: GEM_FAR,
        ..APP
    },
    Case {
        name: "bundler: :path =>",
        files: &[
            (
                "app/Gemfile",
                "source 'https://rubygems.org'\n\ngem 'shared', '~> 1.0', :path => '../shared'\n",
            ),
            GEM,
            GEM_SOURCE,
        ],
        changes: GEM_FAR,
        ..APP
    },
    Case {
        name: "bundler: path with a block",
        files: &[
            (
                "app/Gemfile",
                "source \"https://rubygems.org\"\n\npath \"../shared\" do\n  gem \"shared\"\nend\n",
            ),
            GEM,
            GEM_SOURCE,
        ],
        changes: GEM_FAR,
        ..APP
    },
    Case {
        name: "bundler: gemspec",
        files: &[
            (
                "app/Gemfile",
                "source \"https://rubygems.org\"\n\ngemspec path: \"../shared\"\n",
            ),
            GEM,
            GEM_SOURCE,
        ],
        changes: GEM_FAR,
        ..APP
    },
];

const PHP_SHARED: File = (
    "shared/composer.json",
    r#"{"name": "example/shared", "version": "1.0.0"}"#,
);

const PHP: &[Case] = &[
    Case {
        name: "composer: path",
        files: &[
            (
                "app/composer.json",
                r#"{"repositories": [{"type": "path", "url": "../shared"}], "require": {"example/shared": "*"}}"#,
            ),
            PHP_SHARED,
            ("shared/src/A.php", "<?php\n"),
        ],
        changes: &[
            "shared/composer.json",
            "shared/src/A.php",
            "shared/src/New.php",
        ],
        ..APP
    },
    Case {
        name: "composer: path by name",
        files: &[
            (
                "app/composer.json",
                r#"{"repositories": {"shared": {"type": "path", "url": "../shared"}}, "require-dev": {"example/shared": "*"}}"#,
            ),
            PHP_SHARED,
            ("shared/src/A.php", "<?php\n"),
        ],
        changes: &["shared/composer.json", "shared/src/A.php"],
        ..APP
    },
    Case {
        name: "composer: path with a star",
        files: &[
            (
                "app/composer.json",
                r#"{"repositories": [{"type": "path", "url": "../packages/*"}], "require": {"example/one": "*"}}"#,
            ),
            (
                "packages/one/composer.json",
                r#"{"name": "example/one", "version": "1.0.0"}"#,
            ),
            ("packages/one/src/A.php", "<?php\n"),
            (
                "packages/two/composer.json",
                r#"{"name": "example/two", "version": "1.0.0"}"#,
            ),
            ("packages/two/src/B.php", "<?php\n"),
        ],
        changes: &["packages/one/composer.json", "packages/one/src/A.php"],
        keeps: &["packages/two/src/B.php"],
        ..APP
    },
];

const PY_SHARED: File = (
    "shared/pyproject.toml",
    "[project]\nname = \"shared\"\nversion = \"1.0.0\"\n",
);
const PY_SOURCE: File = ("shared/src/shared/__init__.py", "A = 1\n");
const PY_FAR: &[&str] = &[
    "shared/pyproject.toml",
    "shared/src/shared/__init__.py",
    "shared/src/shared/new.py",
];

const PYTHON: &[Case] = &[
    Case {
        name: "uv: sources",
        files: &[
            (
                "app/pyproject.toml",
                "[project]\nname = \"app\"\nversion = \"1.0.0\"\ndependencies = [\"shared\"]\n\n[tool.uv.sources]\nshared = { path = \"../shared\", editable = true }\n",
            ),
            PY_SHARED,
            PY_SOURCE,
        ],
        changes: PY_FAR,
        ..APP
    },
    Case {
        name: "poetry: path",
        files: &[
            (
                "app/pyproject.toml",
                "[tool.poetry]\nname = \"app\"\nversion = \"1.0.0\"\n\n[tool.poetry.dependencies]\npython = \"^3.12\"\nshared = { path = \"../shared\", develop = true }\n",
            ),
            PY_SHARED,
            PY_SOURCE,
        ],
        changes: PY_FAR,
        ..APP
    },
    Case {
        name: "poetry: path in a group",
        files: &[
            (
                "app/pyproject.toml",
                "[tool.poetry]\nname = \"app\"\nversion = \"1.0.0\"\n\n[tool.poetry.dependencies]\npython = \"^3.12\"\n\n[tool.poetry.group.dev.dependencies]\nshared = { path = \"../shared\" }\n",
            ),
            PY_SHARED,
            PY_SOURCE,
        ],
        changes: PY_FAR,
        ..APP
    },
    Case {
        name: "python: an address of a file",
        files: &[
            (
                "app/pyproject.toml",
                "[project]\nname = \"app\"\nversion = \"1.0.0\"\ndependencies = [\"shared @ file:///${PROJECT_ROOT}/../shared\"]\n",
            ),
            PY_SHARED,
            PY_SOURCE,
        ],
        changes: PY_FAR,
        ..APP
    },
    Case {
        name: "pip: -e",
        files: &[
            ("app/requirements.txt", "-e ../shared\n"),
            PY_SHARED,
            PY_SOURCE,
        ],
        changes: PY_FAR,
        ..APP
    },
    Case {
        name: "pip: -r",
        files: &[
            ("app/requirements.txt", "-r ../base.txt\n"),
            ("base.txt", "left==1.0.0\n"),
        ],
        changes: &["base.txt"],
        ..APP
    },
    Case {
        name: "pipenv: path",
        files: &[
            (
                "app/Pipfile",
                "[[source]]\nurl = \"https://pypi.org/simple\"\nverify_ssl = true\nname = \"pypi\"\n\n[packages]\nshared = {path = \"../shared\", editable = true}\n",
            ),
            PY_SHARED,
            PY_SOURCE,
        ],
        changes: PY_FAR,
        ..APP
    },
];

macro_rules! csproj {
    ($items:literal) => {
        concat!(
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <TargetFramework>net9.0</TargetFramework>\n  </PropertyGroup>\n",
            $items,
            "</Project>\n"
        )
    };
}

const NET: &[Case] = &[
    Case {
        name: "dotnet: ProjectReference",
        files: &[
            (
                "app/App.csproj",
                csproj!(
                    "  <ItemGroup>\n    <ProjectReference Include=\"..\\Shared\\Shared.csproj\" />\n  </ItemGroup>\n"
                ),
            ),
            ("Shared/Shared.csproj", csproj!("")),
            ("Shared/A.cs", "class A;\n"),
        ],
        changes: &["Shared/Shared.csproj", "Shared/A.cs", "Shared/New.cs"],
        ..APP
    },
    Case {
        name: "dotnet: two steps",
        files: &[
            (
                "app/App.csproj",
                csproj!(
                    "  <ItemGroup>\n    <ProjectReference Include=\"..\\Shared\\Shared.csproj\" />\n  </ItemGroup>\n"
                ),
            ),
            (
                "Shared/Shared.csproj",
                csproj!(
                    "  <ItemGroup>\n    <ProjectReference Include=\"..\\Base\\Base.csproj\" />\n  </ItemGroup>\n"
                ),
            ),
            ("Base/Base.csproj", csproj!("")),
            ("Base/B.cs", "class B;\n"),
        ],
        changes: &["Shared/Shared.csproj", "Base/Base.csproj", "Base/B.cs"],
        ..APP
    },
    Case {
        name: "dotnet: files of the folder above",
        files: &[
            ("app/App.csproj", csproj!("")),
            (
                "Directory.Build.props",
                "<Project>\n  <PropertyGroup>\n    <Nullable>enable</Nullable>\n  </PropertyGroup>\n</Project>\n",
            ),
            ("Directory.Build.targets", "<Project>\n</Project>\n"),
            (
                "Directory.Packages.props",
                "<Project>\n  <PropertyGroup>\n    <ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally>\n  </PropertyGroup>\n</Project>\n",
            ),
        ],
        changes: &[
            "Directory.Build.props",
            "Directory.Build.targets",
            "Directory.Packages.props",
        ],
        ..APP
    },
    Case {
        name: "dotnet: a property of the folder above",
        files: &[
            (
                "app/App.csproj",
                csproj!(
                    "  <ItemGroup>\n    <ProjectReference Include=\"$(RepoRoot)shared\\Shared.csproj\" />\n  </ItemGroup>\n"
                ),
            ),
            (
                "Directory.Build.props",
                "<Project>\n  <PropertyGroup>\n    <RepoRoot>$(MSBuildThisFileDirectory)</RepoRoot>\n  </PropertyGroup>\n</Project>\n",
            ),
            ("shared/Shared.csproj", csproj!("")),
            ("shared/A.cs", "class A;\n"),
        ],
        changes: &["shared/Shared.csproj", "shared/A.cs"],
        ..APP
    },
    Case {
        name: "dotnet: Import",
        files: &[
            (
                "app/App.csproj",
                csproj!("  <Import Project=\"..\\common.props\" />\n"),
            ),
            ("common.props", "<Project>\n</Project>\n"),
        ],
        changes: &["common.props"],
        ..APP
    },
    Case {
        name: "dotnet: Compile",
        files: &[
            (
                "app/App.csproj",
                csproj!(
                    "  <ItemGroup>\n    <Compile Include=\"..\\common\\**\\*.cs\" LinkBase=\"Common\" />\n  </ItemGroup>\n"
                ),
            ),
            ("common/A.cs", "class A;\n"),
            ("common/deep/B.cs", "class B;\n"),
        ],
        changes: &["common/A.cs", "common/deep/B.cs", "common/deep/New.cs"],
        ..APP
    },
    Case {
        name: "dotnet: settings that other settings name in other letters",
        files: &[
            (
                "app/App.csproj",
                csproj!("  <PropertyGroup><Kind>Library</Kind></PropertyGroup>\n"),
            ),
            (
                "Directory.Build.targets",
                "<Project>\n  <Import Project=\"$(MsBuildThisFileDirectory)eng/Common.targets\" />\n  <Import Project=\"$(MSBuildThisFileDirectory)eng/$(kind).targets\" />\n</Project>\n",
            ),
            (
                "eng/Common.targets",
                "<Project>\n  <ItemGroup>\n    <AdditionalFiles Include=\"$(MSBuildThisFileDirectory)rules\\Banned.txt\" />\n  </ItemGroup>\n</Project>\n",
            ),
            ("eng/Library.targets", "<Project>\n</Project>\n"),
            ("eng/Test.targets", "<Project>\n</Project>\n"),
            ("eng/rules/Banned.txt", "T:System.Random\n"),
        ],
        changes: &[
            "eng/Common.targets",
            "eng/Library.targets",
            "eng/rules/Banned.txt",
        ],
        keeps: &["eng/Test.targets"],
        ..APP
    },
    Case {
        name: "dotnet: paths that functions put together",
        files: &[
            (
                "src/app/App.csproj",
                csproj!(
                    "  <ItemGroup>\n    <ProjectReference Include=\"$(RepoRoot)\\src\\Shared\\Shared.csproj\" />\n  </ItemGroup>\n"
                ),
            ),
            ("Top.slnx", "<Solution />\n"),
            (
                "src/Directory.Build.props",
                "<Project>\n  <Import Project=\"$([System.IO.Path]::Combine($(MSBuildThisFileDirectory), '..', 'Shared.props'))\" />\n  <Import Project=\"$([MSBuild]::GetDirectoryNameOfFileAbove($(MSBuildProjectDirectory), 'Top.slnx'))\\build\\Common.props\" />\n</Project>\n",
            ),
            ("Shared.props", "<Project>\n</Project>\n"),
            (
                "build/Common.props",
                "<Project>\n  <PropertyGroup>\n    <RepoRoot>$([System.IO.Directory]::GetParent($(MSBuildThisFileDirectory)).Parent.FullName)</RepoRoot>\n  </PropertyGroup>\n</Project>\n",
            ),
            ("src/Shared/Shared.csproj", csproj!("")),
            ("src/Shared/A.cs", "class A;\n"),
        ],
        changes: &["Shared.props", "build/Common.props", "src/Shared/A.cs"],
        at: "src/app",
        ..APP
    },
];

macro_rules! cmake {
    ($lines:literal) => {
        concat!(
            "cmake_minimum_required(VERSION 3.20)\nproject(app C)\nadd_executable(app main.c)\n",
            $lines
        )
    };
}

const C_LISTS: File = ("shared/CMakeLists.txt", "add_library(shared STATIC a.c)\n");
const C_SOURCE: File = ("shared/a.c", "int a(void) { return 1; }\n");
const C_FAR: &[&str] = &["shared/CMakeLists.txt", "shared/a.c", "shared/new.h"];

const CMAKE: &[Case] = &[
    Case {
        name: "cmake: add_subdirectory",
        files: &[
            (
                "app/CMakeLists.txt",
                cmake!(
                    "add_subdirectory(../shared shared-build)\ntarget_link_libraries(app PRIVATE shared)\n"
                ),
            ),
            C_LISTS,
            C_SOURCE,
        ],
        changes: C_FAR,
        ..APP
    },
    Case {
        name: "cmake: include",
        files: &[
            (
                "app/CMakeLists.txt",
                cmake!("include(../cmake/flags.cmake)\n"),
            ),
            ("cmake/flags.cmake", "add_compile_options(-Wall)\n"),
        ],
        changes: &["cmake/flags.cmake"],
        ..APP
    },
    Case {
        name: "cmake: the folder of the file",
        files: &[
            (
                "app/CMakeLists.txt",
                cmake!("add_subdirectory(${CMAKE_CURRENT_SOURCE_DIR}/../shared shared-build)\n"),
            ),
            C_LISTS,
            C_SOURCE,
        ],
        changes: C_FAR,
        ..APP
    },
    Case {
        name: "cmake: a variable",
        files: &[
            (
                "app/CMakeLists.txt",
                cmake!(
                    "set(ROOT ${CMAKE_CURRENT_SOURCE_DIR}/..)\nadd_subdirectory(${ROOT}/shared shared-build)\n"
                ),
            ),
            C_LISTS,
            C_SOURCE,
        ],
        changes: C_FAR,
        ..APP
    },
    Case {
        name: "cmake: target_include_directories",
        files: &[
            (
                "app/CMakeLists.txt",
                cmake!("target_include_directories(app PRIVATE ../shared/include)\n"),
            ),
            ("shared/include/a.h", "int a(void);\n"),
        ],
        changes: &["shared/include/a.h", "shared/include/new.h"],
        ..APP
    },
];

const TS_BASE: File = (
    "tsconfig.base.json",
    r#"{"compilerOptions": {"strict": true}}"#,
);
const TS_PATHS: File = (
    "tsconfig.base.json",
    r#"{"compilerOptions": {"baseUrl": ".", "paths": {"@shop/shared": ["libs/shared/src/index.ts"], "@shop/core": ["libs/core/src/index.ts"], "@shop/unused": ["libs/unused/src/index.ts"]}}}"#,
);

const TYPESCRIPT: &[Case] = &[
    Case {
        name: "typescript: extends",
        files: &[
            (
                "app/tsconfig.json",
                r#"{"extends": "../tsconfig.base.json"}"#,
            ),
            TS_BASE,
        ],
        changes: &["tsconfig.base.json"],
        ..APP
    },
    Case {
        name: "typescript: extends without an ending",
        files: &[
            ("app/tsconfig.json", r#"{"extends": "../tsconfig.base"}"#),
            TS_BASE,
        ],
        changes: &["tsconfig.base.json"],
        ..APP
    },
    Case {
        name: "typescript: extends a list, two steps",
        files: &[
            (
                "app/tsconfig.json",
                r#"{"extends": ["../tsconfig.base.json", "../tsconfig.node.json"]}"#,
            ),
            TS_BASE,
            (
                "tsconfig.node.json",
                r#"{"extends": "./tsconfig.deep.json"}"#,
            ),
            (
                "tsconfig.deep.json",
                r#"{"compilerOptions": {"module": "nodenext"}}"#,
            ),
        ],
        changes: &[
            "tsconfig.base.json",
            "tsconfig.node.json",
            "tsconfig.deep.json",
        ],
        ..APP
    },
    Case {
        name: "typescript: references, two steps",
        files: &[
            (
                "app/tsconfig.json",
                r#"{"include": ["src"], "references": [{"path": "../shared"}]}"#,
            ),
            ("app/src/a.ts", "export const c = 1;\n"),
            (
                "shared/tsconfig.json",
                r#"{"compilerOptions": {"composite": true}, "references": [{"path": "../base"}]}"#,
            ),
            ("shared/src/index.ts", "export const a = 1;\n"),
            (
                "base/tsconfig.json",
                r#"{"compilerOptions": {"composite": true}}"#,
            ),
            ("base/src/index.ts", "export const b = 1;\n"),
        ],
        changes: &[
            "shared/tsconfig.json",
            "shared/src/index.ts",
            "shared/src/new.ts",
            "base/tsconfig.json",
            "base/src/index.ts",
        ],
        ..APP
    },
    Case {
        name: "typescript: include",
        files: &[
            (
                "app/tsconfig.json",
                r#"{"include": ["src/**/*", "../shared/src/**/*"]}"#,
            ),
            ("app/src/a.ts", "export const c = 1;\n"),
            ("shared/src/a.ts", "export const a = 1;\n"),
        ],
        changes: &["shared/src/a.ts", "shared/src/deep/new.ts"],
        ..APP
    },
    Case {
        name: "typescript: paths",
        files: &[
            (
                "app/tsconfig.json",
                r#"{"extends": "../tsconfig.base.json", "include": ["src"]}"#,
            ),
            TS_PATHS,
            (
                "app/src/a.ts",
                "import { a } from \"@shop/shared\";\n\nexport const c = a;\n",
            ),
            ("libs/shared/src/index.ts", "export * from \"./a\";\n"),
            (
                "libs/shared/src/a.ts",
                "import { b } from \"@shop/core\";\n\nexport const a = b;\n",
            ),
            ("libs/core/src/index.ts", "export const b = 1;\n"),
            ("libs/unused/src/index.ts", "export const d = 1;\n"),
        ],
        changes: &[
            "tsconfig.base.json",
            "libs/shared/src/index.ts",
            "libs/shared/src/a.ts",
            "libs/core/src/index.ts",
        ],
        keeps: &["libs/unused/src/index.ts"],
        ..APP
    },
    Case {
        name: "typescript: jsconfig",
        files: &[
            (
                "app/jsconfig.json",
                r#"{"extends": "../jsconfig.base.json", "include": ["src", "../shared/src"]}"#,
            ),
            ("app/src/a.js", "export const c = 1;\n"),
            (
                "jsconfig.base.json",
                r#"{"compilerOptions": {"checkJs": true}}"#,
            ),
            ("shared/src/a.js", "export const a = 1;\n"),
        ],
        changes: &["jsconfig.base.json", "shared/src/a.js"],
        ..APP
    },
];

const LINKS: &[Case] = &[
    Case {
        name: "link: a folder",
        files: &[("app/a.txt", "a\n"), ("shared/a.txt", "a\n")],
        links: &[("app/link", "../shared")],
        changes: &["shared/a.txt", "shared/deep/new.txt"],
        ..APP
    },
    Case {
        name: "link: two steps",
        files: &[
            ("app/a.txt", "a\n"),
            ("shared/a.txt", "a\n"),
            ("base/a.txt", "a\n"),
        ],
        links: &[("app/link", "../shared"), ("shared/more", "../base")],
        changes: &["shared/a.txt", "base/a.txt", "base/new.txt"],
        ..APP
    },
    Case {
        name: "link: a file",
        files: &[("app/a.txt", "a\n"), ("config.json", "{}\n")],
        links: &[("app/config.json", "../config.json")],
        changes: &["config.json"],
        ..APP
    },
];

const MORE: &[Case] = &[
    Case {
        name: "elixir: path",
        files: &[
            (
                "app/mix.exs",
                "defmodule App.MixProject do\n  use Mix.Project\n\n  def project do\n    [app: :app, version: \"1.0.0\", deps: deps()]\n  end\n\n  defp deps do\n    [\n      {:shared, path: \"../shared\"}\n    ]\n  end\nend\n",
            ),
            (
                "shared/mix.exs",
                "defmodule Shared.MixProject do\n  use Mix.Project\n\n  def project do\n    [app: :shared, version: \"1.0.0\"]\n  end\nend\n",
            ),
            ("shared/lib/shared.ex", "defmodule Shared do\nend\n"),
        ],
        changes: &[
            "shared/mix.exs",
            "shared/lib/shared.ex",
            "shared/lib/new.ex",
        ],
        ..APP
    },
    Case {
        name: "elixir: two apps of an umbrella",
        at: "apps/app",
        files: &[
            (
                "apps/app/mix.exs",
                "defmodule App.MixProject do\n  defp deps do\n    [{:core, in_umbrella: true}, {:shared,\n      in_umbrella: true}]\n  end\nend\n",
            ),
            ("apps/core/mix.exs", "\n"),
            ("apps/core/lib/core.ex", "1\n"),
            ("apps/shared/mix.exs", "\n"),
            ("apps/shared/lib/shared.ex", "1\n"),
        ],
        changes: &["apps/core/lib/core.ex", "apps/shared/lib/shared.ex"],
        ..APP
    },
    Case {
        name: "cocoapods: path",
        files: &[
            (
                "app/Podfile",
                "platform :ios, '16.0'\n\ntarget 'App' do\n  pod 'Shared', :path => '../shared'\nend\n",
            ),
            (
                "shared/Shared.podspec",
                "Pod::Spec.new do |s|\n  s.name = 'Shared'\n  s.version = '1.0.0'\n  s.source_files = 'Sources/**/*.swift'\nend\n",
            ),
            SWIFT_SOURCE,
        ],
        changes: &["shared/Shared.podspec", "shared/Sources/Shared/a.swift"],
        ..APP
    },
    Case {
        name: "haskell: cabal.project",
        files: &[
            ("app/cabal.project", "packages: . ../shared\n"),
            (
                "app/app.cabal",
                "cabal-version: 3.0\nname: app\nversion: 1.0\n",
            ),
            (
                "shared/shared.cabal",
                "cabal-version: 3.0\nname: shared\nversion: 1.0\n",
            ),
            ("shared/src/Shared.hs", "module Shared where\n"),
        ],
        changes: &["shared/shared.cabal", "shared/src/Shared.hs"],
        ..APP
    },
    Case {
        name: "haskell: cabal.project over several lines",
        files: &[
            ("app/cabal.project", "packages:\n  .\n  ../shared\n"),
            (
                "app/app.cabal",
                "cabal-version: 3.0\nname: app\nversion: 1.0\n",
            ),
            (
                "shared/shared.cabal",
                "cabal-version: 3.0\nname: shared\nversion: 1.0\n",
            ),
            ("shared/src/Shared.hs", "module Shared where\n"),
        ],
        changes: &["shared/shared.cabal", "shared/src/Shared.hs"],
        ..APP
    },
    Case {
        name: "haskell: stack.yaml",
        files: &[
            (
                "app/stack.yaml",
                "resolver: lts-22.0\npackages:\n  - .\n  - ../shared\n",
            ),
            ("app/package.yaml", "name: app\nversion: 1.0\n"),
            ("shared/package.yaml", "name: shared\nversion: 1.0\n"),
            ("shared/src/Shared.hs", "module Shared where\n"),
        ],
        changes: &["shared/package.yaml", "shared/src/Shared.hs"],
        ..APP
    },
    Case {
        name: "zig: path",
        files: &[
            (
                "app/build.zig.zon",
                ".{\n    .name = .app,\n    .version = \"1.0.0\",\n    .dependencies = .{\n        .shared = .{ .path = \"../shared\" },\n    },\n    .paths = .{\"\"},\n}\n",
            ),
            (
                "shared/build.zig.zon",
                ".{\n    .name = .shared,\n    .version = \"1.0.0\",\n    .paths = .{\"\"},\n}\n",
            ),
            ("shared/src/root.zig", "pub const a = 1;\n"),
        ],
        changes: &["shared/build.zig.zon", "shared/src/root.zig"],
        ..APP
    },
    Case {
        name: "deno: imports",
        files: &[
            (
                "app/deno.json",
                r#"{"imports": {"shared": "../shared/mod.ts"}}"#,
            ),
            (
                "app/a.ts",
                "import { a } from \"shared\";\n\nconsole.log(a);\n",
            ),
            ("shared/mod.ts", "export * from \"./a.ts\";\n"),
            ("shared/a.ts", "export const a = 1;\n"),
        ],
        changes: &["shared/mod.ts", "shared/a.ts"],
        ..APP
    },
    Case {
        name: "make: include",
        files: &[
            (
                "app/Makefile",
                "include ../common.mk\n\nall:\n\t$(CC) main.c\n",
            ),
            ("common.mk", "CC = cc\n"),
        ],
        changes: &["common.mk"],
        ..APP
    },
    Case {
        name: "make: -C",
        files: &[
            ("app/Makefile", "all:\n\t$(MAKE) -C ../shared\n"),
            ("shared/Makefile", "all:\n\tcc -c a.c\n"),
            C_SOURCE,
        ],
        changes: &["shared/Makefile", "shared/a.c"],
        ..APP
    },
];

const REPO: Case = Case {
    root: "repo",
    at: "repo/app",
    ..APP
};

const PLACES: &[Case] = &[
    Case {
        name: "place: outside of the repository",
        files: &[
            (
                "repo/app/Package.swift",
                swift!("", r#".package(path: "../../outside"),"#),
            ),
            ("outside/Package.swift", swift!("", "")),
            ("outside/Sources/Outside/a.swift", "public let a = 1\n"),
            ("outside/.build/debug/a.o", "made\n"),
        ],
        changes: &[
            "outside/Package.swift",
            "outside/Sources/Outside/a.swift",
            "outside/Sources/Outside/new.swift",
        ],
        keeps: &["outside/.build/debug/a.o", "outside/.build/debug/new.o"],
        ..REPO
    },
    Case {
        name: "place: packages outside of the repository",
        files: &[
            (
                "repo/app/package.json",
                r#"{"name": "app", "dependencies": {"two": "file:../../outside"}}"#,
            ),
            (
                "outside/package.json",
                r#"{"name": "two", "version": "1.0.0"}"#,
            ),
            ("outside/index.js", "module.exports = 2;\n"),
            (
                "outside/node_modules/left/index.js",
                "module.exports = 1;\n",
            ),
        ],
        changes: &["outside/package.json", "outside/index.js"],
        keeps: &[
            "outside/node_modules/left/index.js",
            "outside/node_modules/new/index.js",
        ],
        ..REPO
    },
    Case {
        name: "place: files that git ignores",
        files: &[
            (".gitignore", "*.log\n"),
            ("shared/.gitignore", "/made/\n"),
            (
                "app/Package.swift",
                swift!("", r#".package(path: "../shared"),"#),
            ),
            SWIFT_SHARED,
            SWIFT_SOURCE,
            ("shared/made/a.txt", "made\n"),
            ("shared/a.log", "made\n"),
        ],
        changes: SWIFT_FAR,
        keeps: &["shared/made/a.txt", "shared/a.log", "shared/made/new.txt"],
        ..APP
    },
];

const ON_THE_WAY: &[Case] = &[
    Case {
        name: "gradle: installed tools of Flutter, React Native and Expo",
        files: &[
            (
                "app/settings.gradle",
                "pluginManagement {\n    def flutterSdkPath = {\n        def properties = new Properties()\n        return properties.getProperty(\"flutter.sdk\")\n    }()\n    includeBuild(\"$flutterSdkPath/packages/flutter_tools/gradle\")\n    def reactNativeGradlePlugin = new File(\n        providers.exec {\n            workingDir(rootDir)\n            commandLine(\"node\", \"--print\", \"require.resolve('@react-native/gradle-plugin/package.json')\")\n        }.standardOutput.asText.get().trim()\n    ).getParentFile().absolutePath\n    includeBuild(reactNativeGradlePlugin)\n}\nincludeBuild(expoAutolinking.reactNativeGradlePlugin)\n",
            ),
            (OTHER, "1\n"),
        ],
        keeps: &[OTHER],
        ..APP
    },
    Case {
        name: "gradle: a folder of an app that cannot be worked out",
        files: &[
            ("app/package.json", "{\"name\": \"app\"}\n"),
            ("app/android/settings.gradle", "includeBuild(found())\n"),
            (
                "app/fixtures/a/Package.swift",
                swift!("", ".package(path: found()),"),
            ),
            (OTHER, "1\n"),
        ],
        keeps: &[OTHER],
        ..APP
    },
    Case {
        name: "pip: -r in a far file",
        files: &[
            ("app/requirements.txt", "-r ../requirements/base.txt\n"),
            ("requirements/base.txt", "-r common.txt\n"),
            ("requirements/common.txt", "left==1\n"),
            ("requirements/docs.txt", "right==1\n"),
        ],
        changes: &["requirements/common.txt"],
        keeps: &["requirements/docs.txt"],
        ..APP
    },
    Case {
        name: "cmake: include in a far file",
        files: &[
            ("app/CMakeLists.txt", "include(../cmake/all.cmake)\n"),
            (
                "cmake/all.cmake",
                "include(${CMAKE_CURRENT_LIST_DIR}/flags.cmake)\n",
            ),
            ("cmake/flags.cmake", "set(A 1)\n"),
        ],
        changes: &["cmake/flags.cmake"],
        ..APP
    },
    Case {
        name: "make: include in a far file",
        files: &[
            ("app/Makefile", "include ../make/all.mk\n"),
            ("make/all.mk", "include rules.mk\n"),
            ("make/rules.mk", "A = 1\n"),
        ],
        changes: &["make/rules.mk"],
        ..APP
    },
    Case {
        name: "gradle: apply from in a far file",
        files: &[
            ("app/build.gradle", "apply from: '../gradle/all.gradle'\n"),
            ("gradle/all.gradle", "apply from: \"versions.gradle\"\n"),
            ("gradle/versions.gradle", "ext.a = 1\n"),
        ],
        changes: &["gradle/versions.gradle"],
        ..APP
    },
    Case {
        name: "dotnet: Import in a far file",
        files: &[
            ("app/App.csproj", "<Project />\n"),
            (
                "Directory.Build.props",
                "<Project>\n  <Import Project=\"Common.props\" />\n</Project>\n",
            ),
            ("Common.props", "<Project />\n"),
        ],
        changes: &["Common.props"],
        ..APP
    },
    Case {
        name: "dotnet: a property and the folder of the solution",
        at: "src",
        files: &[
            ("src/Shop.sln", "\n"),
            (
                "src/App/App.csproj",
                "<Project>\n  <ItemGroup>\n    <ProjectReference Include=\"$(LibDir)/Lib.csproj\" />\n    <ProjectReference Include=\"$(SolutionDir)../more/More.csproj\" />\n  </ItemGroup>\n</Project>\n",
            ),
            (
                "src/Directory.Build.props",
                "<Project>\n  <PropertyGroup>\n    <LibDir>$(MSBuildThisFileDirectory)../lib</LibDir>\n  </PropertyGroup>\n</Project>\n",
            ),
            ("lib/Lib.csproj", "<Project />\n"),
            ("lib/a.cs", "1\n"),
            ("more/More.csproj", "<Project />\n"),
            ("more/a.cs", "1\n"),
        ],
        changes: &["lib/a.cs", "more/a.cs"],
        ..APP
    },
    Case {
        name: "npm workspace with a broken member",
        files: &[
            (
                "package.json",
                "{\"name\": \"top\", \"workspaces\": [\"packages/**\"]}\n",
            ),
            (
                "packages/a/package.json",
                "{\"name\": \"a\", \"dependencies\": {\"b\": \"*\"}}\n",
            ),
            (
                "packages/b/package.json",
                "{\"name\": \"b\", \"dependencies\": {\"c\": \"*\"}}\n",
            ),
            ("packages/deep/c/package.json", "{\"name\": \"c\"}\n"),
            ("packages/d/package.json", "{\"name\": \"d\"}\n"),
            ("packages/broken/package.json", "{\"name\": \n"),
        ],
        changes: &[
            "packages/b/index.js",
            "packages/deep/c/index.js",
            "packages/broken/index.js",
        ],
        keeps: &["packages/d/index.js"],
        ..IN_A
    },
    Case {
        name: "xcode: a folder on one line",
        files: &[
            (
                "app/App.xcodeproj/project.pbxproj",
                "// !$*UTF8*$!\n{\n\tobjects = {\n\t\tA1 /* Shared */ = {isa = PBXFileReference; lastKnownFileType = folder; name = Shared; path = ../Shared; sourceTree = SOURCE_ROOT; };\n\t};\n}\n",
            ),
            ("Shared/a.swift", "1\n"),
        ],
        changes: &["Shared/a.swift"],
        ..APP
    },
    Case {
        name: "xcode: a project of the workspace",
        files: &[
            (
                "app/App.xcworkspace/contents.xcworkspacedata",
                "<Workspace version = \"1.0\">\n   <FileRef\n      location = \"group:../Shared/Shared.xcodeproj\">\n   </FileRef>\n</Workspace>\n",
            ),
            ("Shared/Shared.xcodeproj/project.pbxproj", "{}\n"),
            ("Shared/a.swift", "1\n"),
        ],
        changes: &["Shared/a.swift"],
        ..APP
    },
    Case {
        name: "tuist: relativeToRoot",
        files: &[
            (
                "app/Project.swift",
                "import ProjectDescription\n\nlet project = Project(name: \"App\", targets: [\n    .target(name: \"App\", dependencies: [.project(target: \"Core\", path: .relativeToRoot(\"Modules/Core\"))]),\n])\n",
            ),
            ("Tuist/Config.swift", "1\n"),
            ("Modules/Core/a.swift", "1\n"),
        ],
        changes: &["Modules/Core/a.swift"],
        ..APP
    },
    Case {
        name: "maven: a list of versions that is imported",
        files: &[
            (
                "app/pom.xml",
                "<project>\n  <artifactId>app</artifactId>\n  <dependencyManagement>\n    <dependencies>\n      <dependency>\n        <artifactId>versions</artifactId>\n        <type>pom</type>\n        <scope>import</scope>\n      </dependency>\n      <dependency>\n        <artifactId>other</artifactId>\n      </dependency>\n    </dependencies>\n  </dependencyManagement>\n</project>\n",
            ),
            (
                "pom.xml",
                "<project>\n  <artifactId>top</artifactId>\n  <modules>\n    <module>app</module>\n    <module>versions</module>\n    <module>other</module>\n  </modules>\n</project>\n",
            ),
            (
                "versions/pom.xml",
                "<project>\n  <artifactId>versions</artifactId>\n</project>\n",
            ),
            (
                "other/pom.xml",
                "<project>\n  <artifactId>other</artifactId>\n</project>\n",
            ),
        ],
        changes: &["versions/pom.xml"],
        keeps: &["other/pom.xml"],
        ..APP
    },
    Case {
        name: "typescript: references of a file that is extended",
        files: &[
            ("app/tsconfig.json", "{\"extends\": \"../tsconfig.json\"}\n"),
            (
                "tsconfig.json",
                "{\"files\": [], \"references\": [{\"path\": \"./app\"}, {\"path\": \"./other\"}]}\n",
            ),
            ("other/tsconfig.json", "{}\n"),
            (OTHER, "1\n"),
        ],
        changes: &["tsconfig.json"],
        keeps: &[OTHER],
        ..APP
    },
];

const NAMED_FROM_THE_TOP: &[Case] = &[
    Case {
        name: "gradle: a script below $rootDir",
        files: &[
            (
                "settings.gradle",
                "rootProject.name = 'shop'\ninclude 'app', 'lone'\n",
            ),
            (
                "app/build.gradle",
                "apply plugin: 'java-library'\napply from: \"$rootDir/common/a.gradle\"\napply from: \"${rootProject.projectDir}/common/b.gradle\"\napply from: rootProject.file('common/c.gradle')\n",
            ),
            (
                "common/a.gradle",
                "apply from: \"${rootDir}/common/deep/d.gradle\"\n",
            ),
            ("common/b.gradle", "ext.b = 1\n"),
            ("common/c.gradle", "ext.c = 1\n"),
            ("common/e.gradle", "ext.e = 1\n"),
            ("common/deep/d.gradle", "ext.d = 1\n"),
        ],
        changes: &[
            "common/a.gradle",
            "common/b.gradle",
            "common/c.gradle",
            "common/deep/d.gradle",
        ],
        keeps: &["common/e.gradle"],
        ..APP
    },
    Case {
        name: "gradle: a project that all projects of the build need",
        files: &[
            (
                "settings.gradle.kts",
                "rootProject.name = \"shop\"\ninclude(\":app\", \":shared\", \":lone\")\n",
            ),
            (
                "build.gradle.kts",
                "subprojects {\n    dependencies {\n        add(\"implementation\", project(\":shared\"))\n    }\n}\n\ndependencies {\n    add(\"kover\", project(\":lone\"))\n}\n",
            ),
            ("app/build.gradle.kts", "plugins {\n    `java-library`\n}\n"),
            GRADLE_SHARED,
            GRADLE_SOURCE,
            (
                "lone/build.gradle.kts",
                "plugins {\n    `java-library`\n}\n",
            ),
            ("lone/src/main/java/B.java", "class B {}\n"),
        ],
        changes: GRADLE_FAR,
        keeps: &["lone/src/main/java/B.java"],
        ..APP
    },
    Case {
        name: "gradle: a project that a plugin of the build needs",
        files: &[
            (
                "settings.gradle.kts",
                "pluginManagement {\n    includeBuild(\"build-logic\")\n}\nrootProject.name = \"shop\"\ninclude(\":app\", \":shared\", \":lone\")\n",
            ),
            (
                "build-logic/settings.gradle.kts",
                "rootProject.name = \"build-logic\"\n",
            ),
            (
                "build-logic/src/main/kotlin/shop.service.gradle.kts",
                "plugins {\n    id(\"shop.base\")\n}\n",
            ),
            (
                "build-logic/src/main/kotlin/shop.base.gradle.kts",
                "dependencies {\n    add(\"implementation\", project(\":shared\"))\n}\n",
            ),
            (
                "build-logic/src/main/kotlin/shop.other.gradle.kts",
                "dependencies {\n    add(\"implementation\", project(\":lone\"))\n}\n",
            ),
            (
                "app/build.gradle.kts",
                "plugins {\n    id(\"shop.service\")\n}\n",
            ),
            GRADLE_SHARED,
            GRADLE_SOURCE,
            (
                "lone/build.gradle.kts",
                "plugins {\n    `java-library`\n}\n",
            ),
            ("lone/src/main/java/B.java", "class B {}\n"),
        ],
        changes: GRADLE_FAR,
        keeps: &["lone/src/main/java/B.java"],
        ..APP
    },
    Case {
        name: "cargo: settings above a crate",
        files: &[
            ("app/Cargo.toml", cargo!("app", "")),
            ("app/src/lib.rs", "pub fn a() {}\n"),
            ("rust-toolchain.toml", "[toolchain]\nchannel = \"stable\"\n"),
            ("clippy.toml", "too-many-lines-threshold = 90\n"),
            (".rustfmt.toml", "max_width = 90\n"),
        ],
        changes: &["rust-toolchain.toml", "clippy.toml", ".rustfmt.toml"],
        ..APP
    },
    Case {
        name: "cargo: settings of its own hide those above",
        files: &[
            ("app/Cargo.toml", cargo!("app", "")),
            ("app/src/lib.rs", "pub fn a() {}\n"),
            ("app/rust-toolchain", "stable\n"),
            ("rust-toolchain.toml", "[toolchain]\nchannel = \"stable\"\n"),
        ],
        keeps: &["rust-toolchain.toml"],
        ..APP
    },
    Case {
        name: "maven: an artifact named by a property",
        files: &[
            (
                "pom.xml",
                pom!(
                    "shop",
                    "  <packaging>pom</packaging>\n  <properties>\n    <kind>core</kind>\n  </properties>\n  <modules>\n    <module>app</module>\n    <module>lib</module>\n    <module>lone</module>\n  </modules>\n"
                ),
            ),
            (
                "app/pom.xml",
                module!(
                    "app",
                    "",
                    "  <dependencies>\n    <dependency>\n      <groupId>com.example</groupId>\n      <artifactId>lib-${kind}</artifactId>\n      <version>1.0</version>\n    </dependency>\n  </dependencies>\n"
                ),
            ),
            ("lib/pom.xml", module!("lib-core", "", "")),
            ("lib/src/main/java/A.java", "class A {}\n"),
            ("lone/pom.xml", module!("lone", "", "")),
            ("lone/src/main/java/B.java", "class B {}\n"),
        ],
        changes: &["lib/src/main/java/A.java"],
        keeps: &["lone/src/main/java/B.java"],
        ..APP
    },
    Case {
        name: "typescript: a package with another one inside, named in full",
        files: &[
            (
                "package.json",
                r#"{"name": "top", "private": true, "workspaces": ["packages/*", "packages/b/inner/*"]}"#,
            ),
            (
                "packages/a/package.json",
                r#"{"name": "a", "dependencies": {"b": "*"}}"#,
            ),
            (
                "packages/a/tsconfig.json",
                r#"{"include": ["src", "../b/**/*.ts"]}"#,
            ),
            ("packages/b/package.json", r#"{"name": "b"}"#),
            ("packages/b/b.ts", "export const b = 1;\n"),
            ("packages/b/inner/c/package.json", r#"{"name": "c"}"#),
            ("packages/b/inner/c/c.ts", "export const c = 1;\n"),
        ],
        changes: &["packages/b/b.ts", "packages/b/inner/c/c.ts"],
        ..AS_A
    },
    Case {
        name: "ways: files that sources and settings import",
        files: &[
            ("package.json", r#"{"name": "top", "private": true}"#),
            ("app/package.json", r#"{"name": "app"}"#),
            (
                "app/vitest.config.ts",
                "import base from \"../vitest.shared\";\nexport default base;\n",
            ),
            (
                "app/src/a.ts",
                "import { b } from '../../lib/src/b.js';\nexport const a = b;\n",
            ),
            (
                "app/.eslintrc.json",
                r#"{"extends": ["../.eslintrc.base.json"]}"#,
            ),
            (
                "vitest.shared.ts",
                "import { tool } from \"./tools/tool\";\nexport default { tool };\n",
            ),
            ("tools/tool.ts", "export const tool = 1;\n"),
            ("tools/tool/part.ts", "export const part = 1;\n"),
            ("tools/alone.ts", "export const alone = 1;\n"),
            (".eslintrc.base.json", "{}\n"),
            (".eslintrc.other.json", "{}\n"),
            ("lib/package.json", r#"{"name": "lib"}"#),
            ("lib/src/b.ts", "export const b = 1;\n"),
            ("lib/src/c.ts", "export const c = 1;\n"),
        ],
        changes: &[
            "vitest.shared.ts",
            "tools/tool.ts",
            ".eslintrc.base.json",
            "lib/src/b.ts",
            "lib/src/c.ts",
        ],
        keeps: &["tools/alone.ts", ".eslintrc.other.json"],
        ..APP
    },
    Case {
        name: "ways: files that other languages read",
        files: &[
            ("app/Cargo.toml", cargo!("app", "")),
            (
                "app/src/lib.rs",
                "pub const A: &str = include_str!(\"../../texts/a.txt\");\n",
            ),
            ("app/a.h", "#include \"../headers/a.h\"\n"),
            ("app/a.rb", "require_relative \"../ruby/a\"\n"),
            ("app/a.php", "<?php require __DIR__ . '/../php/a.php';\n"),
            ("app/a.sh", ". \"$(dirname \"$0\")/../shell/a.sh\"\n"),
            ("texts/a.txt", "a\n"),
            ("texts/b.txt", "b\n"),
            ("headers/a.h", "#include \"b.h\"\n"),
            ("headers/b.h", "#define B 1\n"),
            ("ruby/a.rb", "A = 1\n"),
            ("php/a.php", "<?php\n"),
            ("shell/a.sh", "true\n"),
        ],
        changes: &[
            "texts/a.txt",
            "headers/a.h",
            "headers/b.h",
            "ruby/a.rb",
            "php/a.php",
            "shell/a.sh",
        ],
        keeps: &["texts/b.txt"],
        ..APP
    },
    Case {
        name: "ways: a file that the command names",
        config: "[tasks.test]\nrun = \"git --version && test -f ../checks/a.json && test ! -f ../out/a > ../log\"\ncache = true\ncwd = \"app\"\n",
        files: &[
            ("app/a.txt", "a\n"),
            ("checks/a.json", "{}\n"),
            ("checks/b.json", "{}\n"),
            (".gitignore", "log\n"),
        ],
        changes: &["checks/a.json"],
        keeps: &["checks/b.json"],
        ..APP
    },
    Case {
        name: "typescript: extends a package that only the top needs",
        files: &[
            (
                "package.json",
                r#"{"name": "top", "private": true, "workspaces": ["packages/*"], "devDependencies": {"@shop/settings": "*"}}"#,
            ),
            ("packages/a/package.json", r#"{"name": "a"}"#),
            (
                "packages/a/tsconfig.json",
                r#"{"extends": "@shop/settings/base.json"}"#,
            ),
            (
                "packages/settings/package.json",
                r#"{"name": "@shop/settings"}"#,
            ),
            (
                "packages/settings/base.json",
                r#"{"compilerOptions": {"strict": true}}"#,
            ),
        ],
        changes: &["packages/settings/base.json"],
        ..IN_A
    },
    Case {
        name: "typescript: paths used by a style and after a colon",
        files: &[
            (
                "app/tsconfig.json",
                r#"{"extends": "../tsconfig.base.json"}"#,
            ),
            (
                "tsconfig.base.json",
                r#"{"compilerOptions": {"baseUrl": ".", "paths": {"@look/*": ["look/*"], ":tools": ["tools/index.ts"], "@lone/*": ["lone/*"]}}}"#,
            ),
            ("app/src/a.scss", "@use \"~@look/a\";\n"),
            (
                "app/src/a.ts",
                "import { a } from \":tools\";\nexport const b = a;\n",
            ),
            ("look/a.scss", "$a: 1px;\n"),
            ("tools/index.ts", "export const a = 1;\n"),
            ("lone/index.ts", "export const a = 1;\n"),
        ],
        changes: &["look/a.scss", "tools/index.ts"],
        keeps: &["lone/index.ts"],
        ..APP
    },
];

const SEEN_FROM_BELOW: &[Case] = &[
    Case {
        name: "typescript: a star between two folders",
        files: &[
            (
                "package.json",
                r#"{"name": "top", "private": true, "workspaces": ["packages/*"]}"#,
            ),
            ("packages/a/package.json", r#"{"name": "a"}"#),
            (
                "packages/a/tsconfig.json",
                r#"{"compilerOptions": {"paths": {"@x/*": ["../*/src"]}}, "include": ["*.ts", "../*/types/*.d.ts"]}"#,
            ),
            ("packages/a/a.ts", "import { b } from \"@x/b\";\n"),
            ("packages/b/package.json", r#"{"name": "b"}"#),
            ("packages/b/src/index.ts", "export const b = 1;\n"),
            ("packages/c/package.json", r#"{"name": "c"}"#),
            ("packages/c/src/index.ts", "export const c = 1;\n"),
            ("packages/c/types/c.d.ts", "declare const c: 1;\n"),
            ("packages/d/package.json", r#"{"name": "d"}"#),
            ("packages/d/src/index.ts", "export const d = 1;\n"),
        ],
        changes: &["packages/b/src/index.ts", "packages/c/types/c.d.ts"],
        keeps: &["packages/d/src/index.ts"],
        ..IN_A
    },
    Case {
        name: "typescript: a star between two folders in settings above",
        files: &[
            ("package.json", r#"{"name": "top", "private": true}"#),
            (
                "tsconfig.base.json",
                r#"{"compilerOptions": {"paths": {"@x/*": ["./packages/*/src"]}}}"#,
            ),
            ("packages/a/package.json", r#"{"name": "a"}"#),
            (
                "packages/a/tsconfig.json",
                r#"{"extends": "../../tsconfig.base.json"}"#,
            ),
            ("packages/a/a.ts", "import { b } from \"@x/b\";\n"),
            ("packages/b/package.json", r#"{"name": "b"}"#),
            ("packages/b/src/index.ts", "export const b = 1;\n"),
            ("packages/c/package.json", r#"{"name": "c"}"#),
            ("packages/c/src/index.ts", "export const c = 1;\n"),
        ],
        changes: &["packages/b/src/index.ts", "tsconfig.base.json"],
        keeps: &["packages/c/src/index.ts"],
        ..IN_A
    },
    Case {
        name: "typescript: sources and types of settings above",
        files: &[
            (
                "app/tsconfig.json",
                r#"{"extends": "../conf/base.json", "compilerOptions": {"types": ["../types/one"]}}"#,
            ),
            ("app/a.ts", "export const a = 1;\n"),
            ("conf/base.json", r#"{"include": ["./inc"]}"#),
            ("conf/inc/a.d.ts", "declare const a: 1;\n"),
            ("conf/out/a.d.ts", "declare const b: 1;\n"),
            ("types/one.d.ts", "declare const one: 1;\n"),
            ("types/two.d.ts", "declare const two: 1;\n"),
        ],
        changes: &["conf/inc/a.d.ts", "types/one.d.ts"],
        keeps: &["conf/out/a.d.ts", "types/two.d.ts"],
        ..APP
    },
    Case {
        name: "typescript: own sources instead of those of settings above",
        files: &[
            (
                "app/tsconfig.json",
                r#"{"extends": "../conf/base.json", "include": ["*.ts"]}"#,
            ),
            ("app/a.ts", "export const a = 1;\n"),
            ("conf/base.json", r#"{"include": ["./inc"]}"#),
            ("conf/inc/a.d.ts", "declare const a: 1;\n"),
        ],
        changes: &["conf/base.json"],
        keeps: &["conf/inc/a.d.ts"],
        ..APP
    },
    Case {
        name: "typescript: sources of settings above without a dot",
        files: &[
            ("app/tsconfig.json", r#"{"extends": "../conf/base.json"}"#),
            ("app/a.ts", "export const a = 1;\n"),
            (
                "conf/base.json",
                r#"{"include": ["inc", "${configDir}/*.ts"]}"#,
            ),
            ("conf/inc/a.d.ts", "declare const a: 1;\n"),
            ("conf/out/a.d.ts", "declare const b: 1;\n"),
        ],
        changes: &["conf/inc/a.d.ts"],
        keeps: &["conf/out/a.d.ts"],
        ..APP
    },
    Case {
        name: "typescript: the next settings above a package without its own",
        files: &[
            ("package.json", r#"{"name": "top", "private": true}"#),
            ("tsconfig.json", r#"{"extends": "./conf/base"}"#),
            (
                "conf/base.json",
                r#"{"compilerOptions": {"paths": {"@x/b": ["../lib/b.ts"]}}}"#,
            ),
            ("conf/other.json", "{}\n"),
            ("lib/b.ts", "export const b = 1;\n"),
            ("app/package.json", r#"{"name": "app"}"#),
            ("app/a.ts", "import { b } from \"@x/b\";\n"),
        ],
        changes: &["tsconfig.json", "conf/base.json", "lib/b.ts"],
        keeps: &["conf/other.json"],
        ..APP
    },
    Case {
        name: "settings that tools look for above",
        files: &[
            ("package.json", r#"{"name": "top", "private": true}"#),
            (
                "eslint.config.js",
                "import rules from \"./rules/own.js\";\nexport default [rules];\n",
            ),
            ("rules/own.js", "export default {};\n"),
            ("rules/package.json", r#"{"name": "rules"}"#),
            ("rules/other.js", "export default {};\n"),
            (
                ".prettierrc",
                "{\"overrides\": [{\"files\": [\"./web/**\"]}], \"a\": [\"web\"]}\n",
            ),
            ("web/package.json", r#"{"name": "web"}"#),
            ("web/a.js", "export const a = 1;\n"),
            ("vitest.config.ts", "export default {};\n"),
            (".editorconfig", "root = true\n"),
            ("ruff.toml", "line-length = 100\n"),
            ("app/package.json", r#"{"name": "app"}"#),
            ("app/a.js", "export const a = 1;\n"),
        ],
        changes: &[
            "eslint.config.js",
            "rules/own.js",
            ".prettierrc",
            "vitest.config.ts",
            ".editorconfig",
        ],
        keeps: &["rules/other.js", "ruff.toml", "web/a.js"],
        ..APP
    },
    Case {
        name: "settings above a folder without a manifest",
        files: &[
            (
                "pyproject.toml",
                "[project]\nname = \"top\"\nversion = \"1\"\n",
            ),
            ("conftest.py", "A = 1\n"),
            (".nvmrc", "24\n"),
            ("app/test_a.py", "def test_a():\n    pass\n"),
        ],
        changes: &["pyproject.toml", "conftest.py"],
        keeps: &[".nvmrc"],
        ..APP
    },
    Case {
        name: "lerna: packages and the lockfile",
        files: &[
            ("package.json", r#"{"name": "top", "private": true}"#),
            (
                "lerna.json",
                r#"{"version": "1.0.0", "packages": ["packages/*"]}"#,
            ),
            ("package-lock.json", "{}\n"),
            (
                "packages/a/package.json",
                r#"{"name": "a", "dependencies": {"b": "^1.0.0"}}"#,
            ),
            (
                "packages/b/package.json",
                r#"{"name": "b", "version": "1.0.0"}"#,
            ),
            ("packages/b/index.js", "module.exports = 1;\n"),
            (
                "packages/c/package.json",
                r#"{"name": "c", "version": "1.0.0"}"#,
            ),
            ("packages/c/index.js", "module.exports = 1;\n"),
        ],
        changes: &["packages/b/index.js", "package-lock.json"],
        keeps: &["packages/c/index.js"],
        ..IN_A
    },
    Case {
        name: "rush: projects and the lockfile",
        files: &[
            (
                "rush.json",
                "{\n  // all projects\n  \"projects\": [\n    {\"packageName\": \"a\", \"projectFolder\": \"packages/a\"},\n    {\"packageName\": \"b\", \"projectFolder\": \"libs/b\"},\n    {\"packageName\": \"c\", \"projectFolder\": \"libs/c\"}\n  ]\n}\n",
            ),
            ("common/config/rush/pnpm-lock.yaml", "lockfileVersion: 9\n"),
            (
                "packages/a/package.json",
                r#"{"name": "a", "dependencies": {"b": "workspace:*"}}"#,
            ),
            (
                "libs/b/package.json",
                r#"{"name": "b", "version": "1.0.0"}"#,
            ),
            ("libs/b/index.js", "module.exports = 1;\n"),
            (
                "libs/c/package.json",
                r#"{"name": "c", "version": "1.0.0"}"#,
            ),
            ("libs/c/index.js", "module.exports = 1;\n"),
        ],
        changes: &["libs/b/index.js", "common/config/rush/pnpm-lock.yaml"],
        keeps: &["libs/c/index.js"],
        ..IN_A
    },
    Case {
        name: "go: a folder of a module",
        files: &[
            ("go.mod", "module shop.example/shop\n\ngo 1.24\n"),
            (
                "app/main.go",
                "package main\n\nimport \"shop.example/shop/price\"\n\nfunc main() { println(price.Price) }\n",
            ),
            (
                "price/price.go",
                "package price\n\nimport \"shop.example/shop/money\"\n\nconst Price = money.One\n",
            ),
            ("price/inner/inner.go", "package inner\n"),
            ("money/money.go", "package money\n\nconst One = 1\n"),
            ("tax/tax.go", "package tax\n"),
        ],
        changes: &["price/price.go", "money/money.go", "go.mod"],
        keeps: &["tax/tax.go", "price/inner/inner.go"],
        ..APP
    },
    Case {
        name: "go: the vendor folder of a workspace",
        files: &[
            ("go.work", "go 1.24\n\nuse ./app\n"),
            (
                "app/go.mod",
                "module shop.example/app\n\ngo 1.24\n\nrequire lib.example/tax v1.0.0\n",
            ),
            ("app/a.go", "package app\n\nimport _ \"lib.example/tax\"\n"),
            ("vendor/modules.txt", "## workspace\n"),
            ("vendor/lib.example/tax/tax.go", "package tax\n"),
        ],
        changes: &["vendor/lib.example/tax/tax.go"],
        ..APP
    },
    Case {
        name: "cargo: vendored sources",
        files: &[
            (
                ".cargo/config.toml",
                "[source.crates-io]\nreplace-with = \"vendored\"\n\n[source.vendored]\ndirectory = \"vendor\"\n",
            ),
            ("vendor/tax/src/lib.rs", "pub const RATE: u32 = 1;\n"),
            (
                "app/Cargo.toml",
                cargo!("app", "\n[dependencies]\ntax = \"1\"\n"),
            ),
            ("app/src/lib.rs", "pub use tax::RATE;\n"),
        ],
        changes: &["vendor/tax/src/lib.rs"],
        ..APP
    },
    Case {
        name: "bundler: the next Gemfile above",
        files: &[
            ("Gemfile", "gemspec\ngem \"till\", path: \"till\"\n"),
            ("Gemfile.lock", "GEM\n"),
            (
                "app/app.gemspec",
                "Gem::Specification.new { |s| s.name = \"app\"; s.add_dependency \"cart\" }\n",
            ),
            (
                "cart/cart.gemspec",
                "Gem::Specification.new do |s|\n  s.add_dependency(\"tax\", \"1\")\nend\n",
            ),
            ("cart/lib/cart.rb", "CART = 1\n"),
            (
                "tax/tax.gemspec",
                "Gem::Specification.new { |s| s.name = \"tax\" }\n",
            ),
            ("tax/lib/tax.rb", "TAX = 1\n"),
            (
                "till/till.gemspec",
                "Gem::Specification.new { |s| s.name = \"till\" }\n",
            ),
            ("till/lib/till.rb", "TILL = 1\n"),
            (
                "mail/mail.gemspec",
                "Gem::Specification.new { |s| s.name = \"mail\" }\n",
            ),
            ("mail/lib/mail.rb", "MAIL = 1\n"),
        ],
        changes: &[
            "Gemfile",
            "Gemfile.lock",
            "cart/lib/cart.rb",
            "tax/lib/tax.rb",
            "till/lib/till.rb",
        ],
        keeps: &["mail/lib/mail.rb"],
        ..APP
    },
    Case {
        name: "bundler: a file seen from the Gemfile",
        files: &[
            (
                "app/Gemfile",
                "eval_gemfile File.expand_path(\"../../Gemfile.shared\", __FILE__)\n",
            ),
            ("Gemfile.shared", "gem \"rake\"\n"),
            ("Gemfile.other", "gem \"rake\"\n"),
        ],
        changes: &["Gemfile.shared"],
        keeps: &["Gemfile.other"],
        ..APP
    },
    Case {
        name: "a link to a file that reads another one",
        files: &[
            ("app/package.json", r#"{"name": "app"}"#),
            ("app/a.js", "module.exports = 1;\n"),
            ("conf/tool.js", "module.exports = require(\"./part.js\");\n"),
            ("conf/part.js", "module.exports = 1;\n"),
            ("conf/other.js", "module.exports = 1;\n"),
        ],
        links: &[("app/tool.config.js", "../conf/tool.js")],
        changes: &["conf/tool.js", "conf/part.js"],
        keeps: &["conf/other.js"],
        ..APP
    },
];

const REACHED_BY_COMMANDS: &[Case] = &[
    Case {
        name: "commands: the folder above",
        config: "[tasks.test]\nrun = \"git -C .. --version\"\ncache = true\ncwd = \"app\"\n",
        files: &[("app/a.txt", "a\n"), (OTHER, "a\n")],
        changes: &[OTHER],
        ..APP
    },
    Case {
        name: "commands: a script that goes to the folder above",
        config: "[tasks.test]\nrun = \"git --version || npm run build\"\ncache = true\ncwd = \"app\"\n",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "scripts": {"build": "npm run js", "js": "cd .. && node tools/build.js"}}"#,
            ),
            (OTHER, "a\n"),
        ],
        changes: &[OTHER],
        ..APP
    },
    Case {
        name: "commands: a script that is not run",
        config: "[tasks.test]\nrun = \"git --version || npm run lint\"\ncache = true\ncwd = \"app\"\n",
        files: &[
            (
                "app/package.json",
                r#"{"name": "app", "scripts": {"build": "cd .. && node tools/build.js", "lint": "eslint ."}}"#,
            ),
            ("tools/build.js", "1;\n"),
        ],
        keeps: &["tools/build.js"],
        ..APP
    },
    Case {
        name: "commands: another package of the workspace",
        config: "[tasks.test]\nrun = \"git --version || cargo test -p b\"\ncache = true\ncwd = \"app\"\n",
        files: &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"app\", \"b\", \"c\"]\n",
            ),
            ("app/Cargo.toml", cargo!("app", "")),
            ("b/Cargo.toml", cargo!("b", "")),
            ("b/src/lib.rs", "pub const B: u32 = 1;\n"),
            ("c/Cargo.toml", cargo!("c", "")),
            ("c/src/lib.rs", "pub const C: u32 = 1;\n"),
        ],
        changes: &["b/src/lib.rs"],
        keeps: &["c/src/lib.rs"],
        ..APP
    },
    Case {
        name: "commands: every package of the workspace",
        config: "[tasks.test]\nrun = \"git --version || cargo test --workspace\"\ncache = true\ncwd = \"app\"\n",
        files: &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\", \"c\"]\n"),
            ("app/Cargo.toml", cargo!("app", "")),
            ("c/Cargo.toml", cargo!("c", "")),
            ("c/src/lib.rs", "pub const C: u32 = 1;\n"),
            (OTHER, "a\n"),
        ],
        changes: &["c/src/lib.rs", OTHER],
        ..APP
    },
    Case {
        name: "commands: settings that choose the files around them",
        config: "[tasks.test]\nrun = \"git --version || tsc -p ../conf/tsconfig.json\"\ncache = true\ncwd = \"app\"\n",
        files: &[
            ("app/a.ts", "export const a = 1;\n"),
            ("conf/tsconfig.json", "{}\n"),
            ("conf/a.ts", "export const a = 1;\n"),
        ],
        changes: &["conf/tsconfig.json", "conf/a.ts"],
        ..APP
    },
    Case {
        name: "cargo: the manifests of every member",
        files: &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"app\", \"crates/*\"]\nexclude = [\"crates/out\"]\n",
            ),
            ("app/Cargo.toml", cargo!("app", "")),
            ("crates/b/Cargo.toml", cargo!("b", "")),
            ("crates/b/src/lib.rs", "pub const B: u32 = 1;\n"),
            ("crates/out/Cargo.toml", cargo!("out", "")),
        ],
        changes: &["crates/b/Cargo.toml"],
        keeps: &["crates/b/src/lib.rs", "crates/out/Cargo.toml"],
        ..APP
    },
    Case {
        name: "go: go.mod and go.sum of every module of the workspace",
        files: &[
            ("go.work", "go 1.24\n\nuse (\n\t./app\n\t./b\n)\n"),
            ("app/go.mod", "module shop.example/app\n\ngo 1.24\n"),
            ("app/a.go", "package app\n"),
            ("b/go.mod", "module shop.example/b\n\ngo 1.24\n"),
            ("b/go.sum", "\n"),
            ("b/b.go", "package b\n"),
            ("c/go.mod", "module shop.example/c\n\ngo 1.24\n"),
        ],
        changes: &["b/go.mod", "b/go.sum"],
        keeps: &["b/b.go", "c/go.mod"],
        ..APP
    },
    Case {
        name: "cargo: parts of a needed crate that only its own tests read",
        files: &[
            ("app/Cargo.toml", cargo!("app", "b = { path = \"../b\" }")),
            (
                "b/Cargo.toml",
                "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\nmembers = [\".\", \"inner\"]\n",
            ),
            (
                "b/src/lib.rs",
                "#![doc = include_str!(\"../GUIDE.md\")]\npub const B: &str = include_str!(\"../tests/used.txt\");\n",
            ),
            ("b/build.rs", "fn main() {}\n"),
            ("b/GUIDE.md", "b\n"),
            ("b/README.md", "b\n"),
            ("b/tests/used.txt", "b\n"),
            ("b/tests/b.rs", "#[test]\nfn b() {}\n"),
            ("b/benches/b.rs", "fn main() {}\n"),
            ("b/examples/b.rs", "fn main() {}\n"),
            ("b/inner/Cargo.toml", cargo!("inner", "")),
            ("b/inner/src/lib.rs", "pub const C: u32 = 1;\n"),
        ],
        changes: &[
            "b/src/lib.rs",
            "b/build.rs",
            "b/GUIDE.md",
            "b/tests/used.txt",
            "b/Cargo.toml",
        ],
        keeps: &[
            "b/README.md",
            "b/tests/b.rs",
            "b/benches/b.rs",
            "b/examples/b.rs",
            "b/inner/src/lib.rs",
        ],
        ..APP
    },
    Case {
        name: "go: parts of a needed module that only its own tests read",
        files: &[
            (
                "app/go.mod",
                "module shop.example/app\n\ngo 1.24\n\nrequire shop.example/b v0.0.0\n\nreplace shop.example/b => ../b\n",
            ),
            ("app/a.go", "package app\n\nimport _ \"shop.example/b\"\n"),
            ("b/go.mod", "module shop.example/b\n\ngo 1.24\n"),
            (
                "b/b.go",
                "package b\n\nimport \"embed\"\n\n//go:embed testdata/page.html\nvar Files embed.FS\n",
            ),
            ("b/b_test.go", "package b\n"),
            ("b/testdata/page.html", "<p>\n"),
            ("b/testdata/other.html", "<p>\n"),
        ],
        changes: &["b/b.go", "b/go.mod", "b/testdata/page.html"],
        keeps: &["b/b_test.go", "b/testdata/other.html"],
        ..APP
    },
    Case {
        name: "ways: a test of another package that the code names",
        files: &[
            ("app/Cargo.toml", cargo!("app", "")),
            ("app/src/lib.rs", "include!(\"../../b/tests/shared.rs\");\n"),
            ("b/Cargo.toml", cargo!("b", "")),
            ("b/src/lib.rs", "\n"),
            ("b/tests/shared.rs", "\n"),
        ],
        changes: &["b/tests/shared.rs"],
        ..APP
    },
];

const NAMED_BY_SETTINGS: &[Case] = &[
    Case {
        name: "npm: paths in parts and settings in a folder that extend",
        files: &[
            ("package.json", "{\"name\": \"top\", \"private\": true}"),
            ("app/package.json", "{\"name\": \"app\"}"),
            (
                "app/src/a.js",
                "const top = resolve(import.meta.dirname, \"../..\");\njoin(__dirname, \"..\", \"..\", \"shared\", \"x.json\");\njoin(top, \"shared/y.json\");\n",
            ),
            (
                "app/conf/lint.json",
                "{\"extends\": \"../../conf/lint.json\"}\n",
            ),
            ("shared/x.json", "1\n"),
            ("shared/y.json", "1\n"),
            ("shared/z.json", "1\n"),
            ("conf/lint.json", "{}\n"),
            ("conf/lone.json", "{}\n"),
        ],
        changes: &["shared/x.json", "shared/y.json", "conf/lint.json"],
        keeps: &["shared/z.json", "conf/lone.json"],
        ..APP
    },
    Case {
        name: "npm: a folder beside the workspace uses its packages",
        files: &[
            (
                "package.json",
                "{\"name\": \"top\", \"private\": true, \"workspaces\": [\"packages/*\"]}",
            ),
            ("package-lock.json", "{}\n"),
            ("packages/b/package.json", "{\"name\": \"b\"}"),
            ("packages/b/index.js", "1;\n"),
            ("packages/c/package.json", "{\"name\": \"c\"}"),
            ("packages/c/index.js", "1;\n"),
            (
                "app/package.json",
                "{\"name\": \"app\", \"dependencies\": {\"b\": \"^1.0.0\"}}",
            ),
        ],
        changes: &["packages/b/index.js", "package-lock.json"],
        keeps: &["packages/c/index.js"],
        ..APP
    },
    Case {
        name: "typescript: settings of the package at the top by its name",
        files: &[
            (
                "package.json",
                "{\"name\": \"top\", \"exports\": {\"./strict\": \"./lib/strict.json\"}}",
            ),
            ("lib/strict.json", "{}\n"),
            ("lib/lone.json", "{}\n"),
            ("plain.json", "{}\n"),
            ("app/package.json", "{\"name\": \"app\"}"),
            (
                "app/tsconfig.json",
                "{\"extends\": [\"top/strict\", \"top/plain.json\"]}",
            ),
        ],
        changes: &["lib/strict.json", "plain.json"],
        keeps: &["lib/lone.json"],
        ..APP
    },
    Case {
        name: "typescript: sources of the next settings above",
        files: &[
            ("package.json", "{\"name\": \"top\", \"private\": true}"),
            (
                "tsconfig.json",
                "{\"include\": [\"types\", \"packages/*/src\"]}",
            ),
            ("types/a.d.ts", "declare const a: 1;\n"),
            ("packages/a/package.json", "{\"name\": \"a\"}"),
            ("packages/b/package.json", "{\"name\": \"b\"}"),
            ("packages/b/src/b.ts", "1;\n"),
            ("lone/a.ts", "1;\n"),
        ],
        changes: &["types/a.d.ts", "packages/b/src/b.ts"],
        keeps: &["lone/a.ts"],
        ..IN_A
    },
    Case {
        name: "cargo: files that the configuration above names",
        files: &[
            (
                ".cargo/config.toml",
                "include = [\"shared.toml\"]\n[target.x86_64-unknown-linux-gnu]\nlinker = \"tools/link.sh\"\nrunner = [\"tools/run.sh\", \"--quiet\"]\n",
            ),
            (
                ".cargo/shared.toml",
                "[build]\nrustflags = [\"-Clink-arg=-Ttools/memory.x\"]\n",
            ),
            ("tools/link.sh", "cc\n"),
            ("tools/run.sh", "exec\n"),
            ("tools/alone.sh", "exec\n"),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n",
            ),
            ("app/src/lib.rs", ""),
        ],
        changes: &[".cargo/shared.toml", "tools/link.sh", "tools/run.sh"],
        keeps: &["tools/alone.sh"],
        ..APP
    },
    Case {
        name: "cargo: sources of the library in another folder",
        files: &[
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n\n[lib]\npath = \"../shared/lib.rs\"\n",
            ),
            ("shared/lib.rs", "mod rate;\n"),
            ("shared/rate.rs", "pub const A: u32 = 1;\n"),
        ],
        changes: &["shared/lib.rs", "shared/rate.rs"],
        ..APP
    },
    Case {
        name: "composer: folders that are loaded by themselves",
        files: &[
            (
                "app/composer.json",
                "{\"autoload\": {\"psr-4\": {\"Shop\\\\\": \"../shared/src\", \"App\\\\\": \"src\"}}}\n",
            ),
            ("shared/src/A.php", "<?php\n"),
            ("lone/A.php", "<?php\n"),
        ],
        changes: &["shared/src/A.php"],
        keeps: &["lone/A.php"],
        ..APP
    },
    Case {
        name: "ways: settings of PHPStan and PHPUnit",
        files: &[
            ("app/composer.json", "{}\n"),
            ("app/phpstan.neon", "includes:\n    - ../base.neon\n"),
            (
                "app/phpunit.xml.dist",
                "<phpunit bootstrap=\"../start.php\" />\n",
            ),
            ("base.neon", "parameters:\n"),
            ("start.php", "<?php\n"),
            ("lone.php", "<?php\n"),
        ],
        changes: &["base.neon", "start.php"],
        keeps: &["lone.php"],
        ..APP
    },
    Case {
        name: "ways: code in Dart, Go and Java",
        files: &[
            ("app/pubspec.yaml", "name: app\n"),
            (
                "app/test/a_test.dart",
                "final a = File('../data/dart.json');\n",
            ),
            (
                "app/a_test.go",
                "package a\n\nvar a = \"../data/go.json\"\n",
            ),
            (
                "app/src/test/java/A.java",
                "class A { String a = \"../data/java.json\"; }\n",
            ),
            ("data/dart.json", "1\n"),
            ("data/go.json", "1\n"),
            ("data/java.json", "1\n"),
            ("data/lone.json", "1\n"),
        ],
        changes: &["data/dart.json", "data/go.json", "data/java.json"],
        keeps: &["data/lone.json"],
        ..APP
    },
    Case {
        name: "go: headers for cgo",
        files: &[
            ("app/go.mod", "module a\n"),
            (
                "app/a.go",
                "package a\n\n// #cgo CFLAGS: -I${SRCDIR}/../include\n// #include \"a.h\"\nimport \"C\"\n",
            ),
            ("include/a.h", "#define A 1\n"),
        ],
        changes: &["include/a.h"],
        ..APP
    },
    Case {
        name: "dart: options of the analyzer above",
        files: &[
            ("app/pubspec.yaml", "name: app\n"),
            ("analysis_options.yaml", "include: rules/strict.yaml\n"),
            ("lone.yaml", "a: 1\n"),
        ],
        changes: &["analysis_options.yaml"],
        keeps: &["lone.yaml"],
        ..APP
    },
    Case {
        name: "dart: a member of the workspace that is not needed",
        files: &[
            (
                "pubspec.yaml",
                "name: top\nworkspace:\n  - app\n  - lone\n  - tax\n",
            ),
            (
                "app/pubspec.yaml",
                "name: app\nresolution: workspace\ndependencies:\n  tax: any\n",
            ),
            ("lone/pubspec.yaml", "name: lone\nresolution: workspace\n"),
            ("lone/lib/lone.dart", "const a = 1;\n"),
            ("tax/pubspec.yaml", "name: tax\nresolution: workspace\n"),
            ("tax/lib/tax.dart", "const a = 1;\n"),
        ],
        changes: &["tax/lib/tax.dart"],
        keeps: &["lone/lib/lone.dart"],
        ..APP
    },
    Case {
        name: "dotnet: files that properties and single quotes name",
        files: &[
            (
                "app/App.csproj",
                "<Project Sdk='Microsoft.NET.Sdk'>\n  <PropertyGroup>\n    <AssemblyOriginatorKeyFile>..\\shop.snk</AssemblyOriginatorKeyFile>\n  </PropertyGroup>\n  <ItemGroup>\n    <ProjectReference Include='../Till/Till.csproj' />\n  </ItemGroup>\n</Project>\n",
            ),
            ("shop.snk", "1\n"),
            ("lone.snk", "1\n"),
            ("Till/Till.csproj", "<Project />\n"),
            ("Till/A.cs", "class A;\n"),
            ("NuGet.Config", "<configuration />\n"),
            (".globalconfig", "is_global = true\n"),
        ],
        changes: &["shop.snk", "Till/A.cs", "NuGet.Config", ".globalconfig"],
        keeps: &["lone.snk"],
        ..APP
    },
    Case {
        name: "gradle: build files between and folders of tools",
        files: &[
            (
                "settings.gradle",
                "include ':goods:app', ':till', ':lone'\ndef till = project(':till')\ntill.projectDir = new File(settingsDir, 'stores/till')\n",
            ),
            ("goods/build.gradle", "subprojects { ext.rate = 1 }\n"),
            (
                "goods/app/build.gradle",
                "dependencies { implementation project(':till') }\n",
            ),
            ("stores/till/build.gradle", "\n"),
            ("stores/till/A.java", "class A {}\n"),
            ("lone/build.gradle", "\n"),
            ("lone/A.java", "class A {}\n"),
            ("config/checkstyle/checkstyle.xml", "<module />\n"),
            ("config/other.xml", "<module />\n"),
        ],
        changes: &[
            "goods/build.gradle",
            "stores/till/A.java",
            "config/checkstyle/checkstyle.xml",
        ],
        keeps: &["lone/A.java", "config/other.xml"],
        at: "goods/app",
        ..APP
    },
    Case {
        name: "gradle: files that a build file or a plugin names from the top",
        files: &[
            (
                "settings.gradle.kts",
                "pluginManagement { includeBuild(\"logic\") }\ninclude(\":app\")\n",
            ),
            ("logic/settings.gradle.kts", ""),
            (
                "logic/src/main/kotlin/shop.base.gradle.kts",
                "val header = rootDir.resolve(\"format/header.kt\")\n",
            ),
            (
                "app/build.gradle.kts",
                "plugins { id(\"shop.base\") }\nval a = rootProject.file(\"rules/a.xml\")\nval b = File(rootDir, \"rules/b.xml\")\n",
            ),
            ("format/header.kt", "// 1\n"),
            ("rules/a.xml", "<a />\n"),
            ("rules/b.xml", "<b />\n"),
            ("rules/c.xml", "<c />\n"),
        ],
        changes: &["format/header.kt", "rules/a.xml", "rules/b.xml"],
        keeps: &["rules/c.xml"],
        ..APP
    },
    Case {
        name: "maven: files of the top and folders of resources",
        files: &[
            (
                "pom.xml",
                "<project><groupId>s</groupId><artifactId>top</artifactId><version>1</version><modules><module>app</module></modules><build><configLocation>${maven.multiModuleProjectDirectory}/rules/checkstyle.xml</configLocation></build></project>\n",
            ),
            (".mvn/maven.config", "-T1\n"),
            ("lombok.config", "a = 1\n"),
            ("rules/checkstyle.xml", "<module />\n"),
            ("rules/lone.xml", "<module />\n"),
            (
                "app/pom.xml",
                "<project><parent><groupId>s</groupId><artifactId>top</artifactId><version>1</version></parent><artifactId>app</artifactId><build><resources><resource><directory>${project.basedir}/../conf</directory></resource></resources></build></project>\n",
            ),
            ("conf/a.properties", "a=1\n"),
        ],
        changes: &[
            "rules/checkstyle.xml",
            ".mvn/maven.config",
            "lombok.config",
            "conf/a.properties",
        ],
        keeps: &["rules/lone.xml"],
        ..APP
    },
    Case {
        name: "python: paths of settings",
        files: &[
            (
                "app/pyproject.toml",
                "[project]\nname = \"app\"\nreadme = \"../README.md\"\n\n[tool.pytest.ini_options]\npythonpath = [\"../lib\"]\n\n[tool.poetry]\npackages = [{include = \"shop\", from = \"../parts\"}]\n\n[tool.hatch.build.targets.wheel.force-include]\n\"../data/a.json\" = \"a.json\"\n",
            ),
            ("app/setup.cfg", "[metadata]\nversion = file: ../VERSION\n"),
            ("README.md", "a\n"),
            ("VERSION", "1\n"),
            ("lib/a.py", "A = 1\n"),
            ("parts/shop/a.py", "A = 1\n"),
            ("data/a.json", "1\n"),
            ("data/b.json", "1\n"),
        ],
        changes: &[
            "README.md",
            "VERSION",
            "lib/a.py",
            "parts/shop/a.py",
            "data/a.json",
        ],
        keeps: &["data/b.json"],
        ..APP
    },
    Case {
        name: "bundler: rules that RuboCop inherits without a dot",
        files: &[
            ("app/app.gemspec", "Gem::Specification.new\n"),
            (".rubocop.yml", "inherit_from: conf/rules.yml\n"),
            ("conf/rules.yml", "AllCops:\n"),
            ("conf/lone.yml", "AllCops:\n"),
        ],
        changes: &[".rubocop.yml", "conf/rules.yml"],
        keeps: &["conf/lone.yml"],
        ..APP
    },
    Case {
        name: "swift: a manifest for one version",
        files: &[
            ("app/Package.swift", "// swift-tools-version:5.9\n"),
            (
                "app/Package@swift-6.swift",
                "let package = Package(name: \"App\", dependencies: [.package(path: \"../shared\")])\n",
            ),
            ("shared/Package.swift", "// swift-tools-version:5.9\n"),
            ("shared/Sources/a.swift", "let a = 1\n"),
        ],
        changes: &["shared/Sources/a.swift"],
        ..APP
    },
    Case {
        name: "links: a manifest behind a link",
        files: &[
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"1.0.0\"\n\n[dependencies]\ntill = { path = \"../till\" }\n",
            ),
            (
                "store/deep/till.toml",
                "[package]\nname = \"till\"\nversion = \"1.0.0\"\n\n[dependencies]\nprice = { path = \"../price\" }\n",
            ),
            ("till/src/lib.rs", "\n"),
            (
                "price/Cargo.toml",
                "[package]\nname = \"price\"\nversion = \"1.0.0\"\n",
            ),
            ("price/src/lib.rs", "\n"),
        ],
        links: &[("till/Cargo.toml", "../store/deep/till.toml")],
        changes: &[
            "till/src/lib.rs",
            "price/src/lib.rs",
            "store/deep/till.toml",
        ],
        ..APP
    },
    Case {
        name: "links: a project file behind a link",
        files: &[
            (
                "app/App.csproj",
                "<Project><ItemGroup><ProjectReference Include=\"../till/till.csproj\" /></ItemGroup></Project>\n",
            ),
            ("old/a.csproj", "<Project />\n"),
            ("till/Till.cs", "class A;\n"),
        ],
        links: &[("till/till.csproj", "../old/a.csproj")],
        changes: &["till/Till.cs", "old/a.csproj"],
        ..APP
    },
    Case {
        name: "npm: a script for releases names another package",
        files: &[
            (
                "package.json",
                "{\"name\": \"top\", \"private\": true, \"workspaces\": [\"app\", \"www\"]}",
            ),
            (
                "app/package.json",
                "{\"name\": \"app\", \"scripts\": {\"prepack\": \"node ../www/skills.js\", \"test\": \"node a.js\"}}",
            ),
            ("app/a.js", "1;\n"),
            ("www/package.json", "{\"name\": \"www\"}"),
            ("www/skills.js", "1;\n"),
        ],
        changes: &["package.json"],
        keeps: &["www/skills.js"],
        ..APP
    },
];

const ALL: &[&[Case]] = &[
    NAMED_BY_SETTINGS,
    SWIFT,
    PATCHES,
    NPM,
    CARGO,
    GO,
    DART,
    GRADLE,
    MAVEN,
    RUBY,
    PHP,
    PYTHON,
    NET,
    CMAKE,
    TYPESCRIPT,
    LINKS,
    MORE,
    PLACES,
    ON_THE_WAY,
    NAMED_FROM_THE_TOP,
    SEEN_FROM_BELOW,
    REACHED_BY_COMMANDS,
];

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn rasp(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    let _ = command
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .env_remove("FAR_SHARED");
    command
}

fn run(dir: &Path, args: &[&str]) -> String {
    let out = rasp(dir, args).output().unwrap();
    text(&out.stdout) + &text(&out.stderr)
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.email=dev@example.com", "-c", "user.name=Dev"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn change(dir: &Path, path: &str) {
    let before = std::fs::read_to_string(dir.join(path)).unwrap_or_default();
    write(dir, path, &(before + "\n"));
}

#[cfg(unix)]
fn link(dir: &Path, path: &str, target: &str) {
    std::os::unix::fs::symlink(target, dir.join(path)).unwrap();
}

#[cfg(not(unix))]
fn link(_: &Path, _: &str, _: &str) {}

fn is_cached(said: &str, id: &str) -> bool {
    let mut lines = said.lines();
    let line = lines.find(|line| line.split_whitespace().nth(1) == Some(id));
    line.unwrap_or_else(|| panic!("no line for {id} in:\n{said}"))
        .ends_with("cached")
}

fn project(files: &[File]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    for (path, content) in files {
        write(dir.path(), path, content);
    }
    dir
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Above,
    Inside,
    WithoutGit,
}

fn other(case: &Case) -> String {
    Path::new(case.root)
        .join(OTHER)
        .to_string_lossy()
        .replace('\\', "/")
}

fn set_up(case: &Case, place: Place) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path();
    let root = top.join(case.root);
    std::fs::create_dir_all(&root).unwrap();
    if place != Place::WithoutGit {
        git(&root, &["init", "-q", "-b", "main"]);
    }
    write(top, &other(case), "other\n");
    for (path, content) in case.files {
        write(top, path, content);
    }
    for (path, target) in case.links {
        link(top, path, target);
    }
    let task = "[tasks.test]\nrun = \"git --version\"\ncache = true\n";
    match place {
        Place::Inside | Place::WithoutGit => write(&top.join(case.at), "rasp.toml", task),
        Place::Above if case.config.is_empty() => {
            let inner = Path::new(case.at).strip_prefix(case.root).unwrap();
            let inner = inner.to_string_lossy().replace('\\', "/");
            write(&root, "rasp.toml", &format!("{task}cwd = \"{inner}\"\n"));
        }
        Place::Above => write(&root, "rasp.toml", case.config),
    }
    if place != Place::WithoutGit {
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-qm", "start"]);
    }
    dir
}

struct Row {
    case: &'static str,
    file: String,
    want: &'static str,
    found: &'static str,
}

fn said(case: &Case, dir: &Path) -> &'static str {
    let id = if case.config.contains("workspaces") {
        "test#a"
    } else {
        "test"
    };
    if is_cached(&run(dir, &["run", "test"]), id) {
        "cached"
    } else {
        "ran"
    }
}

fn measure(case: &Case, place: Place) -> Vec<Row> {
    let dir = set_up(case, place);
    let top = dir.path();
    let start = match place {
        Place::Above => top.join(case.root),
        Place::Inside | Place::WithoutGit => top.join(case.at),
    };
    let row = |file: String, want, found| Row {
        case: case.name,
        file,
        want,
        found,
    };
    let other = other(case);
    let mut keeps = case.keeps.to_vec();
    if !case.changes.contains(&other.as_str()) {
        keeps.push(&other);
    }
    let changes = case.changes.iter().map(|file| (*file, "ran"));
    let keeps = keeps.into_iter().map(|file| (file, "cached"));
    let mut rows = vec![row(
        "(nothing, first run)".to_owned(),
        "ran",
        said(case, &start),
    )];
    for (file, want) in changes.chain(keeps) {
        if said(case, &start) == "ran" && said(case, &start) == "ran" {
            rows.push(row("(nothing, second run)".to_owned(), "cached", "ran"));
            break;
        }
        change(top, file);
        rows.push(row(file.to_owned(), want, said(case, &start)));
    }
    rows
}

fn table(place: Place) -> Vec<Row> {
    let cases: Vec<&Case> = ALL
        .iter()
        .flat_map(|group| group.iter())
        .filter(|case| cfg!(unix) || case.links.is_empty())
        .filter(|case| place == Place::Above || case.config.is_empty())
        .filter(|case| place != Place::WithoutGit || case.name != "place: files that git ignores")
        .collect();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for cases in cases.chunks(cases.len().div_ceil(threads)) {
            workers.push(scope.spawn(move || {
                let rows = cases.iter().flat_map(|case| measure(case, place));
                rows.collect::<Vec<Row>>()
            }));
        }
        let mut rows = Vec::new();
        for worker in workers {
            rows.extend(worker.join().unwrap());
        }
        rows
    })
}

fn aligned(rows: &[Row]) -> String {
    let case = rows.iter().map(|row| row.case.len()).max().unwrap_or(0);
    let file = rows.iter().map(|row| row.file.len()).max().unwrap_or(0);
    let lines = rows.iter().map(|row| {
        format!(
            "{:case$}  {:file$}  {:6}  (must be {})\n",
            row.case, row.file, row.found, row.want
        )
    });
    lines.collect()
}

fn check(place: Place) {
    let mut rows = table(place);
    let all = rows.len();
    rows.retain(|row| row.want != row.found);
    assert!(
        rows.is_empty(),
        "{} of {all} are wrong:\n{}",
        rows.len(),
        aligned(&rows)
    );
}

#[test]
fn a_task_runs_again_when_a_far_file_of_its_package_changes() {
    check(Place::Above);
}

#[test]
fn a_project_follows_far_files_when_its_settings_lie_in_the_folder_of_the_package() {
    check(Place::Inside);
}

#[test]
fn a_package_follows_far_files_in_a_folder_without_git() {
    check(Place::WithoutGit);
}

fn keys(dir: &Path) -> BTreeMap<String, String> {
    let said = run(dir, &["plan", "test", "--json"]);
    let plan: serde_json::Value =
        serde_json::from_str(&said).unwrap_or_else(|error| panic!("{error}: {said}"));
    let nodes = plan["nodes"].as_array().unwrap();
    nodes
        .iter()
        .map(|node| {
            let id = node["id"].as_str().unwrap().to_owned();
            (id, node["key"].as_str().unwrap_or_default().to_owned())
        })
        .collect()
}

#[test]
fn the_plan_gives_another_key_after_a_far_change() {
    let mut wrong = Vec::new();
    for case in [&SWIFT[0], &PATCHES[0], &NPM[1], &CARGO[0], &GO[0]] {
        let dir = set_up(case, Place::Above);
        let top = dir.path();
        let mut before = keys(top);
        assert!(before.values().all(|key| !key.is_empty()), "{before:?}");
        for (file, same) in case
            .changes
            .iter()
            .map(|file| (*file, false))
            .chain([(OTHER, true)])
        {
            change(top, file);
            let after = keys(top);
            if (before == after) != same {
                wrong.push(format!("{}: {file}", case.name));
            }
            before = after;
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

const MIXED: &[File] = &[
    (
        "package.json",
        r#"{"name": "shop", "private": true, "workspaces": ["packages/*"], "patchedDependencies": {"left@1.0.0": "patches/left@1.0.0.patch"}}"#,
    ),
    ("bun.lock", "{\n  \"lockfileVersion\": 1,\n}\n"),
    (
        "packages/a/package.json",
        r#"{"name": "a", "version": "1.0.0", "dependencies": {"left": "1.0.0"}}"#,
    ),
    (
        "packages/b/package.json",
        r#"{"name": "b", "version": "1.0.0", "dependencies": {"a": "workspace:*"}}"#,
    ),
    (
        "packages/c/package.json",
        r#"{"name": "c", "version": "1.0.0"}"#,
    ),
    (
        "packages/c/Package.swift",
        swift!("", r#".package(path: "../../native"),"#),
    ),
    (
        "packages/d/package.json",
        r#"{"name": "d", "version": "1.0.0", "dependencies": {"two": "file:../../two"}}"#,
    ),
    (
        "packages/e/package.json",
        r#"{"name": "e", "version": "1.0.0"}"#,
    ),
    ("patches/left@1.0.0.patch", PATCH),
    ("native/Package.swift", swift!("", "")),
    ("native/Sources/Native/a.swift", "public let a = 1\n"),
    ("two/package.json", r#"{"name": "two", "version": "1.0.0"}"#),
    ("two/index.js", "module.exports = 2;\n"),
    (
        "rasp.toml",
        "[tasks.test]\nrun = \"git --version\"\ncache = true\nworkspaces = true\n",
    ),
];

#[test]
fn affected_selects_the_packages_that_are_built_from_a_far_file() {
    let mut wrong = Vec::new();
    for (file, packages) in [
        (
            "patches/left@1.0.0.patch",
            &["test#a", "test#b", "test#c", "test#d", "test#e"][..],
        ),
        ("native/Sources/Native/a.swift", &["test#c"]),
        ("native/Sources/Native/new.swift", &["test#c"]),
        ("two/index.js", &["test#d"]),
        ("packages/a/new.js", &["test#a", "test#b"]),
    ] {
        let dir = project(MIXED);
        let root = dir.path();
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "start"]);
        change(root, file);
        let said = run(root, &["run", "test", "--affected=HEAD"]);
        let mut found: Vec<&str> = said
            .lines()
            .filter_map(|line| line.split_whitespace().nth(1))
            .filter(|id| id.starts_with("test#"))
            .collect();
        found.sort_unstable();
        if found != packages {
            wrong.push(format!("{file}: {found:?}, must be {packages:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[cfg(unix)]
#[test]
fn the_outputs_of_a_task_do_not_disturb_when_the_folder_above_counts() {
    let dir = project(&[
        ("app/Package.swift", swift!("", r#".package(path: ".."),"#)),
        ("Package.swift", swift!("", "")),
        ("Sources/Top/a.swift", "public let a = 1\n"),
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"mkdir -p dist && echo made > dist/a\"\ncache = true\ncwd = \"app\"\noutputs = [\"dist/**\"]\n",
        ),
    ]);
    let root = dir.path();
    let again = || is_cached(&run(root, &["run", "test"]), "test");
    assert!(!again());
    assert!(again());
    std::fs::remove_dir_all(root.join("app/dist")).unwrap();
    assert!(again());
    let made = std::fs::read_to_string(root.join("app/dist/a")).unwrap();
    assert_eq!(made, "made\n");
    assert!(again());
    change(root, "Sources/Top/a.swift");
    assert!(!again());
    assert!(again());
}

#[test]
fn packages_that_need_each_other_come_to_an_end() {
    let circle: Vec<&Case> = ALL
        .iter()
        .flat_map(|group| group.iter())
        .filter(|case| case.name.ends_with("a circle"))
        .collect();
    assert_eq!(circle.len(), 2);
    for case in circle {
        let dir = set_up(case, Place::Above);
        let mut child = rasp(dir.path(), &["run", "test"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if start.elapsed() > Duration::from_mins(1) {
                child.kill().unwrap();
                panic!("{} does not end", case.name);
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(status.success(), "{}: {status}", case.name);
    }
}

#[test]
fn a_path_that_cannot_be_worked_out_runs_the_task_every_time_and_says_why() {
    let dir = project(&[
        (
            "app/Package.swift",
            swift!(
                "func folder(for name: String) -> String {\n    \"../\" + name.lowercased()\n}\n",
                r#".package(path: folder(for: "x")),"#
            ),
        ),
        ("x/Package.swift", swift!("", "")),
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"git --version\"\ncache = true\ncwd = \"app\"\n",
        ),
    ]);
    for _ in 0..3 {
        let said = run(dir.path(), &["run", "test"]);
        assert!(!is_cached(&said, "test"), "{said}");
        assert!(said.contains("Package.swift"), "{said}");
    }
}

#[test]
fn a_path_after_a_name_that_is_not_known_runs_the_task_every_time() {
    for (path, text) in [
        (
            "app/Package.swift",
            swift!(
                "let packageDir = lookUp()",
                r#".package(path: "\(packageDir)/../shared"),"#
            ),
        ),
        (
            "app/settings.gradle",
            "def libs = findProperty('libs')\nincludeBuild(\"$libs/shared\")\n",
        ),
    ] {
        let dir = project(&[
            (path, text),
            ("shared/a.txt", "1\n"),
            (
                "rasp.toml",
                "[tasks.test]\nrun = \"git --version\"\ncache = true\ncwd = \"app\"\n",
            ),
        ]);
        for _ in 0..2 {
            let said = run(dir.path(), &["run", "test"]);
            assert!(!is_cached(&said, "test"), "{said}");
            assert!(said.contains("cannot be worked out"), "{said}");
        }
    }
}

#[test]
fn a_workspace_without_git_counts_the_patches_at_its_top() {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in [
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"git --version\"\ncache = true\ncwd = \"packages/a\"\n",
        ),
        (
            "package.json",
            r#"{"name": "top", "workspaces": ["packages/*"], "pnpm": {"patchedDependencies": {"left@1.0.0": "patches/left.patch"}}}"#,
        ),
        (
            "packages/a/package.json",
            r#"{"name": "a", "dependencies": {"left": "1.0.0"}}"#,
        ),
        ("patches/left.patch", "1\n"),
    ] {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    assert!(!is_cached(&run(dir.path(), &["run", "test"]), "test"));
    assert!(is_cached(&run(dir.path(), &["run", "test"]), "test"));
    std::fs::write(dir.path().join("patches/left.patch"), "2\n").unwrap();
    assert!(!is_cached(&run(dir.path(), &["run", "test"]), "test"));
}

#[test]
fn the_key_is_the_same_in_another_checkout() {
    let found: Vec<BTreeMap<String, String>> = ["a", "z/node_modules/m"]
        .into_iter()
        .map(|place| {
            let dir = tempfile::tempdir().unwrap();
            let top = dir.path().join(place);
            for (path, text) in [
                (
                    "m/rasp.toml",
                    "[tasks.test]\nrun = \"git --version\"\ncache = true\ncwd = \"app\"\n",
                ),
                (
                    "m/app/package.json",
                    r#"{"name": "app", "dependencies": {"b": "file:../b", "c": "file:../../c"}}"#,
                ),
                ("m/b/package.json", r#"{"name": "b"}"#),
                ("c/package.json", r#"{"name": "c"}"#),
            ] {
                let path = top.join(path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            let root = top.join("m");
            let first = keys(&root);
            std::fs::write(top.join("c/index.js"), "1\n").unwrap();
            let second = keys(&root);
            assert_ne!(first, second, "{place}");
            second
        })
        .collect();
    assert_eq!(found.first(), found.last());
}

#[cfg(unix)]
#[test]
fn a_pipe_among_the_sources_does_not_stop_rasp() {
    let dir = project(&[
        ("app/tsconfig.json", r#"{"extends": "../tsconfig.json"}"#),
        (
            "tsconfig.json",
            r#"{"compilerOptions": {"baseUrl": ".", "paths": {"@shared/*": ["shared/*"]}}}"#,
        ),
        ("shared/a.ts", "1\n"),
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"git --version\"\ncache = true\ncwd = \"app\"\n",
        ),
    ]);
    let made = Command::new("mkfifo")
        .arg(dir.path().join("app/x.ts"))
        .status();
    assert!(made.unwrap().success());
    let said = run(dir.path(), &["run", "test"]);
    assert!(said.contains("1 passed"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_link_behind_a_link_is_followed_where_it_leads_to_something_new() {
    let dir = project(&[
        ("app/a.txt", "1\n"),
        ("left/a.txt", "1\n"),
        ("far/a.txt", "1\n"),
        ("left/node_modules/big/a.txt", "1\n"),
        ("store/node_modules/tool/a.txt", "1\n"),
        ("other/a.txt", "1\n"),
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"git --version\"\ncache = true\ncwd = \"app\"\n",
        ),
    ]);
    let link = |target: &str, at: &str| {
        std::os::unix::fs::symlink(target, dir.path().join(at)).unwrap();
    };
    link("../left", "app/left");
    link("../far", "left/far");
    link("../left", "far/back");
    link("..", "far/top");
    link("../store/node_modules/tool", "left/tool");
    let again = |path: &str| {
        write(dir.path(), path, "2\n");
        !is_cached(&run(dir.path(), &["run", "test"]), "test")
    };
    assert!(!is_cached(&run(dir.path(), &["run", "test"]), "test"));
    assert!(is_cached(&run(dir.path(), &["run", "test"]), "test"));
    assert!(again("left/a.txt"));
    assert!(again("far/a.txt"));
    assert!(!again("store/node_modules/tool/a.txt"));
    assert!(!again("other/a.txt"));
}

const IN_APP: &str = "[tasks.test]\nrun = \"git --version\"\ncache = true\ncwd = \"app\"\n";

fn libraries(count: usize) -> tempfile::TempDir {
    let dir = project(&[
        (
            "package.json",
            r#"{"name": "o", "private": true, "workspaces": ["libs/*"]}"#,
        ),
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"git --version\"\nworkspaces = true\ncache = true\n",
        ),
    ]);
    let all: Vec<String> = (0..count)
        .map(|at| format!("\"@o/s{at:03}\": [\"libs/s{at:03}/src/index.ts\"]"))
        .collect();
    let base = format!(
        "{{\"compilerOptions\": {{\"baseUrl\": \".\", \"paths\": {{{}}}}}}}",
        all.join(", ")
    );
    write(dir.path(), "tsconfig.base.json", &base);
    for at in 0..count {
        let folder = format!("libs/s{at:03}");
        let imports: String = (at + 1..count.min(at + 4))
            .map(|other| format!("import {{ a{other} }} from \"@o/s{other:03}\";\n"))
            .collect();
        let files = [
            ("package.json", format!("{{\"name\": \"@o/s{at:03}\"}}")),
            (
                "tsconfig.json",
                "{\"extends\": \"../../tsconfig.base.json\"}".to_owned(),
            ),
            (
                "src/index.ts",
                format!("{imports}export const a{at} = {at};\n"),
            ),
        ];
        for (name, content) in files {
            write(dir.path(), &format!("{folder}/{name}"), &content);
        }
    }
    dir
}

#[test]
fn many_libraries_that_import_each_other_by_alias_are_planned_soon() {
    let few = libraries(50);
    let many = libraries(400);
    let time = |dir: &Path| {
        let times = (0..3).map(|_| {
            let start = Instant::now();
            drop(run(dir, &["plan", "test"]));
            start.elapsed()
        });
        times.min().unwrap()
    };
    let (small, large) = (time(few.path()), time(many.path()));
    let most = small * 40 + Duration::from_secs(1);
    assert!(large < most, "50 took {small:?}, 400 took {large:?}");
}

#[test]
fn a_library_runs_again_when_one_that_it_imports_by_alias_changes() {
    let dir = libraries(6);
    drop(run(dir.path(), &["run", "test"]));
    let said = run(dir.path(), &["run", "test"]);
    assert!(said.contains("6 cached"), "{said}");
    write(
        dir.path(),
        "libs/s003/src/index.ts",
        "export const a3 = 2;\n",
    );
    let before = keys(dir.path());
    write(
        dir.path(),
        "libs/s003/src/index.ts",
        "export const a3 = 3;\n",
    );
    let after = keys(dir.path());
    let changed: Vec<&String> = before
        .iter()
        .filter(|(id, key)| after.get(*id) != Some(*key))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(changed.len(), 4, "{changed:?}");
}

#[test]
fn a_workspace_above_that_cannot_be_read_leaves_the_task_in_the_cache() {
    let nx: &[File] = &[
        ("nx.json", "{}\n"),
        ("package.json", "{\"name\": \"top\", \"private\": true}\n"),
        ("app/package.json", "{\"name\": \"app\"}\n"),
        (
            "libs/a/project.json",
            "{\n  // a comment\n  \"name\": \"a\"\n}\n",
        ),
    ];
    let cargo: &[File] = &[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"libs/*\", \"app\"]\n",
        ),
        ("libs/a/Cargo.toml", "[package\n"),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        ),
    ];
    for files in [nx, cargo] {
        let dir = project(files);
        write(dir.path(), "app/a.txt", "1\n");
        write(dir.path(), "rasp.toml", IN_APP);
        drop(run(dir.path(), &["run", "test"]));
        let said = run(dir.path(), &["run", "test"]);
        assert!(is_cached(&said, "test"), "{said}");
        write(dir.path(), "tsconfig.base.json", "{}\n");
        let said = run(dir.path(), &["run", "test"]);
        assert!(!is_cached(&said, "test"), "{said}");
    }
}

#[test]
fn settings_of_gradle_above_that_cannot_be_worked_out_leave_the_task_in_the_cache() {
    let dir = project(&[
        (
            "android/settings.gradle",
            "pluginManagement {\n    includeBuild(\"${settings.ext.flutterSdkPath}/packages/flutter_tools/gradle\")\n}\ninclude ':app'\n",
        ),
        (
            "android/app/build.gradle",
            "apply plugin: 'com.android.application'\n",
        ),
        (
            "rasp.toml",
            "[tasks.test]\nrun = \"git --version\"\ncache = true\ncwd = \"android/app\"\n",
        ),
    ]);
    drop(run(dir.path(), &["run", "test"]));
    let said = run(dir.path(), &["run", "test"]);
    assert!(is_cached(&said, "test"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_path_from_the_root_counts_only_in_the_repository_and_beside_it() {
    let outer = tempfile::tempdir().unwrap();
    let top = outer.path().canonicalize().unwrap();
    let dir = top.join("repository");
    for folder in ["repository/app", "repository/inner", "beside"] {
        write(&top, &format!("{folder}/a.txt"), "1\n");
    }
    git(&dir, &["init", "-q", "-b", "main"]);
    write(&dir, "rasp.toml", IN_APP);
    let is_kept = || {
        drop(run(&dir, &["run", "test"]));
        is_cached(&run(&dir, &["run", "test"]), "test")
    };
    let home = std::env::home_dir().unwrap();
    let temporary = std::env::temp_dir();
    let folders = ["/", "/tmp", "/usr", "/opt", "/etc", "/var"].map(Path::new);
    for folder in folders.into_iter().chain([&*home, &*temporary]) {
        let folder = folder.display();
        let settings = format!(
            "include(\":a\")\nproject(\":a\").projectDir = file(\"{folder}\")\nincludeBuild(\"{folder}\")\n"
        );
        write(&dir, "app/settings.gradle", &settings);
        assert!(is_kept(), "{folder}");
    }
    for folder in ["repository/inner", "beside"] {
        let far = top.join(folder);
        let settings = format!("includeBuild(\"{}\")\n", far.display());
        write(&dir, "app/settings.gradle", &settings);
        assert!(is_kept(), "{folder}");
        write(&far, "a.txt", &format!("{folder}\n"));
        let said = run(&dir, &["run", "test"]);
        assert!(!is_cached(&said, "test"), "{folder}: {said}");
    }
}

#[test]
fn a_variable_that_only_a_file_above_reads_runs_the_task_again() {
    let dir = project(&[
        ("package.json", r#"{"name": "top", "private": true}"#),
        ("app/package.json", r#"{"name": "app"}"#),
        (
            "app/a.js",
            "const a = require(\"../tools/a.js\");\nmodule.exports = a;\n",
        ),
        ("tools/a.js", "module.exports = process.env.SHOP_MODE;\n"),
        (
            "babel.config.js",
            "module.exports = { mode: process.env.SHOP_STYLE };\n",
        ),
        ("rasp.toml", IN_APP),
    ]);
    let cached = |name: &str, value: &str| {
        let mut command = rasp(dir.path(), &["run", "test"]);
        let output = command.env(name, value).output().unwrap();
        is_cached(&text(&output.stdout), "test")
    };
    assert!(!cached("SHOP_OTHER", "1"));
    assert!(cached("SHOP_OTHER", "2"));
    assert!(!cached("SHOP_MODE", "1"));
    assert!(cached("SHOP_MODE", "1"));
    assert!(!cached("SHOP_MODE", "2"));
    assert!(!cached("SHOP_STYLE", "1"));
    assert!(cached("SHOP_STYLE", "1"));
}
