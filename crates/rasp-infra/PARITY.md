# Terraform and Protocol Buffers parity

Last update: 2026-12-24

The code of `rasp fmt` and `rasp lint` for Terraform and Protocol Buffers is in this crate. It replaces `terraform fmt`, `tflint`, `buf format` and `buf lint`. This page says how close it is to them, and how to measure that again.

## How to compare

`scripts/infra-parity.py` downloads public repositories at the pinned versions of `scripts/infra-corpus.json` from the public Go module mirror, runs the official programs and rasp on each of them, and names the cause of each difference. A repository from the mirror has no `vendor` folders and no nested Go modules.

```sh
export RASP_PARITY_TERRAFORM=... RASP_PARITY_TFLINT=... RASP_PARITY_BUF=...
cargo build --locked
python3 scripts/infra-parity.py WORK --report differences.json
python3 scripts/infra-parity.py WORK --random 1 --count 60
python3 scripts/infra-parity.py WORK --random 2 --count 250
```

`--kind`, `--only` and `--shard 1/4` run a part. The versions are terraform 1.17.3, tflint 0.66.0 and buf 1.76.0. The own configurations of the repositories are used. Two parts of them are removed, for both sides, because they need a download: `plugin` blocks other than `terraform`, and `deps` with `buf.lock`.

A formatted file counts as identical when every byte is equal. A Terraform finding is compared by file, line, column and rule, a Protobuf finding also by its text. rasp formats every file a second time, and nothing may change.

## Results

The corpus has 240 Terraform and 248 Protobuf repositories. Another run of the script prints the same counts, apart from the order that tflint changes from run to run.

### Formatting

| Result                                                                                       | Terraform files | Protobuf files |
| -------------------------------------------------------------------------------------------- | --------------- | -------------- |
| Identical                                                                                    | 31609           | 19093          |
| Identical when the file is named, because rasp skips its folder or name                      | 7               | 6              |
| Both reject the file                                                                         | 652             | 3              |
| `terraform fmt` deletes a label or a comment, see below                                      | 1265            |                |
| `buf format` needs more than one run for the same result                                     |                 | 9              |
| rasp rejects a file with a syntax error that `buf build` reports at the same place           |                 | 20             |
| rasp rejects a file that is not UTF-8 or has more than 100 nested levels                     |                 | 5              |
| `buf format` deletes a comment, or `k8s.min.proto`, which rasp formats only when it is named |                 | 2              |
| Changed by a second run of rasp                                                              | 0               | 0              |

### Terraform lint

| Result                                                                                        | Count   |
| --------------------------------------------------------------------------------------------- | ------- |
| Linted files                                                                                  | 32853   |
| Identical findings                                                                            | 51871   |
| Only tflint or only rasp: tflint reports one of several places, which changes from run to run | 6 and 6 |
| Folders where tflint stops                                                                    | 702     |
| - of these, with an error that rasp reports too, 1675 places in all                           | 423     |
| - of these, both reject the configuration                                                     | 41      |
| - of these, tflint needs a download for its own ruleset                                       | 226     |
| - of these, only tflint has an error, see "Not covered"                                       | 12      |
| Repositories where tflint does not end within 300 seconds                                     | 2       |

### Protobuf lint

| Result                                                                 | Count  |
| ---------------------------------------------------------------------- | ------ |
| Linted files                                                           | 19138  |
| Identical findings                                                     | 107274 |
| Only buf, see "Not covered" and "Differences on purpose"               | 13     |
| Only rasp, in a folder that compiles                                   | 0      |
| Only rasp, in a folder where buf stops at a file that does not compile | 82389  |

### Random changes

620 changed files, made from the corpus with `--random 1 --count 60` and `--random 2 --count 250` for each language. Terraform formatting and lint have no difference. In Protobuf buf crashes on one file that rasp rejects, and in another it reports a type from an import instead of the broken import.

## Terraform formatting

### Differences, all bugs of terraform fmt 1.17.3

| Bug                                                                                                  | Input                                | terraform fmt              | rasp                               |
| ---------------------------------------------------------------------------------------------------- | ------------------------------------ | -------------------------- | ---------------------------------- |
| A block label with a `%`, or with `$` next to other text, is deleted                                 | `resource "a" "%s" {}`               | `resource "a" {}`          | label kept                         |
| A comment before a block label is deleted                                                            | `resource /* c */ "a" {}`            | `resource "a" {}`          | comment kept                       |
| An index that is only `true`, `false` or `null` is deleted, and the file no longer parses            | `a = b[null]`                        | `a = b[]`                  | index kept                         |
| A number and a legacy index after a space are joined, which changes the value                        | `a = 1 .0`                           | `a = 1.0`                  | `a = 1 .0`                         |
| Removing `"${ }"` around a value with a line comment or a heredoc gives a file that no longer parses | `a = "${ # c` and `x}"` on two lines | `a = # c` and `x`          | parentheses, or the string is kept |
| `"${"${x}"}"` loses one level at each run, so the second run changes the file again                  | `a = "${"${x}"}"`                    | `a = "${x}"`, then `a = x` | `a = x`                            |

### Safety

- The output is parsed again. Its tokens and comments must be the ones that were meant to be written, and its syntax tree must be equal to the tree of the input, apart from the changes that `terraform fmt` makes on purpose: quoted labels, `"${x}"` to `x`, and old type names in `variable` blocks. If not, the file is left as it was, with an error.
- Limits: 64 nested brackets, 128 nested blocks, and 64 MB of spaces for the indentation and alignment of one file, or eight for each byte of a file above 8 MB. A file above a limit is left as it was, with an error.

### Small differences

- rasp accepts a line break inside the brackets of `a[*]`. For `terraform fmt` it is a syntax error.
- `terraform fmt` puts spaces around a comment beside the `::` in the name of a function. rasp leaves such a file as it was, with an error, unless the spaces are there already.
- A carriage return alone at the end of a file, behind a line comment, is an error in rasp.
- rasp leaves a file that holds only a byte order mark as it was, with an error. `terraform fmt` writes three spaces. With white space behind the mark, it writes that as well.
- A carriage return alone inside a heredoc is an error for `terraform fmt`. rasp keeps it.
- A comment is one column off when one of these stands before it: the letter U+11A3A, two emoji with more than one joiner between them, a joiner behind half a flag, Korean syllables written as a mix of whole syllables and parts, a Korean syllable joined to an emoji, a `%` or `$` with a combining mark behind it, and a line of a heredoc that ends in `%` or `$` and has Windows line endings.

### Choices

- The code is written from the public HCL specification and from the output of the official binary. No source of Terraform, HCL or tflint was read.
- Message texts are our own.

## Protocol Buffers formatting

### Differences, all bugs of buf format 1.76.0

| Bug                                                                                                                               | Input                                           | buf format                                                             | rasp                                       |
| --------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------- | ---------------------------------------------------------------------- | ------------------------------------------ |
| Code of a file with a syntax error is deleted, with exit code 0                                                                   | `map<, int32> a = 1;`                           | `map<int32> a = 1;`                                                    | error, file left as it was                 |
| A placeholder in a template is torn apart, with exit code 0                                                                       | `package {NAME};`                               | `package {`, `NAME` and `}` on three lines                             | error, file left as it was                 |
| The second run changes the file again: a comment after a value moves or changes its form, a space between two comments disappears | `b: true, // c` in a message literal            | `b: true // c`, then `b: true /* c */`, then `/* c */` on its own line | `/* c */` on its own line, which buf keeps |
| A comment before a comma that is removed from a message literal is deleted                                                        | `{b: 1 /* c */, d: 2}`                          | `b: 1` and `d: 2`                                                      | comment kept                               |
| A character that is not Protocol Buffers is deleted, with exit code 0                                                             | `message A {} $`                                | `message A {}`                                                         | error, file left as it was                 |
| A file with a byte that is not UTF-8, or with a zero byte before the end, becomes empty, with exit code 0                         | `a`, a zero byte, `b`                           | empty file                                                             | error, file left as it was                 |
| Two values of one repeated option change places when the name of one of them has a comment                                        | `option (a) = 1;` and `option (a /* c */) = 2;` | the second one first                                                   | error, file left as it was                 |
| A second `package` is kept in front of the imports, and the result does not compile                                               | `package a;` twice                              | exit code 0                                                            | error, file left as it was                 |
| Expressions deeper than 100 levels are cut off, with exit code 0                                                                  | 150 nested `[`                                  | 101 nested `[`                                                         | error, file left as it was                 |

rasp formats its own output again until nothing changes, at most four times, and otherwise leaves the file as it was with an error. For a file that `buf format` changes again in its second run, the result is the one that buf settles on.

### Safety

- A file with a syntax error is never written. The error names the line and column that `buf build` names. `buf format` writes such files with exit code 0, and often without a part of the code.
- The output is parsed again. Its tokens must be the tokens of the input in the same order, apart from the changes that `buf format` makes on purpose: the order of imports and file options, empty declarations, separators and colons in message literals, `<` and `>` around message literals, and a comma after the last item of a list. The comments must be the same set of comments. If not, the file is left as it was, with an error.
- Limit: 100 nested levels.

### Choices

- The lexer, the parser, the syntax tree, the error positions and the layout are a port of the code of protocompile and buf, which is under the Apache License 2.0. LICENSE-APACHE and NOTICE have the terms.

## Protobuf lint

### What is covered

- `buf.yaml` of version v1beta1, v1 and v2, `buf.work.yaml`, the default without a file, `modules` with `includes` and `excludes`, lint settings for each module, and imports between the modules of a workspace.
- Every rule and category of each version, and comment ignores.
- `PROTOVALIDATE`: the values of the rules, CEL expressions with syntax, types and constant values, and the example values, which are checked by evaluating the standard, predefined and own rules. Regular expressions have the syntax and the linear time of RE2.
- The names of rules and categories in `lint` and `breaking` of all modules.
- `COMPILE`: syntax errors, missing imports, import cycles, names, numbers and ranges, options and their values, features and editions, extensions, JSON names, visibility.
- The files of Protocol Buffers that buf embeds. No process is started and nothing is downloaded.

### Not covered

A note or an error names each of these when it occurs:

- `plugins` and `policies` in `buf.yaml` need buf. Without it the run fails, unless `skip_plugins` is set.
- Modules of the Buf registry in `deps` are not downloaded. What comes from them is unknown, and nothing is reported from an unknown.
- An import that is not in the project and that a build with Maven, Gradle, sbt or Bazel adds, when there is no `buf.yaml`. The file is checked without it: nothing is reported that the import could explain, and the file is counted as skipped with the name of the import.
- Files with imports that are not there: their `PROTOVALIDATE` rules are not checked.
- Example values whose rule needs a named time zone, `getField` on something that is not a message or a map, or a list, map or message as the result.
- Own CEL rules that take more than 5 million steps, or patterns above the budget of a field.
- A selected file that belongs to no module.

These have no note:

- `breaking` is read only to check its names and paths. `buf breaking` itself is not part of this.
- A map with a key of type `bytes` in CEL gives a value where cel-go gives an error.
- `json_name` of enum values with `pb.enumvalue.json`.
- Inputs that make protocompile report an internal error.

### Differences on purpose

- Each `.proto` file is checked with the nearest `buf.yaml` or `buf.work.yaml` above it, as `buf lint` does in that folder. An old `buf.yaml` inside a module of an outer workspace belongs to that workspace, as in buf.
- A broken module does not stop the others. buf ends at the first module that does not compile, so rasp has more findings there.
- buf names one of several unknown rules in `ignore_only` at random, and reports an import cycle from a file that changes from run to run. rasp always names the first. Cycles of more than 500 files are shortened.
- After a list with several texts in an option, buf does not look for texts that are not UTF-8, and it can end with an internal error. rasp reports each of them.
- buf ends with an error without a place when a module has a message with `message_set_wire_format`. rasp checks the module.
- With an old copy of `google/protobuf/descriptor.proto` in the module, buf skips the rules for features that the copy does not know, such as `STRICT` exports. rasp always applies them, as they are written in the file that uses them.
- For a field whose type does not exist, buf adds "expected message type, found message type" with an empty name when the field is `lazy`, `packed` or `DELIMITED`. rasp reports only that the type does not exist.
- A repository with its own copy of `cpp_features.proto`, `java_features.proto` or `go_features.proto` in another folder defines the numbers in it twice. buf reports that in its embedded file, which is not in the repository. rasp names the files that need the embedded file as not checked, with the same reason.
- buf crashes with `assigning invalid type int32` for an example value of an enum or a wrapper type inside `repeated.items` or `map.values`. rasp checks the value.
- buf prints an example value of a message type as Go memory, with an address that changes from run to run. rasp prints the fields.
- A folder that is reached through more than one link is read once. buf reads it again for each link, and reports the names in it as duplicates.
- The text of an error in the YAML syntax of a configuration is our own. When `except` removes every rule, buf reports a bug in itself, and rasp says that no rules are left.
- Limits: 64 MB for a file, 40 nested folders, 200000 folders, 64 nested levels in option values, 100 MB for all names of a file.

## Terraform lint

The findings are those of `tflint --recursive` with its bundled ruleset 0.17.0. A syntax error or another error of a module has the rule `error`. The texts are our own.

### What is covered

- The 20 rules of the ruleset with all their options.
- `.tflint.hcl` and `.tflint.json`: `config`, `rule` and `plugin "terraform"` with `preset`, `varfile`, `variables`, `call_module_type`, `disabled_by_default` and `ignorable`.
- `.tf` and `.tf.json` files, override files, `terraform.tfvars` and `*.auto.tfvars`, `tflint-ignore` and `tflint-ignore-file`.
- Errors: syntax, names, types and values of variables, references that do not exist, modules in local folders with the values of their arguments, `count` and `for_each`.

### Not covered

- The rules of other plugins, such as aws, azurerm and google, need tflint. Without it the run fails, unless `skip_plugins` is set.
- Modules from a registry or a repository are not loaded, as in tflint without `terraform init`.
- Functions whose result rasp does not compute, such as `urlencode` or `cidrsubnet`, give an unknown value: an error that depends on the result is not found. The same holds for `file` and `templatefile` with a file above 16 MB.
- tflint stops with an error on some modules that its ruleset cannot read, 12 in the corpus: a provider source with a host name that is not valid, a module source with a wrong URL escape, and `for_each` in a `provider` block of OpenTofu. rasp runs its rules on them and does not report that error.
- `required_version` in a `tflint` block is not checked, because no tflint runs.
- JSON: `"source": "${x y}"` in a module is an error in tflint and not in rasp.
- `--fix`.

### Differences on purpose

- The configuration of the project folder holds for every folder that has none. With `tflint --recursive` it holds only for the project folder, or, with `--config`, also for the folders that have their own.
- tflint stops without a position for some broken modules and configurations. rasp gives the file, the line and the column.
- With an unknown rule in the configuration tflint stops. rasp reports it and runs the other rules.
- Local modules that call each other in a circle are always an error, also when `count` would end the circle, because `terraform init` fails on them. So are calls nested more than 10 levels.
- Two errors in one configuration: rasp stops at the first.
- `path.cwd` is the folder of the checked module, as when Terraform runs there. `tflint --recursive` gives the project folder for all modules.
- A folder whose name starts with a dot is checked when it has its own `.tflint.hcl`, except for `.terraform` and `.terragrunt-cache`. `tflint --recursive` skips all of them.
- `terraform.tfvars` in a folder without `.tf` files is not checked, as with `tflint --recursive`. A note names it.
- tflint wants to download its own ruleset when the configuration names a `source` or `version` for it. rasp has the rules and runs them.
- A path that belongs to more than one module is reported for each module by tflint. rasp prints an equal finding once.

### Bugs and surprises of tflint 0.66.0

| Behaviour                                                                                                                                    | Example                                           | rasp                 |
| -------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- | -------------------- |
| `default_branches` replaces the default list. The documentation says that it is added                                                        | `default_branches = ["dev"]` accepts `?ref=main`  | same as tflint       |
| A provider that is missing in `required_providers` and used by functions in two files: the finding is in a file that changes from run to run | `provider::x::f()` in `a.tf` and `b.tf`           | always the last file |
| The same local value in two files: the finding is in a file that changes from run to run                                                     | `locals { A-b = 1 }` in `a.tf` and `b.tf`         | always the last file |
| `terraform_deprecated_index` misses an index, or is at another column, in a JSON string with escapes                                         | `"\n${x.y.0}"`                                    | same as tflint       |
| A raw tab in a JSON file counts as two columns                                                                                               | any finding after a tab                           | same as tflint       |
| `output`, `moved` and `import` of a wrong shape in JSON are accepted                                                                         | `{"output": 1}`                                   | same as tflint       |
| An override of a `provider` with another `alias` changes the first provider of that name                                                     | `provider "p" { alias = "z" }` in `a_override.tf` | same as tflint       |
| `terraform.tfvars.json` is not read                                                                                                          | `{"a": 1}`                                        | same as tflint       |

### Choices

- The code is written from the public documentation of tflint and Terraform and from the output of the official binary. No source of them was read.

## Hostile files

`examples/fuzz.rs` makes changed files from the same corpus: deleted, copied and repeated parts, broken syntax, deep nesting, control characters and other scripts. It runs both formatters, both linters and the CEL expressions of protovalidate on a stack of 1 MB. The Protobuf files have the files that they import, and the kind `large` puts them into modules of more than 2.5 MB. It names and keeps each case that ends with an error, takes more than one second, needs more than 500 MB, or changes when it is formatted again. A case that takes more than one second runs up to four times again, and its fastest run counts. A crash, or a case that does not end within two minutes, ends the run, and the case is kept too. Memory is only measured on Linux. The output counts the cases that are still correct, for `cel` those whose expression is.

```sh
cargo build --release --locked -p rasp-infra --example fuzz
ulimit -s 1024
RUST_MIN_STACK=1048576 target/release/examples/fuzz WORK 1 3600
```

WORK is the folder of `scripts/infra-parity.py`. The number after it is the seed, the last one the seconds.

The last two runs had the seeds 91 and 92, 1500 seconds each, on Linux:

| Kind        | Cases  | Still correct | Slowest | Most memory |
| ----------- | ------ | ------------- | ------- | ----------- |
| `terraform` | 11,536 | 1,938         | 12 ms   | 0.8 MB      |
| `tflint`    | 11,536 | 1,821         | 0.21 s  | 0.8 MB      |
| `protobuf`  | 11,536 | 2,949         | 0.25 s  | 4.0 MB      |
| `buf`       | 11,536 | 1,548         | 0.22 s  | 2.4 MB      |
| `large`     | 11,536 | 724           | 2.1 s   | 415 MB      |
| `cel`       | 11,536 | 841           | 0.11 s  | 2.2 MB      |

No case crashed, ended with an error or changed when it was formatted again. The machine was busy with other programs. 17 cases of `large` took more than one second there, the four slowest with about 447,600 findings each. Run again one by one, each of the 17 took less than 0.9 seconds, with the time to read its files.

## Speed

`scripts/infra-speed.py` sorts the repositories of the corpus by their number of files and takes every tenth one, from the largest on. For `buf lint` it takes the outermost folders of the comparison that buf can compile, because buf checks no rule in the others. A repository without a configuration has an empty `buf.yaml` there. It runs the official program and rasp without saved results in turns, and compares the medians. Each runs five times, but not again after 15 seconds in all. A repository in which one of the two programs does not check every file, such as one with broken test files, is named and not measured.

```sh
python3 scripts/infra-speed.py WORK --rasp target/release/rasp
```

On a machine with four cores, with terraform 1.17.3, tflint 0.66.0 and buf 1.76.0:

| Program         | Measured repositories | Official | rasp   | In all      | Each                | Median     |
| --------------- | --------------------- | -------- | ------ | ----------- | ------------------- | ---------- |
| `terraform fmt` | 21 of 24              | 3.1 s    | 0.43 s | 7.4 times   | 3.0 to 16.3 times   | 3.8 times  |
| `tflint`        | 18 of 24              | 100.3 s  | 0.84 s | 119.7 times | 11.3 to 154.1 times | 24.6 times |
| `buf format`    | 24 of 25              | 13.0 s   | 2.21 s | 5.9 times   | 2.1 to 7.9 times    | 3.0 times  |
| `buf lint`      | 7 of 8                | 0.7 s    | 0.15 s | 4.8 times   | 4.6 to 5.3 times    | 4.9 times  |

In the smallest repositories the start of the programs is a large part of the time. The rest is not measured: `terraform fmt` rejects files in three repositories, tflint ends with an error in five and does not end within 300 seconds in one, and rasp names test files that it cannot check in one repository for `buf format` and one for `buf lint`.

## Limits of time

`[limits] timeout` holds for each file of all four parts. When a file takes longer, rasp names it, leaves it as it was, and the run fails. Work that a module of Protobuf files shares, such as the search for cycles, has the same limit, and then rasp names the folder of the module.
