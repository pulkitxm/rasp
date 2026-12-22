# Parity with swift-format and SwiftLint

Updated: 2026-12-22

## Reference tools

| Tool         | Version | Where the binary comes from                                                          |
| ------------ | ------- | ------------------------------------------------------------------------------------ |
| swift-format | 6.4.4   | the official `swift:6.4.4-noble` container image                                     |
| SwiftLint    | 0.65.1  | nixpkgs binary cache, which repackages the `swiftlint_linux_amd64.zip` release asset |

The Rust code is a port of the `swift-6.4.2-RELEASE` source of swift-format and swift-syntax. The 6.4.4 binary is the judge.

## Test files

| Corpus                                                                                    | Swift files |
| ----------------------------------------------------------------------------------------- | ----------- |
| Source release of Swift 6.1.3: 38 swiftlang and apple repositories at their release pins  | 26,968      |
| 269 released npm packages that carry Swift sources, such as Expo, Capacitor and lottie-ios | 5,049       |

Files keep the `.swift-format` and `.swiftlint.yml` files that come with them. GitHub is not reachable for other repositories from the machine that does this work, so pinned releases from package registries stand in for clones.

## Formatter

| Measure                               | Value       |
| ------------------------------------- | ----------- |
| Files compared                        | 0           |
| Identical                             | 0           |
| Different                             | 0           |
| Speed against the official tool       | not yet run |
| Size added to the binary              | not yet run |

State: the syntax tree is in place. The lexer, the parser, the token stream, the printer and the 24 formatting rules are being ported.

## Linter

Not started. It follows once the formatter is complete.

## Next

1. Finish the port and run it over the whole corpus.
2. Port the default rules of SwiftLint.
