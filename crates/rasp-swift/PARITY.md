# Parity with swift-format and SwiftLint

Updated: 2026-12-22

## Reference tools

| Tool         | Version | Where the binary comes from                                                          |
| ------------ | ------- | ------------------------------------------------------------------------------------ |
| swift-format | 6.4.2   | nixpkgs binary cache, built from the `swift-6.4.2-RELEASE` source                    |
| SwiftLint    | 0.65.1  | nixpkgs binary cache, which repackages the `swiftlint_linux_amd64.zip` release asset |

## Test files

The first corpus is the source release of Swift 6.1.3 as Ubuntu ships it: 26,968 Swift files from 38 swiftlang and apple repositories at their `swift-6.1.3-RELEASE` pins, with their own `.swift-format` files.

GitHub is not reachable for other repositories from the machine that does this work, so pinned releases from package registries stand in for clones.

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
2. Add released packages of more projects, such as lottie-ios, Expo and Capacitor.
