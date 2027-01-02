# A cached task runs again when something far away changes that its package is built from

Branch `far-folders-in-0-1-11`, built on 26a947d66 (origin/release-0.1.11).

## What was wrong

A task with `cache = true` knew only the files of its own folder and, with `workspaces`, the packages of its workspace. Everything else that a manifest names was not in the key: a local Swift package, a patch file, `file:` and `link:` packages, path dependencies of Cargo, Go, Dart, Ruby, PHP, Python and .NET, an included Gradle build, a Maven parent, a `tsconfig.json` that is extended. After a change there rasp said `cached` and gave the old result. A task with `cwd` inside a workspace did not even know the other packages of the workspace.

With the released 0.1.10, 557 of 1063 steps of the table below gave the old result. Now it is none. `rasp plan` gave the same key after such a change, and `--affected` selected no package for a patch, a local Swift package or a `file:` folder.

## What changed

- The branch stands on commit 9abac4f3 of `wip-right-answers-in-0-1-11` ("Count every folder that a manifest names in cached tasks"), unchanged. Its reader `src/workspaces/far.rs` is replaced by the folder `src/workspaces/far/`, and its tests are kept as they are and pass. Merge that branch first or this one alone; this one holds everything of that commit.
- `src/workspaces/far/manifests.rs` reads one kind of manifest per function. A new manifest is one line in the table `BY_NAME` or `BY_END`.
- `src/workspaces/far/code.rs` reads manifests that are code (Swift, Gradle, Ruby, Elixir, Zig): constants, joined texts, texts with a variable inside, calls over several lines, comments. Every text that leads out of the folder counts, even when its use is not understood.
- `src/workspaces/far/above.rs` looks at what the folders above decide for a package: the workspace, patches and overrides, `Directory.Build.props`, `[workspace.dependencies]`, `.cargo/config.toml`, `go.work`, Gradle settings, pub and uv workspaces, modules of a Maven parent.
- `src/pipeline/mod.rs` follows these folders over every step. Each folder is visited once, so circles end. A far folder counts by content with the rules of the own folder: `.gitignore`, `outputs` and the patterns of `inputs`. It may lie outside of the repository; outside of any repository the usual build folders (`node_modules`, `.build`, `target` and so on) are left out by name.
- Files that change while the task runs are noticed in far folders too, and `--affected` counts them.
- When a Swift or Gradle manifest names a folder in a way that cannot be worked out, the task runs every time and says why: `! test is not cached: app/Package.swift names a folder in a way that cannot be worked out, so what the package is built from is not known`.
- `site/src/pages/docs/pipelines.astro` says what counts and what is not seen.

## Decisions

- Patches and overrides at the top of a JavaScript workspace count for every package below it, because a patch can reach a package through other packages from the registry. `--affected` selects all of them too.
- A task with `inputs` applies its patterns to far folders as it already did to workspace packages. Single far files (patches, parent manifests, shared settings) always count. The reason "cannot be worked out" is given only for tasks without `inputs`.
- `fmt`, `spell`, `loc` and `env` do not read far folders, because their result does not depend on them.
- Folders found through the `paths` of a `tsconfig.json` or through `go.work` count only when a source file or a `go.mod` uses their name. Otherwise every change in a repository would run every task.
- Podfiles, Gemfiles and `mix.exs` with a path that cannot be worked out do not stop the cache: nearly every React Native project has such a Podfile. Every path in them that can be read counts.
- A folder above the repository counts only when it holds the same kind of manifest. Otherwise the task runs and says so.
- `rasp watch` runs no tasks, so there was nothing to repair there.

## Table: before and after

Each far file is changed alone, then the task runs. Half of the steps have `rasp.toml` at the top and a task with `cwd` or `workspaces`, the other half have `rasp.toml` inside the folder of the package. "Stale" means that rasp said `cached` although the file had changed. Where the case has one, an unrelated file was changed as well, and the task stayed cached in both versions.

| Case | Far files changed, one at a time | Stale in 0.1.10 | Stale now |
|---|---|---|---|
| swift: path | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `shared/Sources/Shared/new.swift` | 6 of 6 | 0 of 6 |
| swift: name and path | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `shared/Sources/Shared/new.swift` | 6 of 6 | 0 of 6 |
| swift: a constant and a text | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `shared/Sources/Shared/new.swift` | 6 of 6 | 0 of 6 |
| swift: a constant inside a text | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `shared/Sources/Shared/new.swift` | 6 of 6 | 0 of 6 |
| swift: a call over several lines | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `shared/Sources/Shared/new.swift` | 6 of 6 | 0 of 6 |
| swift: the folder of the package | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `shared/Sources/Shared/new.swift` | 6 of 6 | 0 of 6 |
| swift: a variable of the environment or a text | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `shared/Sources/Shared/new.swift` | 6 of 6 | 0 of 6 |
| swift: a variable of the context or a text | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `shared/Sources/Shared/new.swift` | 6 of 6 | 0 of 6 |
| swift: two steps | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `base/Package.swift` and 1 more | 8 of 8 | 0 of 8 |
| swift: a circle | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `shared/Sources/Shared/new.swift` | 6 of 6 | 0 of 6 |
| swift: an example of the package above | `Package.swift`, `Sources/Top/a.swift`, `other/a.txt` | 6 of 6 | 0 of 6 |
| swift: a package in a comment | none: an unrelated file | stays cached | stays cached |
| bun patch: workspaces | `patches/left@1.0.0.patch` | 1 of 1 | 0 of 1 |
| bun patch: cwd | `patches/left@1.0.0.patch` | 2 of 2 | 0 of 2 |
| pnpm patch: workspaces | `patches/left@1.0.0.patch` | 1 of 1 | 0 of 1 |
| pnpm patch: cwd | `patches/left@1.0.0.patch` | 2 of 2 | 0 of 2 |
| pnpm-workspace.yaml patch: workspaces | `patches/left@1.0.0.patch` | 1 of 1 | 0 of 1 |
| pnpm-workspace.yaml patch: cwd | `patches/left@1.0.0.patch` | 2 of 2 | 0 of 2 |
| yarn patch ~/: workspaces | `.yarn/patches/left.patch` | 1 of 1 | 0 of 1 |
| yarn patch ~/: cwd | `.yarn/patches/left.patch` | 2 of 2 | 0 of 2 |
| yarn patch ./: workspaces | `.yarn/patches/left.patch` | 1 of 1 | 0 of 1 |
| yarn patch ./: cwd | `.yarn/patches/left.patch` | 2 of 2 | 0 of 2 |
| yarn patch as a dependency: cwd | `.yarn/patches/left.patch` | 2 of 2 | 0 of 2 |
| patch-package: workspaces | `patches/left+1.0.0.patch` | 1 of 1 | 0 of 1 |
| patch-package: cwd | `patches/left+1.0.0.patch`, `patches/new+1.0.0.patch` | 4 of 4 | 0 of 4 |
| patch-package --patch-dir: workspaces | `fixes/left+1.0.0.patch` | 1 of 1 | 0 of 1 |
| patch-package --patch-dir: cwd | `fixes/left+1.0.0.patch` | 2 of 2 | 0 of 2 |
| npm workspace: cwd | `packages/b/package.json`, `packages/b/index.js`, `packages/b/new.js` and 1 more | 8 of 8 | 0 of 8 |
| npm: file: | `two/package.json`, `two/index.js`, `two/new.js` | 6 of 6 | 0 of 6 |
| npm: link: | `two/package.json`, `two/index.js`, `two/new.js` | 6 of 6 | 0 of 6 |
| npm: portal: | `two/package.json`, `two/index.js`, `two/new.js` | 6 of 6 | 0 of 6 |
| npm: a plain path | `two/package.json`, `two/index.js`, `two/new.js` | 6 of 6 | 0 of 6 |
| npm: two steps | `two/index.js`, `left/package.json`, `left/index.js` | 6 of 6 | 0 of 6 |
| npm: a circle | `two/package.json`, `two/index.js`, `two/new.js` | 6 of 6 | 0 of 6 |
| npm: overrides | `left/package.json`, `left/index.js` | 4 of 4 | 0 of 4 |
| npm: nested overrides | `left/package.json`, `left/index.js` | 4 of 4 | 0 of 4 |
| pnpm: overrides | `left/package.json`, `left/index.js` | 4 of 4 | 0 of 4 |
| yarn: resolutions | `left/package.json`, `left/index.js` | 4 of 4 | 0 of 4 |
| npm: a packed file | `two.tgz` | 2 of 2 | 0 of 2 |
| cargo: path | `shared/Cargo.toml`, `shared/src/lib.rs`, `shared/src/new.rs` | 6 of 6 | 0 of 6 |
| cargo: path in a table of its own | `shared/Cargo.toml`, `shared/src/lib.rs`, `shared/src/new.rs` | 6 of 6 | 0 of 6 |
| cargo: patch | `shared/Cargo.toml`, `shared/src/lib.rs`, `shared/src/new.rs` | 6 of 6 | 0 of 6 |
| cargo: target | `shared/Cargo.toml`, `shared/src/lib.rs`, `shared/src/new.rs` | 6 of 6 | 0 of 6 |
| cargo: workspace = true | `shared/Cargo.toml`, `shared/src/lib.rs`, `shared/src/new.rs` and 1 more | 8 of 8 | 0 of 8 |
| cargo: patch of the workspace | `shared/Cargo.toml`, `shared/src/lib.rs`, `shared/src/new.rs` | 6 of 6 | 0 of 6 |
| cargo: two steps | `shared/src/lib.rs`, `base/Cargo.toml`, `base/src/lib.rs` | 6 of 6 | 0 of 6 |
| cargo: path of the library | `shared/lib.rs` | 2 of 2 | 0 of 2 |
| go: replace | `lib/go.mod`, `lib/a.go`, `lib/new.go` | 6 of 6 | 0 of 6 |
| go: replace in a block | `lib/go.mod`, `lib/a.go`, `lib/new.go` | 6 of 6 | 0 of 6 |
| go: replace over two steps | `lib/a.go`, `base/go.mod`, `base/a.go` | 6 of 6 | 0 of 6 |
| go: replace in a comment | none: an unrelated file | stays cached | stays cached |
| go.work: use | `lib/go.mod`, `lib/a.go`, `lib/new.go` and 1 more | 8 of 8 | 0 of 8 |
| go.work: replace | `lib/go.mod`, `lib/a.go`, `lib/new.go` | 6 of 6 | 0 of 6 |
| dart: dependencies | `shared/pubspec.yaml`, `shared/lib/shared.dart`, `shared/lib/new.dart` | 6 of 6 | 0 of 6 |
| dart: dependencies on one line | `shared/pubspec.yaml`, `shared/lib/shared.dart`, `shared/lib/new.dart` | 6 of 6 | 0 of 6 |
| dart: dev_dependencies | `shared/pubspec.yaml`, `shared/lib/shared.dart`, `shared/lib/new.dart` | 6 of 6 | 0 of 6 |
| dart: dependency_overrides | `shared/pubspec.yaml`, `shared/lib/shared.dart`, `shared/lib/new.dart` | 6 of 6 | 0 of 6 |
| dart: pubspec_overrides.yaml | `shared/pubspec.yaml`, `shared/lib/shared.dart`, `shared/lib/new.dart` | 6 of 6 | 0 of 6 |
| dart: pubspec_overrides.yaml that git ignores | `shared/pubspec.yaml`, `shared/lib/shared.dart`, `shared/lib/new.dart` | 6 of 6 | 0 of 6 |
| dart: workspace | `shared/pubspec.yaml`, `shared/lib/shared.dart`, `shared/lib/new.dart` | 6 of 6 | 0 of 6 |
| gradle: includeBuild | `shared/build.gradle.kts`, `shared/src/main/java/A.java`, `shared/src/main/java/New.java` | 6 of 6 | 0 of 6 |
| gradle: includeBuild without brackets | `shared/build.gradle.kts`, `shared/src/main/java/A.java`, `shared/src/main/java/New.java` | 6 of 6 | 0 of 6 |
| gradle: projectDir with file | `shared/build.gradle.kts`, `shared/src/main/java/A.java`, `shared/src/main/java/New.java` | 6 of 6 | 0 of 6 |
| gradle: projectDir with File | `shared/build.gradle.kts`, `shared/src/main/java/A.java`, `shared/src/main/java/New.java` | 6 of 6 | 0 of 6 |
| gradle: projectDir with new File | `shared/build.gradle.kts`, `shared/src/main/java/A.java`, `shared/src/main/java/New.java` | 6 of 6 | 0 of 6 |
| gradle: a project of the build above | `shared/build.gradle.kts`, `shared/src/main/java/A.java`, `settings.gradle.kts` and 5 more | 16 of 16 | 0 of 16 |
| maven: parent with relativePath | `pom.xml` | 2 of 2 | 0 of 2 |
| maven: parent in a folder beside | `parent/pom.xml` | 2 of 2 | 0 of 2 |
| maven: parent without relativePath | `pom.xml` | 2 of 2 | 0 of 2 |
| maven: a module of the parent | `pom.xml`, `lib/pom.xml`, `lib/src/main/java/A.java` and 1 more | 8 of 8 | 0 of 8 |
| bundler: path: | `shared/shared.gemspec`, `shared/lib/shared.rb`, `shared/lib/new.rb` | 6 of 6 | 0 of 6 |
| bundler: :path => | `shared/shared.gemspec`, `shared/lib/shared.rb`, `shared/lib/new.rb` | 6 of 6 | 0 of 6 |
| bundler: path with a block | `shared/shared.gemspec`, `shared/lib/shared.rb`, `shared/lib/new.rb` | 6 of 6 | 0 of 6 |
| bundler: gemspec | `shared/shared.gemspec`, `shared/lib/shared.rb`, `shared/lib/new.rb` | 6 of 6 | 0 of 6 |
| composer: path | `shared/composer.json`, `shared/src/A.php`, `shared/src/New.php` | 6 of 6 | 0 of 6 |
| composer: path by name | `shared/composer.json`, `shared/src/A.php` | 4 of 4 | 0 of 4 |
| composer: path with a star | `packages/one/composer.json`, `packages/one/src/A.php` | 4 of 4 | 0 of 4 |
| uv: sources | `shared/pyproject.toml`, `shared/src/shared/__init__.py`, `shared/src/shared/new.py` | 6 of 6 | 0 of 6 |
| poetry: path | `shared/pyproject.toml`, `shared/src/shared/__init__.py`, `shared/src/shared/new.py` | 6 of 6 | 0 of 6 |
| poetry: path in a group | `shared/pyproject.toml`, `shared/src/shared/__init__.py`, `shared/src/shared/new.py` | 6 of 6 | 0 of 6 |
| python: an address of a file | `shared/pyproject.toml`, `shared/src/shared/__init__.py`, `shared/src/shared/new.py` | 6 of 6 | 0 of 6 |
| pip: -e | `shared/pyproject.toml`, `shared/src/shared/__init__.py`, `shared/src/shared/new.py` | 6 of 6 | 0 of 6 |
| pip: -r | `base.txt` | 2 of 2 | 0 of 2 |
| pipenv: path | `shared/pyproject.toml`, `shared/src/shared/__init__.py`, `shared/src/shared/new.py` | 6 of 6 | 0 of 6 |
| dotnet: ProjectReference | `Shared/Shared.csproj`, `Shared/A.cs`, `Shared/New.cs` | 6 of 6 | 0 of 6 |
| dotnet: two steps | `Shared/Shared.csproj`, `Base/Base.csproj`, `Base/B.cs` | 6 of 6 | 0 of 6 |
| dotnet: files of the folder above | `Directory.Build.props`, `Directory.Build.targets`, `Directory.Packages.props` | 6 of 6 | 0 of 6 |
| dotnet: a property of the folder above | `shared/Shared.csproj`, `shared/A.cs` | 4 of 4 | 0 of 4 |
| dotnet: Import | `common.props` | 2 of 2 | 0 of 2 |
| dotnet: Compile | `common/A.cs`, `common/deep/B.cs`, `common/deep/New.cs` | 6 of 6 | 0 of 6 |
| cmake: add_subdirectory | `shared/CMakeLists.txt`, `shared/a.c`, `shared/new.h` | 6 of 6 | 0 of 6 |
| cmake: include | `cmake/flags.cmake` | 2 of 2 | 0 of 2 |
| cmake: the folder of the file | `shared/CMakeLists.txt`, `shared/a.c`, `shared/new.h` | 6 of 6 | 0 of 6 |
| cmake: a variable | `shared/CMakeLists.txt`, `shared/a.c`, `shared/new.h` | 6 of 6 | 0 of 6 |
| cmake: target_include_directories | `shared/include/a.h`, `shared/include/new.h` | 4 of 4 | 0 of 4 |
| typescript: extends | `tsconfig.base.json` | 2 of 2 | 0 of 2 |
| typescript: extends without an ending | `tsconfig.base.json` | 2 of 2 | 0 of 2 |
| typescript: extends a list, two steps | `tsconfig.base.json`, `tsconfig.node.json`, `tsconfig.deep.json` | 6 of 6 | 0 of 6 |
| typescript: references, two steps | `shared/tsconfig.json`, `shared/src/index.ts`, `shared/src/new.ts` and 2 more | 10 of 10 | 0 of 10 |
| typescript: include | `shared/src/a.ts`, `shared/src/deep/new.ts` | 4 of 4 | 0 of 4 |
| typescript: paths | `tsconfig.base.json`, `libs/shared/src/index.ts`, `libs/shared/src/a.ts` and 1 more | 8 of 8 | 0 of 8 |
| typescript: jsconfig | `jsconfig.base.json`, `shared/src/a.js` | 4 of 4 | 0 of 4 |
| link: a folder | `shared/a.txt`, `shared/deep/new.txt` | 0 of 4 | 0 of 4 |
| link: two steps | `shared/a.txt`, `base/a.txt`, `base/new.txt` | 4 of 6 | 0 of 6 |
| link: a file | `config.json` | 0 of 2 | 0 of 2 |
| elixir: path | `shared/mix.exs`, `shared/lib/shared.ex`, `shared/lib/new.ex` | 6 of 6 | 0 of 6 |
| cocoapods: path | `shared/Shared.podspec`, `shared/Sources/Shared/a.swift` | 4 of 4 | 0 of 4 |
| haskell: cabal.project | `shared/shared.cabal`, `shared/src/Shared.hs` | 4 of 4 | 0 of 4 |
| haskell: cabal.project over several lines | `shared/shared.cabal`, `shared/src/Shared.hs` | 4 of 4 | 0 of 4 |
| haskell: stack.yaml | `shared/package.yaml`, `shared/src/Shared.hs` | 4 of 4 | 0 of 4 |
| zig: path | `shared/build.zig.zon`, `shared/src/root.zig` | 4 of 4 | 0 of 4 |
| deno: imports | `shared/mod.ts`, `shared/a.ts` | 4 of 4 | 0 of 4 |
| make: include | `common.mk` | 2 of 2 | 0 of 2 |
| make: -C | `shared/Makefile`, `shared/a.c` | 4 of 4 | 0 of 4 |
| place: outside of the repository | `outside/Package.swift`, `outside/Sources/Outside/a.swift`, `outside/Sources/Outside/new.swift` | 6 of 6 | 0 of 6 |
| place: packages outside of the repository | `outside/package.json`, `outside/index.js` | 4 of 4 | 0 of 4 |
| place: files that git ignores | `shared/Package.swift`, `shared/Sources/Shared/a.swift`, `shared/Sources/Shared/new.swift` | 6 of 6 | 0 of 6 |

The same for the rest:

| Question | 0.1.10 | Now |
|---|---|---|
| `rasp plan` after a far change | the key stays the same | another key |
| `--affected=HEAD` after a change in a patch, a Swift package or a `file:` folder | no package | the packages built from it |
| outputs of a task written below a folder that counts | no effect | no effect |
| packages that need each other | end | end |
| a path that cannot be worked out | cached, no word | runs, says why |

## Proof

- The table test `tests/pipeline_far.rs` has 118 cases for every manager named above; one case is one entry. With the released 0.1.10 it fails in 557 of 1063 steps, now in none. Separate tests cover `rasp plan`, `--affected`, outputs, a circle and a path that cannot be worked out.
- `tests/pipeline_far_folders.rs` of the other branch: 10 of 10. `pipeline_inputs` 43, `pipeline_outputs` 3, `pipeline_upstream` 8, `workspace_graph` 7, `workspaces` 16: all pass.
- A far folder with 20,000 files and three tasks that need it: `rasp plan` opens each file once. `rasp run` opens them as often as the files of a workspace package (14,416 of them twice, the rest once), and 0.1.10 opens those at least as often. The three tasks do not read the folder three times.
- `cargo check --all-targets --target x86_64-pc-windows-msvc` passes. There is no MSVC here, so C and assembler parts were replaced by empty objects; only Rust was checked. Nothing was run on Windows or macOS.

## Still not seen

- An import such as `../../shared/a.js` in a source file, when no manifest names the folder.
- The value of an environment variable in a path. In Swift and Gradle the task then runs every time; in the other kinds only the written default is seen.
- `$rootDir/../x` in the build file of a Gradle subproject is looked up from the folder of the subproject.
- Packages that Poetry lists under `packages = [{ from = ".." }]`, `cabal.project`, a `Gemfile` or a `deno.json` workspace in a folder above the task.
- Scripts in `package.json` that call files elsewhere.
- A task whose `cwd` is a folder without a manifest of its own, inside a single package.
- `--affected` asks the git of this repository, so a change in another repository is not seen there. The cache of a task does see it.

## Release notes

> **Cached tasks notice changes outside of their folder.** A task with `cache = true` could answer with an old result after a change in something its package is built from: a local Swift package, a patch of pnpm, Yarn, Bun or patch-package, a `file:`, `link:` or `portal:` package, a path dependency of Cargo, Go, Dart, Bundler, Composer, uv or Poetry, an included Gradle build, a Maven parent, a .NET project reference or `Directory.Build.props`, a CMake folder or a `tsconfig.json` that is extended. rasp now reads these from the manifests, follows them over every step and runs the task again when one of them changes. `rasp plan` and `--affected` count them too. When a Swift or Gradle manifest names a folder in a way that rasp cannot work out, the task runs and rasp says why. The keys of such tasks are new, so they run once after the update.

In work, not finished.
