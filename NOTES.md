# Notes on train 21

Choices made while #748, #750 and #756 were combined with main.

- #750 and #756 were merged from their real fork points on main (50e2106b8 and 93ea6f24c), because
  the branches share history that main has squashed. The merge commits keep both parents.
- The Clippy and Terraform parts of #750: main (#929) already does most of them, so its versions of
  `src/tools/rust.rs` and `src/tools/terraform.rs` stay. From #750 come the cargo settings that keep
  the output of cargo plain.
- Java: main reads the reports of Checkstyle and PMD and names files that they did not finish. The
  settings of the build that #756 reads now choose the rules, excludes and severities for those runs.
  A rule that PMD cannot use is a `pmd/config` warning at the rule set, or at the build file when the
  build names the rule sets. `LoosePackageCoupling` is left out without a warning when the build
  names a whole PMD category, and named when a rule set file of the project asks for it.
- The lint cache keeps a failure that lasts for the file it belongs to, as main does. A failure of a
  folder or of the whole run leaves the files below it uncached, as #756 does.
- Files that Ruff found are forgotten before a run is split by config, so that no config gets the
  files of another one.
