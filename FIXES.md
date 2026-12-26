# Swift: rasp against swift-format 6.4.4 and SwiftLint 0.65.1

rasp was run on 101 public projects and compared with the two official tools, each project with its own `.swift-format`, `.swiftformat` and `.swiftlint.yml` files, nested ones too. Four faults were found and fixed. After the fixes every remaining difference is a known one, which `crates/rasp-swift/PARITY.md` or `DIVERGENCES.md` describes.

## Faults and fixes

| Commit | Fault | What a user saw | Fix | Test |
| --- | --- | --- | --- | --- |
| "Lint Swift files that write a function type right after an attribute" | The parser took `(` after an attribute such as `@Sendable` or `@MainActor` for the arguments of the attribute, as in `var a: @Sendable(Int) -> Void`. | `rasp lint` gave one false `syntax_error` for the file and checked nothing in it. In Nightscout/Trio that hit 6 files and hid 41 findings. | In the language mode of SwiftLint the parentheses belong to the function type when an arrow follows. | `lint::tests::a_function_type_right_after_an_attribute_is_linted` |
| "Format Swift files with an empty #if branch around attributes" | An `#if` around attributes with an empty branch got one more blank line on every pass. | `rasp fmt` refused the whole file with "the result changes on every run" and exit code 2 (`Sources/plutil/PLUContext.swift` of swift-corelibs-foundation). A branch that holds only a comment got two blank lines. | An empty branch gets one line break. | `format::tests::attributes_in_conditions_keep_their_lines` |
| "Accept both names of the option of optional_data_string_conversion" | With `include_implicit_init: true` the older name `allow_implicit_init` was never read. | A false warning that the rule has no such option. | Both names are read. | `lint::config::tests::known_options_give_no_warning` |
| "Report undocumented members of types inside private Swift types" | `missing_docs` with `warning: [internal]` gave the members of a type inside a private type the level `private`. | Missing findings without a word: 39 findings in 8 of the 2,624 sampled files, for instance in grpc-swift-nio-transport and sqlite-data. | The members count as `internal`, as in SwiftLint, unless the effective level is asked for. 2,592 generated declarations give the same result as SwiftLint. | `lint::rules::missing_docs::tests::a_type_in_a_private_type_has_internal_members` |

"List three more bugs of the Swift tools" adds the new cases of the official tools to `PARITY.md`.

Each test fails without its fix.

## Before and after

| Check | Before | After |
| --- | ---: | ---: |
| Projects | 101 | 101 |
| Swift files formatted by both tools | 50,727 | 50,727 |
| Same as one run of swift-format | 50,592 | 50,592 |
| Different, known cases (68 of them are the text on which more runs of swift-format settle, 39 have CRLF line ends) | 116 | 117 |
| Refused by both tools, because the code does not parse | 17 | 17 |
| Refused by rasp only | 2 | 1 |
| Findings of SwiftLint with the configuration of each project (99 projects) | 224,453 | 224,453 |
| Same finding, with `rasp lint` as a user runs it | 216,134 | 216,175 |
| Missing with a message (a folder left out by default, a file that does not parse, a configuration below the root) or known | 8,278 | 8,278 |
| Missing by a fault | 41 | 0 |
| Extra, known (346 of them are lines that SwiftLint counts twice in files with CRLF line ends, 11 are the `syntax_error` of a file that does not parse) | 364 | 358 |
| All 250 rules at once on 2,624 sampled files: same, missing, extra | 215,796, 3, 3 | 215,796, 3, 3 |
| Changed options for every rule, first set: same, missing, extra | 296,407, 37, 4 | 296,407, 37, 4 |
| Changed options for every rule, second set: same, missing, extra | 362,452, 79, 6 | 362,491, 40, 6 |

The file that only rasp refuses is `CLI/cmux.swift` of manaflow-ai/cmux. swift-format breaks that file: it moves the `?` of an optional chain to the next line, and the compiler rejects the result. rasp leaves the file as it is, names the line and exits with code 2.

Also run on copies of the projects:

- `rasp fmt --check`, `rasp fmt`, then `rasp fmt --check`, `rasp fmt` and `rasp fmt --no-cache` again: no file changed after the first run, `--check` changed no file, and the exit codes fit in all 100 projects tried (all but cmux). In projects with `.swiftformat` rasp leaves the Swift files alone and says so.
- `rasp lint --fix` twice, then `rasp lint --no-cache`: in 100 projects the second run changed nothing, the reports agree, and the parser of the Swift compiler accepts every changed file that it accepted before.
- The fixes of the 94 correctable rules, one rule at a time, against `swiftlint --fix` on 2,624 files: every difference is a case where the fix of SwiftLint loses code or comments, or a known one.
- Broken, missing, nested, changed and removed configuration files, named files and folders, runs from a subfolder, files that are not UTF-8 and files with syntax errors: exit codes and messages are right.

## Projects

"Format" counts files after one run of each tool. "Known" files differ in one of the known cases, "refused" files are left as they are with a message. Two projects ask for SwiftLint 0.48.0 in `swiftlint_version`; both tools refuse them with exit code 2. aws-sdk-swift is a sample of 303 files.

| Project | Commit | Files | Format: same | Known | Refused | SwiftLint findings | Lint: same | Missing | Extra |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| adamayoung/TMDb | `39676b42a8de` | 1,548 | 1,548 |  |  | 0 | 0 |  |  |
| airbnb/HorizonCalendar | `6f8494b88c49` | 79 | 79 |  |  | 447 | 447 |  |  |
| airbnb/swift | `049d47ae9ab4` | 6 | 5 | 1 |  | 20 | 20 |  |  |
| apple/ml-stable-diffusion | `ea2805dc1945` | 34 | 33 | 1 |  | 424 | 424 |  |  |
| apple/pkl-swift | `c7ff49c73a8a` | 97 | 97 |  |  | 1,103 | 1,103 |  |  |
| apple/swift-cluster-membership | `0b440c2e2ea7` | 38 | 38 |  |  | 443 | 443 |  |  |
| apple/swift-configuration | `af803d5c843c` | 120 | 120 |  |  | 609 | 609 |  |  |
| apple/swift-distributed-tracing | `b65a600e2d99` | 44 | 44 |  |  | 367 | 367 |  |  |
| apple/swift-homomorphic-encryption | `5f0e7a84cf1b` | 199 | 199 |  |  | 0 | 0 |  |  |
| apple/swift-nio-extras | `5908cce9b3ed` | 137 | 137 |  |  | 1,008 | 1,008 |  |  |
| apple/swift-nio-transport-services | `5f09f6ee9cd9` | 43 | 43 |  |  | 395 | 395 |  |  |
| apple/swift-openapi-runtime | `c736f638f59b` | 122 | 119 | 3 |  | 809 | 809 |  |  |
| apple/swift-service-context | `a8bd7bbc1707` | 8 | 8 |  |  | 24 | 24 |  |  |
| apple/swift-temporal-sdk | `150ed1f5555f` | 641 | 641 |  |  | 2,575 | 2,575 |  |  |
| AudioKit/AudioKit | `c358c15fdcdd` | 190 | 190 |  |  | 693 | 693 |  |  |
| auth0/Auth0.swift | `67675757a58e` | 231 | 231 |  |  | 78 | 78 |  |  |
| Automattic/pocket-casts-ios | `41481bd18cf7` | 1,851 | 1,848 | 3 |  | 0 | 0 |  |  |
| aws-amplify/amplify-swift | `2437f4f65178` | 4,174 | 4,160 | 14 |  | 361 | 361 |  |  |
| awslabs/aws-sdk-swift | `e8bf9ef41ff2` | 303 | 303 |  |  | 0 | 0 |  |  |
| bitwarden/ios | `dd52234868c8` | 2,857 | 2,857 |  |  | 11 | 11 |  |  |
| bitwarden/sdk-swift | `ca21093d16d1` | 10 | 10 |  |  | 2 | 2 |  |  |
| BranchMetrics/ios-branch-deep-linking-attribution | `734a6aa2fd39` | 66 | 66 |  |  | 1,034 | 1,034 |  |  |
| cashapp/AccessibilitySnapshot | `a8a70586befa` | 151 | 151 |  |  | 716 | 716 |  |  |
| ChartsOrg/Charts | `1bad5469f576` | 205 | 203 | 2 |  | 7,807 | 7,807 |  |  |
| CocoaLumberjack/CocoaLumberjack | `c2854577b6ad` | 25 | 25 |  |  | 31 | 31 |  |  |
| CombineCommunity/CombineExt | `96a7610ca165` | 75 | 75 |  |  | 26 | 26 |  |  |
| danielsaidi/KeyboardKit | `29865c8b635c` | 14 | 14 |  |  | 31 | 31 |  |  |
| DataDog/dd-sdk-ios | `5e9ee4735dd1` | 1,814 | 1,811 | 3 |  | 12,335 | 12,335 |  |  |
| Finb/Bark | `7030231b1894` | 162 | 162 |  |  | 816 | 816 |  |  |
| Flinesoft/HandySwift | `5fa7c5c02a4f` | 56 | 56 |  |  | 194 | 194 |  |  |
| getsentry/sentry-cli | `f2eac78069b3` | 3 | 3 |  |  | 47 | 47 |  |  |
| ghostty-org/ghostty | `44d45fd82867` | 203 | 203 |  |  | 0 | 0 |  | 1 |
| google/GoogleSignIn-iOS | `e4e0bb27a762` | 31 | 31 |  |  | 64 | 64 |  |  |
| googlemaps/google-maps-ios-utils | `a33da052978a` | 36 | 36 |  |  | 304 | 304 |  |  |
| grpc/grpc-swift-nio-transport | `0895a88fdaaa` | 179 | 179 |  |  | 675 | 675 |  |  |
| hummingbird-project/swift-jobs | `2c28d0f617db` | 43 | 43 |  |  | 197 | 197 |  |  |
| hyperoslo/Cache | `86165db6a184` | 62 | 62 |  |  | 100 | 100 |  |  |
| insidegui/WWDC | `67266753e159` | 268 | 268 |  |  | 9 | 9 |  |  |
| jellyfin/Swiftfin | `a127a7d81c29` | 940 | 940 |  |  | 0 | 0 |  |  |
| jordanbaird/Ice | `11edd39115f3` | 116 | 116 |  |  | 9 | 9 |  |  |
| kasketis/netfox | `150d41ac4e3b` | 39 | 39 |  |  | 832 | 832 |  |  |
| kodecocodes/swift-algorithm-club | `05c6d0bc5fa9` | 383 | 382 |  | 1 | 2,434 | 2,433 | 1 | 1 |
| kudoleh/iOS-Clean-Architecture-MVVM | `a68da3e3faad` | 80 | 80 |  |  | 295 | 295 |  |  |
| Kuniwak/MirrorDiffKit | `6d721f86bbc9` | 47 | 47 |  |  | 605 | 605 |  |  |
| Lakr233/BBackupp | `1a2c7bb1e487` | 104 | 104 |  |  | 238 | 238 |  |  |
| loopandlearn/LoopFollow | `a25a6b45938c` | 505 | 505 |  |  | 2,786 | 2,786 |  |  |
| LoopKit/Loop | `87a3c217630a` | 519 | 515 | 4 |  | 6,392 | 6,392 |  |  |
| LoopKit/LoopKit | `117238668f90` | 641 | 635 | 6 |  | 6,895 | 6,895 |  |  |
| manaflow-ai/cmux | `83059589936f` | 14,158 | 14,144 | 6 | 8 | 66,532 | 59,616 | 6916 | 7 |
| mapbox/mapbox-maps-ios | `c18786775fd3` | 1,022 | 1,022 |  |  | 0 | 0 |  |  |
| mapbox/mapbox-navigation-ios | `d7c8abe9972f` | 911 | 909 | 2 |  | 2,123 | 2,123 |  |  |
| MessageKit/MessageKit | `7f9741e2d441` | 136 | 136 |  |  | 0 | 0 |  |  |
| mongodb/mongo-swift-driver | `1f62248482bc` | 200 | 199 | 1 |  | 30 | 30 |  |  |
| Mortennn/Dozer | `b0540378c016` | 15 | 15 |  |  | 25 | 25 |  |  |
| nalexn/clean-architecture-swiftui | `9eca97b8cfff` | 63 | 63 |  |  | 42 | 42 |  |  |
| Nightscout/Trio | `3491b2b12894` | 1,022 | 1,015 | 1 | 6 | 3,907 | 3,907 |  |  |
| NordicSemiconductor/IOS-nRF-Mesh-Library | `fa0967b74e66` | 873 | 867 | 6 |  | 14,698 | 14,697 | 1 |  |
| OAuthSwift/OAuthSwift | `bdc2d01ae2af` | 58 | 58 |  |  | 0 | 0 |  |  |
| objectbox/objectbox-swift | `a6af20a3babc` | 223 | 222 | 1 |  | 886 | 91 | 795 |  |
| openid/AppAuth-iOS | `4f9e72bbebe5` | 9 | 9 |  |  | 157 | 157 |  |  |
| pointfreeco/sqlite-data | `e72164ceb92a` | 184 | 184 |  |  | 1,725 | 1,725 |  |  |
| pointfreeco/swift-case-paths | `62b28ae0c444` | 36 | 36 |  |  | 189 | 189 |  |  |
| pointfreeco/swift-structured-queries | `a834ac7849d5` | 182 | 182 |  |  | 1,502 | 1,502 |  |  |
| PostHog/posthog-ios | `65687a2c749f` | 413 | 413 |  |  | 61 | 61 |  |  |
| PureSwift/GATT | `658cee277f66` | 41 | 41 |  |  | 1,242 | 1,242 |  |  |
| Quick/Swift-Fakes | `da4a6ba2b903` | 32 | 29 |  | 3 | 26 | 26 |  | 3 |
| Ranchero-Software/NetNewsWire | `68a1b42d24ae` | 809 | 809 |  |  | 0 | 0 |  |  |
| ReSwift/ReSwift | `11f0a2e49654` | 27 | 27 |  |  | 20 | 20 |  |  |
| smithy-lang/smithy-swift | `3875ca54ee2a` | 767 | 766 | 1 |  | 0 | 0 |  |  |
| sparkle-project/Sparkle | `563927758216` | 19 | 19 |  |  | 942 | 942 |  |  |
| steipete/CodexBar | `4fe80b989346` | 3,488 | 3,484 | 4 |  | 0 | 0 |  |  |
| stencilproject/Stencil | `17af3bace197` | 46 | 46 |  |  | not run (see below) | | | |
| swift-server/RediStack | `473fb4842980` | 78 | 78 |  |  | 753 | 753 |  |  |
| swift-server/swift-kafka-client | `b3de5e6fdf29` | 71 | 71 |  |  | 664 | 664 |  |  |
| swift-server/swift-openapi-async-http-client | `aa51941ae9db` | 3 | 2 | 1 |  | 17 | 17 |  |  |
| SwiftGen/StencilSwiftKit | `fb6a88bac60b` | 25 | 25 |  |  | not run (see below) | | | |
| swiftlang/swift-corelibs-foundation | `a8b50edda6d7` | 320 | 317 | 3 |  | 22,332 | 22,332 |  |  |
| swiftlang/swift-corelibs-xctest | `4361bfb6eeb3` | 67 | 67 |  |  | 650 | 650 |  |  |
| swiftlang/swift-experimental-string-processing | `d1e4269e504a` | 240 | 236 | 4 |  | 7,687 | 7,687 |  |  |
| swiftlang/swift-stress-tester | `b76d9f3c3e5c` | 31 | 28 | 3 |  | 769 | 769 |  |  |
| swiftlang/swift-subprocess | `ce9539d90fc0` | 39 | 39 |  |  | 560 | 560 |  |  |
| swiftlang/swift-tools-support-core | `838255cf5392` | 125 | 122 | 3 |  | 1,595 | 1,595 |  |  |
| swiftlang/swiftly | `e473dcf283c2` | 74 | 74 |  |  | 640 | 640 |  |  |
| swiftlang/vscode-swift | `d05838d1a64f` | 53 | 53 |  |  | 89 | 89 |  |  |
| SwiftPackageIndex/SPIManifest | `1e1255c2933b` | 11 | 10 | 1 |  | 113 | 113 |  |  |
| SwiftPackageIndex/SwiftPackageIndex-Server | `28b2dde48bff` | 526 | 526 |  |  | 4,280 | 4,280 |  |  |
| SwiftUIX/SwiftUIX | `3a99044b7045` | 517 | 517 |  |  | 10,873 | 10,873 |  |  |
| swiftwasm/carton | `abc86ea87aed` | 109 | 108 | 1 |  | 164 | 164 |  |  |
| swiftwasm/JavaScriptKit | `f7c0c23234c1` | 385 | 385 |  |  | 16,270 | 16,270 |  |  |
| thebrowsercompany/swift-winrt | `9f9dda5c6971` | 139 | 100 | 39 |  | 1,278 | 713 | 565 | 346 |
| tid-kijyun/Kanna | `3c73af6d3859` | 15 | 15 |  |  | 0 | 0 |  |  |
| TokamakUI/Tokamak | `e0d8e9db4629` | 398 | 398 |  |  | 50 | 50 |  |  |
| twostraws/HackingWithSwift | `e33c44121388` | 224 | 224 |  |  | 1,485 | 1,485 |  |  |
| twostraws/Ignite | `5e185d6112f5` | 580 | 580 |  |  | 82 | 82 |  |  |
| uber/swift-abstract-class | `0a4a83d9b0b9` | 59 | 59 |  |  | 277 | 277 |  |  |
| ukushu/Ifrit | `c90ba42c492c` | 32 | 32 |  |  | 1,637 | 1,637 |  |  |
| vapor/console-kit | `0b534dc28f5f` | 45 | 45 |  |  | 148 | 148 |  |  |
| vapor/leaf-kit | `f8afb4cc5be9` | 36 | 35 | 1 |  | 803 | 803 |  |  |
| vapor/sql-kit | `11ed5914a6b4` | 129 | 128 | 1 |  | 1,996 | 1,996 |  |  |
| XCTestHTMLReport/XCTestHTMLReport | `24b0019f2526` | 146 | 146 |  |  | 50 | 50 |  |  |
| zenangst/KeyboardCowboy | `9539d44d84be` | 2,017 | 2,016 | 1 |  | 843 | 843 |  |  |

Where the lint columns differ:

- manaflow-ai/cmux: rasp leaves out three folders named `vendor` or `Vendor` and says so (6,765 findings). 7 files do not parse, and the compiler rejects them too; rasp gives one `syntax_error` for each. A file behind a symbolic link is checked once.
- objectbox/objectbox-swift: the configuration lies below the root. SwiftLint, run in that folder, finds what rasp finds.
- thebrowsercompany/swift-winrt: files with CRLF line ends. SwiftLint on Linux counts each such line twice. With LF line ends both tools agree on all files.
- Quick/Swift-Fakes and kodecocodes/swift-algorithm-club: files that do not parse get one `syntax_error`.
- ghostty (`class_delegate_protocol`) and IOS-nRF-Mesh-Library (`unused_closure_parameter`): bugs of SwiftLint that `PARITY.md` lists.

## Known differences seen again

- Formatter: `NoLabelsInCasePatterns` keeps labels that are needed; rules that would delete comments are skipped; multi-line interpolations, long ranges, `#endif` before an attribute, the line after `#!`, parentheses that the code needs, CRLF files.
- Formatter: `var a: @Sendable(Int) -> Void` is refused with "expected type" by both tools, 6 files in Trio.
- Linter: `accessibility_label_for_image`, `unused_parameter` with a shadowed name, `line_length` with an interpolated address, `period_spacing` columns, `implicit_optional_initialization` with `style: never` for a variable that has a value.

## For others

1. `DIVERGENCES.md`, section "Swift: projects with `.swiftformat`", says that rasp exits with code 2 for such a project, so that `rasp fmt --check` never passes a file that nobody checked. It exits with code 0 and a warning, and with 2 only with `--strict`; `tests/fmt_swiftformat_project.rs` asks for that. Command: `mkdir a && cd a && git init -q && touch .swiftformat && echo 'let  a=1' > a.swift && rasp fmt --check; echo $?`. The page and the program should agree; the page was not changed here because it is a shared file.
2. `rasp fmt` and `rasp check` leave out a folder named `Pods` and say so, `rasp lint` checks it. Command, in NordicSemiconductor/IOS-nRF-Mesh-Library: `rasp fmt --check` says "Left out 1 folder by default: Example/Pods", `rasp lint` checks its 194 files. SwiftLint checks them as well. The list is in `src/engine.rs`.
3. swift-format warns about a rule in `.swift-format` that does not exist ("Configuration contains an unrecognized rule"), rasp says nothing. Command: `echo '{"version": 1, "rules": {"NoSuchRule": true}}' > .swift-format; rasp fmt --check`. The formatted text is the same. A warning on every run needs a way for a formatter to give notes that also works for files from the cache, which lies outside of this area. None of the 101 projects has such a rule.

## Choices

- The order asks for a NOTES.md for decisions, and the rules of the session forbid that file on the branch, so the decisions are here.
- #982 was not in main at the end, so the newest `train-ci-parts` (`f0d11bc`) is merged.

## Checks

On `swift-far` with `train-ci-parts` at `f0d11bc` merged. One commit came to `train-ci-parts` later (`4773365`, only `rasp watch` and `rasp-write`); it merges without a conflict and was not tested here.

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc` cannot finish here: the build script of `psm` needs a Microsoft C compiler. `scripts/clippy-elsewhere.py`, which CI uses for this, is clean for Windows and for macOS.
- All 709 test programs of `cargo test --workspace` were built by cargo and started three at a time, and the documentation tests by cargo. 692 passed at once. 16 of the other 17 compare with knip, vulture, ruff, ripgrep, oxlint and prettier, which were missing here or had another version; with the versions of `.github/actions/parity-tools` they pass. The last one, `file_changed_while_running`, had failed because the test run ignored the hangup signal; started without that it passes. Comparisons with tools of other languages that skip themselves without the tool were not run.
- `tests/swift_parity.rs` ran against swift-format 6.4.4 and SwiftLint 0.65.1.
- The 104 test programs that take a permission away or ask for the user ran once more as a user that is not root, `tests/honest_files.rs` among them (26 passed). 102 pass. One test each in `missing_tools` and `rust_unchecked` starts the `cargo` of the user that built the tests, which another user may not run here; both pass as root.
- Each new or changed test ran 240 times, 8 processes at a time on 4 busy cores: no failure.
- `scripts/bench.py count --limit 3` against `f0d11bc`, built as in CI: the largest change is +0.2% (`start`), the program is 9 KB smaller.

## What could not be tried

- macOS and Windows: only linted, not run.
- The sources of the projects were not compiled after `rasp lint --fix` and `rasp fmt`, because most need Xcode; the parser of the Swift compiler checked the fixed files.
- Rules that need the compiler (`unused_import`, `unused_declaration`, `explicit_self` and others): rasp names them and does not run them.
- cmux was not part of the runs that write into a copy, because of its size; its files were formatted and linted.

All clones are deleted.

FIX READY 54459272699ca562f4a087f3865fd7f37b7ad7fe
