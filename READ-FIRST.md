# For 0.1.11, before 16:45

One fault of your area is still open there: crates/rasp-go/src/constraint.rs:392. Beside `//go:build linux` the line `// +build linux see issue 123` loses `see issue 123`, because those words are valid tags. Keep the +build lines as written when their expression differs from the go:build line. One commit on top of release-0.1.11 or of your branch, with a test that fails without it; push at once. Then delete this file and go on.
