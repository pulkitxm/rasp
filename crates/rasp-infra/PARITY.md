# Terraform and Protocol Buffers parity

Last update: 2026-12-22

| Part                 | Official tool        | Files compared | Identical                             | Different                                                   | Both reject    |
| -------------------- | -------------------- | -------------- | ------------------------------------- | ----------------------------------------------------------- | -------------- |
| Terraform formatting | terraform fmt 1.17.3 | 16355          | 14585                                 | 1262, all proven bugs of the official tool                  | 508            |
| Protobuf formatting  | buf format 1.76.0    | 13139          | 13129                                 | 8, all proven bugs of the official tool                     | 2              |
| Protobuf lint        | buf lint 1.76.0      | 20016          | see [Protobuf lint](#protobuf-lint)   | 0 findings; 3 configuration errors that buf words at random | 0              |
| Terraform lint       | tflint 0.66.0        | 19132          | see [Terraform lint](#terraform-lint) | 1, with a cause                                             | 15 directories |

All four parts are wired into `rasp fmt` and `rasp lint`, and rasp no longer downloads Terraform, tflint and buf. `tests/terraform_parity.rs`, `tests/tflint_parity.rs` and `tests/proto_parity.rs` compare the results with the official binaries.

## Terraform formatting

- Input: every `.tf`, `.tfvars` and `.tftest.hcl` file of 50 public repositories at pinned commits, listed below.
- No file is accepted by one tool and rejected by the other.
- A second run changes nothing in any file.
- About 53000 more files made by changing spaces, comments and line breaks of real files, and by generating programs from the grammar: 30163 identical, 22061 rejected by both, the others are the bugs below.
- Speed on the 16355 files, one after the other: 1.4 s for rasp-infra on one thread, 26 s (33 s of processor time) for `terraform fmt`.
- Size added to the binary: 130 kB, measured on a small program with the release settings of rasp, with and without the formatter.

### Differences, all bugs of terraform fmt 1.17.3

| Bug                                                                                                  | Input                                | terraform fmt              | rasp                               | Files in the corpus |
| ---------------------------------------------------------------------------------------------------- | ------------------------------------ | -------------------------- | ---------------------------------- | ------------------- |
| A block label with a `%`, or with `$` next to other text, is deleted                                 | `resource "a" "%s" {}`               | `resource "a" {}`          | label kept                         | 1262                |
| A comment before a block label is deleted                                                            | `resource /* c */ "a" {}`            | `resource "a" {}`          | comment kept                       | 0                   |
| An index that is only `true`, `false` or `null` is deleted, and the file no longer parses            | `a = b[null]`                        | `a = b[]`                  | index kept                         | 0                   |
| A number and a legacy index after a space are joined, which changes the value                        | `a = 1 .0`                           | `a = 1.0`                  | `a = 1 .0`                         | 0                   |
| Removing `"${ }"` around a value with a line comment or a heredoc gives a file that no longer parses | `a = "${ # c` and `x}"` on two lines | `a = # c` and `x`          | parentheses, or the string is kept | 0                   |
| `"${"${x}"}"` loses one level at each run, so the second run changes the file again                  | `a = "${"${x}"}"`                    | `a = "${x}"`, then `a = x` | `a = x`                            | 0                   |

### Safety

- The output is parsed again. Its tokens and comments must be the ones that were meant to be written, and its syntax tree must be equal to the tree of the input, apart from the changes that `terraform fmt` makes on purpose: quoted labels, `"${x}"` to `x`, and old type names in `variable` blocks. If not, the file is left as it was, with an error.
- Limits: 128 nested levels, 1000 operators in one expression. A file above a limit is left as it was, with an error.

### Choices

- Through `rasp lint` each `.proto` file is checked with the nearest `buf.yaml` or `buf.work.yaml` above it, as `buf lint` does in that directory. buf from the root of the project ignores a configuration inside a workspace, so the two differ in 4 of 843 modules with an own configuration. In all 4 rasp gives the findings of buf in the nested directory.
- The lexer and the parser are new. `hcl-edit` rejects 9 of the 16355 files that Terraform accepts, accepts 2 that Terraform rejects, and does not give the tokens that a formatter of tokens needs.
- The code is written from the public HCL specification and from the output of the official binary. No source of Terraform, HCL or tflint was read.
- Message texts are our own.

## Protocol Buffers formatting

- Input: every `.proto` file of 56 public repositories at pinned commits, listed below.
- The two files that both tools reject are rejected at the same line and column.
- A second run changes nothing in any file.
- 13000 more files made by changing spaces, comments, line breaks and tokens of real files: every file that buf rejects is rejected at the same line and column, and every other difference is one of the bugs below.
- 36000 more files made with random changes of tokens and comments, in the table "Changed files" below.
- Speed on the 7450 files of googleapis/googleapis: 4.1 s of processor time for rasp-infra (4.9 s on one thread), 36 s of processor time for `buf format` on the directory. The machine was busy with other work.
- Size added to the binary: 270 kB, measured as for Terraform.

### Differences, all bugs of buf format 1.76.0

| Bug                                                                                                                               | Input                                           | buf format                                                             | rasp                                       | Files in the corpus |
| --------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------- | ---------------------------------------------------------------------- | ------------------------------------------ | ------------------- |
| Code of a file with a syntax error is deleted, with exit code 0                                                                   | `map<, int32> a = 1;`                           | `map<int32> a = 1;`                                                    | error, file left as it was                 | 2                   |
| A placeholder in a template is torn apart, with exit code 0                                                                       | `package {NAME};`                               | `package {`, `NAME` and `}` on three lines                             | error, file left as it was                 | 3                   |
| The second run changes the file again: a comment after a value moves or changes its form, a space between two comments disappears | `b: true, // c` in a message literal            | `b: true // c`, then `b: true /* c */`, then `/* c */` on its own line | `/* c */` on its own line, which buf keeps | 2                   |
| A comment before a comma that is removed from a message literal is deleted                                                        | `{b: 1 /* c */, d: 2}`                          | `b: 1` and `d: 2`                                                      | comment kept                               | 1                   |
| A character that is not Protocol Buffers is deleted, with exit code 0                                                             | `message A {} $`                                | `message A {}`                                                         | error, file left as it was                 | 0                   |
| A file with a byte that is not UTF-8, or with a zero byte before the end, becomes empty, with exit code 0                         | `a`, a zero byte, `b`                           | empty file                                                             | error, file left as it was                 | 0                   |
| Two values of one repeated option change places when the name of one of them has a comment                                        | `option (a) = 1;` and `option (a /* c */) = 2;` | the second one first                                                   | error, file left as it was                 | 0                   |
| Expressions deeper than 100 levels are cut off, with exit code 0                                                                  | 150 nested `[`                                  | 101 nested `[`                                                         | error, file left as it was                 | 0                   |

Note on the second run: rasp formats its own output again until nothing changes, at most four times, and otherwise leaves the file as it was with an error. For the two files the result is what `buf format` gives when it runs twice: `examples/internal/proto/examplepb/a_bit_of_everything.proto` of grpc-ecosystem/grpc-gateway and `src/google/protobuf/unittest.proto` of protocolbuffers/protobuf.

### Changed files

24 runs of 1500 files each. Every file is a real file with a few random changes: a comment, a token, a line break or a declaration is added, removed or copied, or two lines change places. Most of the results are not valid Protocol Buffers.

| Result                                                                                     | Files | Example                                                         |
| ------------------------------------------------------------------------------------------ | ----- | --------------------------------------------------------------- |
| Identical                                                                                  | 27133 |                                                                 |
| Both reject                                                                                | 2116  | `message {}`                                                    |
| Only rasp rejects: a syntax error that `buf build` reports too, with the same position     | 6491  | `int32 ,port = 3;`, where `buf format` deletes the comma        |
| Only rasp rejects: no error in `buf build`, but `buf format` deletes code                  | 36    | `= 3 [deprecated = true];` alone in a message, which is deleted |
| Different: the second run of `buf format` changes the file again, the last one equals rasp | 217   | `b: true, // c` in a message literal                            |
| Different: `buf format` deletes a comment                                                  | 7     | `{b: 1 /* c */, d: 2}`                                          |

- In 1162 of the 6491 files a count of the words shows no loss in the output of `buf format`. They are still files with a syntax error, for example `message A ;{}`. rasp formats a file with a syntax error only when nothing is lost and one run is enough.
- rasp rejects no valid file that `buf format` formats without a loss.
- A second run of rasp changes nothing in any of the files.

### Safety

- The output is parsed again. Its tokens must be the tokens of the input in the same order, apart from the changes that `buf format` makes on purpose: the order of imports and file options, empty declarations, separators and colons in message literals, `<` and `>` around message literals, and a comma after the last item of a list. The comments must be the same set of comments. If not, the file is left as it was, with an error.
- Limits: 100 nested levels. buf has no limit for declarations.

### Choices

- The lexer, the parser, the syntax tree, the error positions and the layout are a port of the code of protocompile and buf, which is under the Apache License 2.0. LICENSE-APACHE and NOTICE have the terms.
- The syntax tree keeps every token, comment and position, so that lint rules can use it.

## Protobuf lint

The module `buf` gives the findings of `buf lint --error-format=json`: path, first and last line and column, rule and message text. A finding counts as identical only when all of them are equal, and a module only when all its findings are.

| Input                                                                                            | Modules | Files | Identical modules | Identical findings | Different |
| ------------------------------------------------------------------------------------------------ | ------- | ----- | ----------------- | ------------------ | --------- |
| googleapis/googleapis, every package with the default rules                                      | 231     | 9336  | 231               | 88337              | 0         |
| 56 other public repositories                                                                     | 694     | 4514  | 694               | 50322              | 0         |
| Repositories with their own configuration, the lint test data of buf, and changed configurations | 979     | 6166  | 976               | 20954              | 3         |
| 252 small own cases for the compile checks                                                       | 252     | 252   | 252               | 1114               | 0         |
| Real files with random changes of tokens                                                         | 2200    | 2200  | 2195              | 19923              | 15        |
| Random protovalidate rules                                                                       | 700     | 1400  | 700               | 26630              | 0         |
| Random CEL expressions in rules, checked for syntax and types                                    | 600     | 1800  | 599               | 207997             | 1         |
| Random rules with example values                                                                 | 346     | 420   | 346               | 37346              | 0         |
| Random own CEL rules with example values, many with an error at run time                         | 95      | 95    | 78                | 691                | 17        |
| Random `lint` and `breaking` settings for one or two modules, with wrong names and paths         | 2000    | 1166  | 2000              | 3690               | 0         |

- The repositories are the ones listed below under "Protocol Buffers", with cncf/xds at `4d933fe32d2f` and cel.dev/expr `v0.27.0`. A changed configuration is a real module with a random `buf.yaml` of version v1beta1, v1 or v2: rules, categories, `except`, `ignore`, `ignore_only`, suffixes, `rpc_allow_*` and comment ignores.
- The expected findings have 46 rules and `COMPILE`. Every rule of buf 1.76.0 that can report something occurs in them.
- For 136 modules of the third row and 1257 of the last row buf stops with an error. rasp stops with the same error, except in the 3 cases below, and except for the text of an unknown key.
- 424 of the findings in the second row are from `PROTOVALIDATE`, 24 of them for example values. All of them are in the test data of buf and protovalidate: the other public repositories have 0, and the 34 files of them that import protovalidate are identical.
- 54000 random CEL expressions were also evaluated with cel-go: 53463 give the same value, the same error or the same compile error.
- Speed on the 231 modules of googleapis, one after the other on a busy machine: 9.9 s of processor time for rasp-infra, which includes reading the expected findings, and 135 s for `buf lint`, which includes 231 starts of the program.

### Differences

| Cause                                                                                                                                                  | Count            | Example                                                                                            |
| ------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------- | -------------------------------------------------------------------------------------------------- |
| More than one unknown rule in `ignore_only`: buf names one of them at random                                                                           | 3 modules        | `"IMPORT_USED"` or `"FIELD_NOT_REQUIRED" is not a known rule or category ID`                       |
| Damaged syntax from random changes: another text, or an error found by only one of the two                                                             | 5 of 2200 files  | `extend google.protobuf. {`: buf names an empty message type, rasp the package                     |
| A global name with a leading dot as the variable of a CEL macro                                                                                        | 1 of 600 modules | `[1, 2].filter(.this, true)`: buf reports the type `list(t.All)`, rasp `list(int)`                 |
| Own CEL rules that need something from the list below: 9 with a list as the result, 4 with `getField`, 3 with a time zone, 1 with `bytes` as a map key | 17 of 95 modules | `[1, 2]` as a rule: buf stops with `resolved to an unexpected type []ref.Val`, rasp gives a notice |

Only the first occurs outside random input, and only in the changed configurations.

Two bugs of buf 1.76.0 are not copied:

- It crashes with `assigning invalid type int32` for an example value of an enum or a wrapper type inside `repeated.items` or `map.values`. rasp checks the value.
- It prints an example value of a message type as Go memory, such as `&{{} [] [] 0xc000012345}`, with an address that changes from run to run. rasp prints the fields, such as `seconds:4 nanos:5`. The comparison ignores this part of the message.

### What is covered

- `buf.yaml` of version v1beta1, v1 and v2, `buf.work.yaml`, the default without a file, `modules` with `includes` and `excludes`, lint settings for each module, and imports between the modules of a workspace.
- Every rule and category of each version, and comment ignores.
- `PROTOVALIDATE`: the values of the rules, CEL expressions with syntax, types and constant values, and the example values, which are checked by evaluating the standard, predefined and own rules. Regular expressions have the syntax and the linear time of RE2.
- The names of rules and categories in `lint` and `breaking` of all modules.
- `COMPILE`: syntax errors, missing imports, import cycles, names, numbers and ranges, options and their values, features and editions, extensions, JSON names, visibility. When a module does not compile, only these findings are given, as in buf.
- The files of Protocol Buffers that buf embeds. No process is started and nothing is downloaded.

### Not covered

Each of these gives a notice, not a finding:

- Modules of the Buf registry in `deps` are not downloaded. What comes from them is unknown, and nothing is reported from an unknown: no missing import, no unknown name, no unused import.
- `plugins` and `policies` in `buf.yaml` are not run.
- Some example values, when the rule needs one of these. The notice is given only for a file with such a rule, and no file of the public repositories has one:
  - a named time zone, such as `this.getHours("America/New_York")`: rasp has no time zone data. about 215 of the 54000 random expressions;
  - `getField` on something that is not a message or a map, such as `getField(1, "a")`: about 230;
  - a list, map or message as the result, or in the text of an error, such as `[1, "a"].join()`: about 40.
- Files with imports that are not there: their `PROTOVALIDATE` rules are not checked.

These have no notice:

- `breaking` is read only to check its names and paths. `buf breaking` itself is not part of this.
- About 12 of the 54000 random expressions give a value where cel-go gives an error, such as a map with a key of type `bytes`.
- `json_name` of enum values with `pb.enumvalue.json`, exports of files with `STRICT` visibility, the values in `feature_support`, and string values that are not UTF-8.
- Inputs that make protocompile report an internal error.

### Choices

- The text of an error in the YAML syntax of a configuration is our own, also for an unknown key: `lint: field foo not found` without the line. When `except` removes every rule, buf reports a bug in itself, and rasp says that no rules are left.
- With an import cycle buf reports the cycle from a file that changes from run to run. rasp always starts at the first path.
- The code is a port of buf and protocompile, which are under the Apache License 2.0. Where a rule of `PROTOVALIDATE` checks a pattern, the texts are those of the Go package `regexp/syntax`.
- Size added to the binary: 1.5 MB on top of the formatter, without `regex` and `serde_yaml_ng`, which rasp already has.
- Limits: 64 MB for a file, 40 nested directories, 200000 directories, 64 nested levels in option values.

## Terraform lint

The module `tflint` gives the findings of `tflint --recursive` with the bundled ruleset 0.17.0: path, line, column and rule. A syntax error or another error of a module has the rule `error` and is compared by position too. The texts are our own.

| Input                                                                        | Directories | Identical findings | Only tflint | Only rasp |
| ---------------------------------------------------------------------------- | ----------- | ------------------ | ----------- | --------- |
| 51 public repositories, no configuration                                     | 10306       | 37075              | 0           | 1         |
| 52 public repositories, `preset = "all"`                                     | 10506       | 113184             | 0           | 0         |
| 5 configurations of real repositories, each on a part of the repositories    | 6241        | 24960              | 0           | 0         |
| 2 own configurations with the options of the rules, on 1992 directories each | 3984        | 24233              | 0           | 0         |

- The repositories are the ones listed below under "Terraform", with Checkmarx/kics at `9ba017f45f58` and GoogleCloudPlatform/cloud-foundation-fabric at `e6005a63339f`. They have 19119 `.tf` and 13 `.tf.json` files. hashicorp/terraform-provider-kubernetes is only in the second row: with no configuration tflint did not finish in 400 seconds. One directory with a file of 1.86 MB is left out of the second row for the same reason.
- The configurations of the third row come from GoogleCloudPlatform/cluster-toolkit, GoogleCloudPlatform/cloud-foundation-fabric, philips-labs/terraform-aws-github-runner, nozaq/terraform-aws-secure-baseline and Azure/terraform, without the `plugin` blocks of other plugins, which cannot be installed without a download.

| Rule                                | No configuration  | `preset = "all"` |
| ----------------------------------- | ----------------- | ---------------- |
| error                               | 893               | 894              |
| terraform_comment_syntax            | not in the preset | 7990             |
| terraform_deprecated_index          | 1119              | 1210             |
| terraform_deprecated_interpolation  | 1103              | 1123             |
| terraform_deprecated_lookup         | 219               | 219              |
| terraform_documented_outputs        | not in the preset | 5145             |
| terraform_documented_variables      | not in the preset | 16395            |
| terraform_empty_list_equality       | 4                 | 4                |
| terraform_map_duplicate_keys        | 10                | 10               |
| terraform_module_pinned_source      | 9                 | 9                |
| terraform_module_version            | 22                | 22               |
| terraform_naming_convention         | not in the preset | 9867             |
| terraform_required_providers        | 5033              | 5242             |
| terraform_required_version          | 5747              | 5924             |
| terraform_standard_module_structure | not in the preset | 35602            |
| terraform_typed_variables           | 16480             | 16532            |
| terraform_unused_declarations       | 6436              | 6459             |
| terraform_unused_required_providers | not in the preset | 537              |

`terraform_module_shallow_clone` runs only with its own `rule` block, in tflint too: 13 identical findings with the last row of the first table. `terraform_json_syntax` and `terraform_workspace_remote` find nothing in these files and are compared with own cases only.

### Changed and generated input

| Input                                                                                                                                                            | Cases | Different |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----- | --------- |
| Real `.tf` files with deleted, doubled or changed tokens                                                                                                         | 1900  | 0         |
| Generated and changed `.tf.json` files                                                                                                                           | 401   | 0         |
| Each of the 20 rules without a block, with `enabled = true` and with `enabled = false`, under every preset of the plugin, with and without `disabled_by_default` | 492   | 0         |
| Small configurations with a wrong or unusual value                                                                                                               | 111   | 2         |
| Values from `variables` and `terraform.tfvars` for variables of each type                                                                                        | 135   | 1         |
| Random modules for the rules, `preset = "all"`                                                                                                                   | 750   | 0         |
| A variable of one type given to a module variable of another type, 16 types                                                                                      | 256   | 0         |
| Random expressions in `count`, `for_each` and arguments of modules                                                                                               | 300   | 21        |

All small and generated cases together have 14959 identical positions of errors.

### Differences

| Cause                                                                                                                                                                                                         | Where                                                           | Kind                   |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- | ---------------------- |
| The directory has its own `.tflint.hcl`, and tflint stops without a position: a plugin that is not installed, or an option that is no longer valid. For a plugin rasp runs the other rules and gives a notice | 12 directories in 4 repositories                                | no position to compare |
| tflint stops without a position because of a file with wrong values                                                                                                                                           | 3 directories of bridgecrewio/checkov                           | no position to compare |
| `module = false` in `config`: tflint stops without a position, rasp reports line 2, column 3                                                                                                                  | 1 finding, `.tflint.hcl` of nozaq/terraform-aws-secure-baseline | no position to compare |
| Random expressions with several mistakes in one another: rasp misses a second error or puts it elsewhere, such as `count = "x${urlencode(true)}"`, where rasp does not compute `urlencode`                    | 21 of 300 random cases, none in a real file                     | not covered            |
| `!null` for a variable with a type: the error is one column earlier                                                                                                                                           | 1 own case                                                      | not covered            |
| `required_version` in a `tflint` block is not checked, because no tflint runs                                                                                                                                 | 1 own case                                                      | on purpose             |
| Two errors in one configuration: rasp stops at the first                                                                                                                                                      | 1 own case                                                      | on purpose             |
| JSON: `"source": "${x y}"` in a module is an error in tflint and not in rasp                                                                                                                                  | 1 own case                                                      | not covered            |
| Wrong text in `variables`, or a missing file in `varfile`: tflint names a file that does not exist, such as `<input-value>`, or none. rasp names the configuration, or the missing file                       | own cases                                                       | no position to compare |

### Bugs and surprises of tflint 0.66.0

| Behaviour                                                                                            | Example                                           | rasp                 |
| ---------------------------------------------------------------------------------------------------- | ------------------------------------------------- | -------------------- |
| `default_branches` replaces the default list. The documentation says that it is added                | `default_branches = ["dev"]` accepts `?ref=main`  | same as tflint       |
| The same local value in two files: the finding is in a file that changes from run to run             | `locals { A-b = 1 }` in `a.tf` and `b.tf`         | always the last file |
| `terraform_deprecated_index` misses an index, or is at another column, in a JSON string with escapes | `"\n${x.y.0}"`                                    | same as tflint       |
| A raw tab in a JSON file counts as two columns                                                       | any finding after a tab                           | same as tflint       |
| `output`, `moved` and `import` of a wrong shape in JSON are accepted                                 | `{"output": 1}`                                   | same as tflint       |
| An override of a `provider` with another `alias` changes the first provider of that name             | `provider "p" { alias = "z" }` in `a_override.tf` | same as tflint       |
| `terraform.tfvars.json` is not read                                                                  | `{"a": 1}`                                        | same as tflint       |
| A file of 1.86 MB does not finish in 11 minutes with `preset = "all"`                                | the directory left out above                      | finishes             |

### Speed and size

- The 10306 directories without configuration: 3.3 to 6.1 s for rasp-infra on one thread, which includes reading the expected findings. The runs of tflint for the same directories took 2366 s in total, on a machine with other work.
- One after the other on a quiet machine: cloudposse/terraform-aws-components 36.8 s for tflint and 0.24 s for rasp-infra, brikis98/terraform-up-and-running-code 7.5 s and 0.03 s, Azure/terraform-azurerm-aks 1.2 s and 0.05 s.
- Size added to the binary: 625 kB on top of the formatter, measured on a small program with the release settings of rasp. The four parts together add 2.4 MB.

### What is covered

- The 20 rules of the ruleset with all their options.
- `.tflint.hcl` and `.tflint.json`, in the root or in each directory: `config`, `rule` and `plugin "terraform"` with `preset`, `varfile`, `variables`, `call_module_type`, `disabled_by_default` and `ignorable`.
- `.tf` and `.tf.json` files, override files, `terraform.tfvars` and `*.auto.tfvars`, `tflint-ignore` and `tflint-ignore-file`.
- Errors: syntax, names, types and values of variables, references that do not exist, modules in local directories with the values of their arguments, `count` and `for_each`.
- A path that belongs to more than one module, such as a module called from two places, is reported for each module by tflint. rasp prints an equal finding once.

### Not covered

- The rules of other plugins, such as aws, azurerm and google, and of own plugins. A notice names each plugin and each rule that is not run.
- Modules from a registry or a repository are not loaded, as in tflint without `terraform init`.
- Functions whose result rasp does not compute, such as `urlencode` or `cidrsubnet`, give an unknown value: an error that depends on the result is not found.
- `--fix`.

### Choices

- The code is written from the public documentation of tflint and Terraform and from the output of the official binary. No source of them was read.
- A module that calls itself, or calls nested more than 10 levels, give an error.

## How to compare

`cargo run --release -p rasp-infra --example compare -- hcl|proto INPUT_DIR EXPECTED_DIR`, where `EXPECTED_DIR` holds the output of the official tool. A file the official tool rejects is missing from `EXPECTED_DIR`.

`cargo run --release -p rasp-infra --example compare_buf_lint -- DIRECTORY...` compares the lint findings. Each directory, or each directory in it, holds a module and a file `want.json` with the output of `buf lint --error-format=json` as one list.

`cargo run --release -p rasp-infra --example compare_tflint -- INPUT_DIR EXPECTED_DIR [CONFIG]` compares the lint findings of each repository in `INPUT_DIR` with a file of the same name in `EXPECTED_DIR`, which holds a list of file, line, column and rule.

The repositories come from the public Go module mirror, which gives the content of a repository at a commit without its nested Go modules and `vendor` directories.

## Next

Nothing is open for the files compared here. Possible later work, in this order:

1. The few protovalidate expressions that give a notice: lists as a result, `getField` with a number, and time zones.
2. `urlencode` and the other functions that the Terraform lint does not compute, which matter only in random cases so far.
3. The rules of the aws, azurerm and google plugins of tflint.

## Repositories

### Terraform

| Repository                                                  | Commit         | Files |
| ----------------------------------------------------------- | -------------- | ----- |
| antonbabenko/terraform-best-practices                       | `ad36b0f3e40e` | 27    |
| aquasecurity/tfsec                                          | `b692c20b68c0` | 65    |
| aquasecurity/trivy                                          | `86cdabeeda65` | 45    |
| aws-ia/terraform-aws-eks-blueprints                         | `fc40e6461578` | 167   |
| awslabs/data-on-eks                                         | `07e2c34e4ae8` | 56    |
| Azure/terraform                                             | `00a469f14949` | 669   |
| Azure/terraform-azurerm-aks                                 | `58ffc7c71a36` | 54    |
| bridgecrewio/checkov                                        | `7a6782e3d81e` | 1571  |
| bridgecrewio/terragoat                                      | `d311606c25dc` | 36    |
| brikis98/terraform-up-and-running-code                      | `v0.3.0`       | 265   |
| cloudflare/terraform-provider-cloudflare                    | `0e040ec1e5f2` | 2706  |
| cloudposse/atmos                                            | `6f7a5dd68730` | 53    |
| cloudposse/terraform-aws-components                         | `1f74a966a0b4` | 1809  |
| cloudposse/terraform-null-label                             | `38364d79c108` | 35    |
| digitalocean/terraform-provider-digitalocean                | `f6692270fb78` | 29    |
| GoogleCloudPlatform/cluster-toolkit                         | `a7165750089a` | 550   |
| gruntwork-io/terragrunt                                     | `6947edb5d4ef` | 1256  |
| gruntwork-io/terragrunt-infrastructure-modules-example      | `c92167d51cf9` | 32    |
| gruntwork-io/terratest                                      | `2a4ddaf933f9` | 184   |
| hashicorp/learn-terraform-provision-eks-cluster             | `20816e4bcc75` | 4     |
| hashicorp/terraform-provider-aws                            | `b8b7fee0e5cf` | 102   |
| hashicorp/terraform-provider-azurerm                        | `0c50f4d4a0b4` | 615   |
| hashicorp/terraform-provider-google                         | `e0751db135cc` | 22    |
| hashicorp/terraform-provider-kubernetes                     | `5ed67ab7c903` | 378   |
| infracost/infracost                                         | `ef58d90e50bc` | 1     |
| kube-hetzner/terraform-hcloud-kube-hetzner                  | `17e4746de8c4` | 44    |
| kubernetes-sigs/kubespray                                   | `bb9bd87210c1` | 93    |
| kubernetes/k8s.io                                           | `6eae8b2cee71` | 466   |
| kubernetes/kops                                             | `acf03d0bc1c6` | 83    |
| nozaq/terraform-aws-secure-baseline                         | `cca3f4229dbf` | 85    |
| oracle/terraform-provider-oci                               | `1708ee1be463` | 1928  |
| philips-labs/terraform-aws-github-runner                    | `dfbaeed50cdf` | 145   |
| poseidon/typhoon                                            | `36754cc03841` | 156   |
| runatlantis/atlantis                                        | `4e77777115c1` | 121   |
| segmentio/stack                                             | `76da16f2e0fd` | 19    |
| tenable/terrascan                                           | `dafb3e0ad728` | 156   |
| terraform-aws-modules/terraform-aws-alb                     | `6c6e48c10d45` | 28    |
| terraform-aws-modules/terraform-aws-ec2-instance            | `294fb8928bc0` | 16    |
| terraform-aws-modules/terraform-aws-ecs                     | `60b428812ddc` | 64    |
| terraform-aws-modules/terraform-aws-eks                     | `91b8a8d944e3` | 87    |
| terraform-aws-modules/terraform-aws-iam                     | `55514b7873c4` | 99    |
| terraform-aws-modules/terraform-aws-lambda                  | `851d20939b25` | 99    |
| terraform-aws-modules/terraform-aws-rds                     | `175da043429c` | 104   |
| terraform-aws-modules/terraform-aws-s3-bucket               | `9afa4fc8c8f1` | 105   |
| terraform-aws-modules/terraform-aws-security-group          | `58d8e895915f` | 441   |
| terraform-aws-modules/terraform-aws-vpc                     | `b3abd6df2ecf` | 77    |
| terraform-google-modules/terraform-example-foundation       | `4930e0a36cdf` | 295   |
| terraform-google-modules/terraform-google-kubernetes-engine | `068af04e164a` | 541   |
| terraform-google-modules/terraform-google-network           | `91352bed3014` | 255   |
| terraform-google-modules/terraform-google-project-factory   | `eeda8a6ece82` | 117   |

### Protocol Buffers

| Repository                         | Commit         | Files |
| ---------------------------------- | -------------- | ----- |
| apache/arrow                       | `45918a90a6ca` | 8     |
| apache/pulsar                      | `4c6c59b4608c` | 23    |
| argoproj/argo-cd                   | `719d6a9c252e` | 14    |
| bufbuild/buf                       | `54f2ebe9150b` | 1215  |
| bufbuild/protovalidate             | `c550962b2837` | 156   |
| cilium/cilium                      | `a290ffee936d` | 21    |
| connectrpc/connect-go              | `af0628229ae9` | 10    |
| containerd/containerd              | `d8d2b79e1dfc` | 39    |
| cosmos/cosmos-sdk                  | `c080468085b3` | 147   |
| cosmos/ibc-go                      | `7a6507b460c4` | 38    |
| dapr/dapr                          | `e3e7e58cd19b` | 40    |
| envoyproxy/data-plane-api          | `4a59c801dd8b` | 734   |
| envoyproxy/envoy                   | `41dddb2e5244` | 921   |
| envoyproxy/protoc-gen-validate     | `3b9f21bb5c82` | 8     |
| etcd-io/etcd                       | `0461b3fa51eb` | 13    |
| gogo/protobuf                      | `f67b8970b736` | 179   |
| google/gvisor                      | `e0c1beecd5d7` | 25    |
| googleapis/googleapis              | `9fe792aa92a6` | 7450  |
| grafana/loki                       | `b04af08b1b59` | 4     |
| grafana/mimir                      | `ff4c9cc46751` | 35    |
| grafana/pyroscope                  | `9cd4ab0a12ca` | 6     |
| grafana/tempo                      | `aed05911d519` | 4     |
| grpc-ecosystem/grpc-gateway        | `bb9b89ea8ac0` | 27    |
| grpc/grpc-go                       | `80aaccd1c867` | 10    |
| grpc/grpc-java                     | `6f5fccee9f09` | 198   |
| hashicorp/consul                   | `f0d9b47d7afd` | 20    |
| hashicorp/nomad                    | `d7d6b9c28442` | 10    |
| hashicorp/vault                    | `f538631581fd` | 7     |
| istio/api                          | `da47f9e153ad` | 110   |
| istio/istio                        | `87697bfb112a` | 7     |
| jaegertracing/jaeger-idl           | `d527eb18706a` | 13    |
| kubernetes/api                     | `1677a6978b69` | 60    |
| kubernetes/kubernetes              | `471bc4539b3d` | 5     |
| libp2p/go-libp2p                   | `12643726f44c` | 13    |
| meshtastic/protobufs               | `8017acbb0828` | 29    |
| milvus-io/milvus                   | `47db62d4881b` | 2     |
| moby/buildkit                      | `2cc98c0d6685` | 16    |
| onnx/onnx                          | `db5bc99bc777` | 8     |
| open-telemetry/opentelemetry-proto | `ac022ea9db50` | 11    |
| pingcap/kvproto                    | `337d4a9121e7` | 55    |
| pingcap/tipb                       | `50c2ce536d1a` | 27    |
| prometheus/client_model            | `fb95bb19ec55` | 1     |
| prometheus/prometheus              | `032e10b20723` | 4     |
| protocolbuffers/protobuf           | `10df21ed5e06` | 256   |
| qdrant/qdrant                      | `016542aa5deb` | 18    |
| ray-project/ray                    | `f4b041596166` | 60    |
| seaweedfs/seaweedfs                | `7a00b475bdb6` | 22    |
| signalapp/libsignal                | `4beb029d8a94` | 48    |
| signalapp/Signal-Android           | `142bdc57c922` | 28    |
| spiffe/spire                       | `245f1ace0060` | 3     |
| SteamDatabase/Protobufs            | `184badc242da` | 531   |
| temporalio/api                     | `13ddbfdd06c1` | 72    |
| temporalio/temporal                | `ac1d1742f5d0` | 38    |
| tensorflow/serving                 | `c5dade37bcee` | 37    |
| tensorflow/tensorflow              | `12c2892ea18e` | 276   |
| vitessio/vitess                    | `69b9833c5ef0` | 27    |
