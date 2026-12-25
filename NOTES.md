# Notes on train 21

Choices made while #748, #750 and #756 were combined with main.

- #750 and #756 were merged from their real fork points on main (50e2106b8 and 93ea6f24c), because
  the branches share history that main has squashed. The merge commits keep both parents.
- The Clippy and Terraform parts of #750: main (#929) already does most of them, so its versions of
  `src/tools/rust.rs` and `src/tools/terraform.rs` stay. From #750 come the cargo settings that keep
  the output of cargo plain, one message for a broken workspace manifest instead of one for each
  member, and compilers that were killed: they make the run incomplete and are named, also beside a
  real error. A crate that waits for another one is told the place of the error that stops it.
- `tests/lint_broken_workspaces.rs` of #750 follows main where the two differ: a file that no checked
  target is known to hold, or whose test build failed, is named instead of passed as clean, and a
  file that two workspaces hold is not changed by `lint --fix`.
- `src/tools/golang.rs` of #750 lints a module without the go tool when `go vet` cannot read it and
  names its `go.mod`, so `tests/sql_dialects.rs` ignores that one message.
- Terraform folders whose name starts with a dot stay as in main: they are linted when they have their
  own TFLint config and named in a warning otherwise.
- A file name that is not valid Unicode: #748 refuses it, #750 lints it. It is refused only for a tool
  that cannot take such a name on its command line.
- A large thread stack leaves 128 MiB for the work beside it instead of 64 MiB, because the lint of
  this train needs more and `tests/memory_limits.rs` found limits where a larger one failed.
- Java: main reads the reports of Checkstyle and PMD and names files that they did not finish. The
  settings of the build that #756 reads now choose the rules, excludes and severities for those runs.
  A rule that PMD cannot use is a `pmd/config` warning at the rule set, or at the build file when the
  build names the rule sets. `LoosePackageCoupling` is left out without a warning when the build
  names a whole PMD category, and named when a rule set file of the project asks for it.
- The lint cache keeps a failure that lasts for the file it belongs to, as main does. A failure of a
  folder or of the whole run leaves the files below it uncached, as #756 does.
- Files that Ruff found are forgotten before a run is split by config, so that no config gets the
  files of another one.
