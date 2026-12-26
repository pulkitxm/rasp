# INF: Terraform, GitHub workflows and Protocol Buffers

Branch `infra-far`, made from `train-ci-parts` at c1f7ce46. The newest `train-ci-parts` (f0d11bc5) is merged, because `main` did not hold #982 yet.

Compared with terraform 1.17.3, tflint 0.66.0 with its bundled ruleset, actionlint 1.7.12 with shellcheck 0.12.0, and buf 1.76.0.

## Result

- Six commits: five faults repaired, and the second part of the task (#951) done.
- On the real projects the first run already matched the official tools, apart from the known differences below. The five faults were found with changed copies of real files and with files written by hand. None of the real projects contains one of them, so the findings there are the same before and after.
- The second part does change real projects: 1,525 more findings in 60 projects, with nothing reported that an import could explain in the checks below.

## Results on the projects

This table compares the state after the first two commits with the official tools. The next table shows that the later commits change nothing on these copies.

The versions come from the public Go module mirror, because the session may not read other repositories on GitHub. 111 projects have files of this area: 26 with Terraform, 98 with workflows, 61 with Protocol Buffers.

| Check | Files | Same as the official tool | Different |
| --- | --- | --- | --- |
| terraform fmt | 6,908 in 26 projects | 6,847, and 39 that both refuse | 20 where terraform fmt needs more than one run for the same result, 2 where it deletes a label or a comment |
| tflint | 6,603 in 26 projects | 7,499 findings | No finding only in one of the two in a folder that both check. tflint stops in 278 folders, where rasp has 338 more findings. In 7 folders only tflint has an error (test data of opentofu). 111 folders were compared without the configuration that needs a download |
| actionlint | 1,311 in 98 projects | 2,157 places | 14 only in actionlint (one nested file), 8 only in rasp (see "Known differences") |
| buf format | 13,152 in 61 projects | 13,132, and 17 that do not compile in either | 3 different (one file where buf drops a comment, one documented, one in a skipped folder) |
| buf lint | 13,152 in 61 projects | 37,031 findings | 6 only in buf (documented). buf stops in 68 modules, where rasp has 52,118 more findings |

rasp before and after, on the same copies:

| Check | Before | After |
| --- | --- | --- |
| Terraform lint, findings on 26 projects | 8,371 | 8,371, all equal |
| Protocol Buffers, only the `.proto` files and the buf configuration, findings on 61 projects | 85,050 | 85,050, all equal |
| Protocol Buffers as a user runs it (5,702 files in 60 projects, with their build files), findings | 36,714 | 38,239 |
| the same run, files named as waiting for an import | 152 | 152 |
| googleapis, findings | 94,504 | 94,504 |

No commit changes the checks of workflows.

Changed copies:

| Kind | Amount | Result |
| --- | --- | --- |
| Workflows | 35,000 | 5 differ, all with a byte order mark in the middle of the file, see "For others" |
| Terraform | about 18,000 | four faults, repaired below. The rest are known differences |
| `.proto` files | about 5,000 | one fault, repaired below. The rest are follow-up errors in files that both refuse |
| Modules with several `.proto` files | 1,200 | no fault |
| Terraform expressions, by hand | 147 | 143 same. The other four are results that rasp does not compute |

## Faults and fixes

| Commit | Before | Now |
| --- | --- | --- |
| Check a .proto file whose import only the build adds, and name the import | The file was left out, and its own mistakes were not reported | See "The second part" |
| Report an import inside a definition once, for its place | `message A { import "x.proto"; }` gave a second error about the missing file | One error, as in buf |
| Report a Terraform block with too few or too many names | `data "aws_ami" {}`, `provider {}`, `terraform "x" {}` and others passed without a word | An error at the place that tflint names. The findings of the rules stay |
| Read a Terraform version like 1.0.0rc1, and refuse a wrong build name | `>= 1.2.0beta1` was an error, which also stopped every rule. `1.0.0+` and `1.0.0-a_b` passed | Read as Terraform reads them |
| Report a provider source that Terraform refuses | `source = "a//b"` passed without a word | An error at the value |
| Name a missing version beside a missing source of a provider | Only the missing source was named | Both are named, as in tflint |

Each repair has a test, and each of these tests was run on the state before its repair and failed there.

## The second part (#951)

A `.proto` file whose import is not in the project, and that a build with Maven, Gradle, sbt or Bazel adds, is now checked without that import.

- What can come from the missing file is unknown, and nothing is reported from an unknown: no missing type, no unused import, no wrong option.
- What is certain is reported, for example a name in the wrong case, a number that is used twice, or a package without a version.
- The file still counts as skipped, "waiting for an import that its build adds", and a warning names the file, the line and the import. Such a result is never cached.
- With a certain finding the exit code is now 1, where it was 0. Tests in `proto_import_roots.rs`, `proto_neighbours.rs` and `proto_parity.rs` stated that the file is left out. They now state the certain findings and the reason.

How it was checked: take away an import that is there, and compare with the result that has it. A finding that appears only without the import would be a fault.

- 471 imports of real projects, about 1.1 million findings: none that appears only without the import. One that did came from the way the checker removes files.
- 41,600 removals in 1,200 changed modules: none, apart from 26 texts that list the packages of a folder. They differ because the checker removes a file from that folder.
- googleapis without `google/api`, 4,049 files that wait: none.

`buf_guess.rs` of #951 was not taken over. It guesses what the import may hold, and this version treats it as unknown.

## Known differences, not changed

- A provider source that is not valid is an error also when no resource uses the provider. tflint reads only the sources of providers in use, but `terraform init` refuses the file.
- actionlint reads workflows in a folder inside `.github/workflows` when it is given their name. GitHub does not, and rasp does not (14 places in `dev_pr/labeler.yml` of apache/arrow).
- A local action that cannot be read is named at its first use in each file. actionlint names it once per run (7 places in opentofu).
- tflint refuses some sources of modules that rasp accepts, such as `github.com/a`, `git::file:///...`, a URL with a space, or an IPv6 host. 107 of 120 written by hand agree.
- With `call_module_type = "all"` tflint stops when a module is not downloaded. rasp checks the rest, and does not say that the module is missing.
- `range` with more than 1,024 values, a wrong pattern in `regexall`, and wrong YAML in `yamldecode` are errors in tflint. rasp does not compute them.
- terraform fmt deletes labels with `%` or `$`, and comments before a label. rasp keeps them.
- buf stops with an internal error on some broken files. rasp names the mistake.
- A name is looked up in the outer package even when a missing import could hide it with one in the inner package.
- In a file that does not compile, buf can add errors that follow from the first one.

## For others

- `crates/rasp-ci`: rasp skips a byte order mark (U+FEFF) at the start of a line in the middle of a workflow, and the file can pass without a word. actionlint takes it for a part of the key and reports two errors. Five of 35,000 changed files, none in a real project. To see it: `printf 'on: push\njobs:\n\357\273\277  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: x\n' > .github/workflows/a.yml`, then `rasp lint .` (0 errors) and `actionlint` (2 errors).
- `crates/rasp-infra/tests/tflint.rs` and `tflint_modules.rs` use a fixed folder below `target/tmp`. Two copies of the same test program at the same time delete each other's files. cargo and nextest never start them so, and nothing was changed.

## Checks

All on the branch with `train-ci-parts` f0d11bc5 merged. It moved to 47733655 during the last run. That commit touches other files and merges without a conflict, and it is not merged here.

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, and the two clippy commands of the job "Format and lint": clean.
- Windows and macOS: `scripts/clippy-elsewhere.py` is clean for both. A plain `cargo check --target x86_64-pc-windows-msvc` stops in the build of `psm`, because this container has no C compiler for Windows. The script stands in for that compiler.
- `cargo test --workspace --no-fail-fast`: 8,840 passed, 97 failed. All 97 compare with tools that were missing here or had another version (knip, vulture, ruff, ripgrep, prettier, oxlint). With the named versions 95 of them pass. The last two, `help` and `help_short` of `oxlint_parity.rs`, compare with the oxlint of npm, which leaves out its own name in the first line of the help. CI uses the release from GitHub.
- The seven touched test files, 30 times each on 4 busy cores: no failure. Six of them ran with 10 processes at once. `tflint.rs` ran one after the other beside 10 busy processes, see "For others".
- As a user that is not root: `honest_files.rs`, `honest_lint.rs`, `honest_reports.rs`, `honest_left.rs`, `honest_formatters.rs`, `honest_owner.rs`, `left_files_fail.rs`, `lint_locked_folder.rs`, `hostile_trees.rs`, `infra_lint.rs`, `proto_absent_imports.rs`, `proto_import_roots.rs` and `proto_neighbours.rs` pass. A `.proto`, `.tf` or workflow file, or a folder, without read permission is named with exit code 2.
- `scripts/bench.py count`, built as in CI: no command needs more than 0.3% more instructions.
- Cached and fresh results were equal in about 40 steps for Terraform and workflows and 25 for `.proto` files, in which imports, build files and configurations came and went.

## What could not be tried

- macOS and Windows themselves.
- The plugins of tflint (aws, azurerm, google): the network of the session does not reach them.
- Modules of the Buf registry and remote modules of Terraform.
- The changed copies were made at random and are deleted, as are all copies of the projects, so those numbers cannot be read again from files.

## Projects

The commit is the one that the mirror names. Where it names none, the tag is the version.

| Project | Version | Commit | Terraform | Workflows | Protocol Buffers |
| --- | --- | --- | --- | --- | --- |
| Azure/caf-terraform-landingzones | v8.0.2008+incompatible | 05cb01e6fb8d | 115 | 2 | 0 |
| GoogleCloudPlatform/cluster-toolkit | v1.111.0 | a7165750089a | 550 | 15 | 0 |
| Homebrew/brew | v0.0.0-20261014165716-f63eb293bebf | f63eb293bebf | 0 | 24 | 0 |
| PagerDuty/terraform-provider-pagerduty | v1.11.0 | not named by the mirror | 0 | 1 | 0 |
| actions/runner-images | v0.0.0-20261014085742-573fa3ad9599 | 573fa3ad9599 | 0 | 23 | 0 |
| actions/starter-workflows | v0.0.0-20260803140632-e3c451d60f11 | e3c451d60f11 | 0 | 9 | 0 |
| actions/toolkit | v0.0.0-20261007095753-fa980c4100e5 | fa980c4100e5 | 0 | 8 | 0 |
| alphagov/govuk-infrastructure | v0.0.0-20261014162030-caf970cb4122 | caf970cb4122 | 459 | 31 | 0 |
| apache/arrow | v0.0.0-20230216222121-45918a90a6ca | 45918a90a6ca | 0 | 21 | 8 |
| apache/beam | v2.79.0+incompatible | 18e0c124d249 | 134 | 347 | 17 |
| apache/bookkeeper | v0.0.0-20260916205413-773a988ddf8b | 773a988ddf8b | 0 | 11 | 12 |
| apache/flink | v0.0.0-20261014120103-371ba17ab9fd | 371ba17ab9fd | 0 | 10 | 23 |
| apache/hadoop | v0.0.0-20261014150648-6f3d71bc35f5 | 6f3d71bc35f5 | 0 | 14 | 81 |
| apache/hbase | v0.0.0-20261014143556-7233d1ffb197 | 7233d1ffb197 | 0 | 3 | 70 |
| apache/iotdb | v0.0.0-20210122074340-7cae389f8298 | 7cae389f8298 | 0 | 3 | 0 |
| apache/kudu | v0.0.0-20261013015422-15e90e7eabd9 | 15e90e7eabd9 | 0 | 0 | 45 |
| apache/ozone | v0.0.0-20261014230700-fd1dc168d7c9 | fd1dc168d7c9 | 0 | 17 | 22 |
| apache/pinot | v0.0.0-20261014223234-33bd545a35a8 | 33bd545a35a8 | 0 | 18 | 10 |
| apache/pulsar | v5.0.2+incompatible | 09f95c3fdff8 | 9 | 10 | 23 |
| apache/ratis | v0.0.0-20261014180053-0a9bdc96fc2f | 0a9bdc96fc2f | 0 | 8 | 6 |
| apache/rocketmq-clients | v5.0.1-rc2-golang+incompatible | bf3ce7d5ca5c | 0 | 14 | 23 |
| apache/servicecomb-service-center | v1.4.8 | not named by the mirror | 0 | 2 | 1 |
| apache/shardingsphere | v0.0.0-20211023152209-55d5898784ce | 55d5898784ce | 0 | 4 | 0 |
| apache/skywalking | v11.1.0+incompatible | d34eff29bae3 | 0 | 5 | 56 |
| aquasecurity/tfsec | v1.28.14 | b692c20b68c0 | 66 | 10 | 0 |
| astral-sh/ruff | v0.4.10 | b54922fd7394 | 0 | 7 | 0 |
| astral-sh/uv | v0.0.0-20261014213522-3ea045bc2a1b | 3ea045bc2a1b | 0 | 46 | 0 |
| bazelbuild/bazel | v0.0.0-20261224194622-fdd85c86597d | fdd85c86597d | 0 | 15 | 51 |
| bazelbuild/remote-apis-sdks | v0.0.0-20261217183141-c1a5cd1f6cd6 | c1a5cd1f6cd6 | 0 | 2 | 3 |
| bazelbuild/rules_go | v0.66.0 | 10a759531aa6 | 0 | 2 | 0 |
| bazelbuild/rules_proto | v0.0.0-20250717211721-dcd61fec58ad | dcd61fec58ad | 0 | 1 | 2 |
| bridgecrewio/terragoat | v0.6.0 | not named by the mirror | 31 | 1 | 0 |
| brikis98/terraform-up-and-running-code | v0.3.0 | not named by the mirror | 265 | 0 | 0 |
| bufbuild/buf | v1.76.0 | 494aebd61a97 | 0 | 18 | 1214 |
| bufbuild/protovalidate | v1.2.2 | 4baed765070e | 0 | 9 | 156 |
| bufbuild/registry-proto | v0.0.0-20261012202244-a592d9a2654e | a592d9a2654e | 0 | 6 | 93 |
| cli/cli | v1.14.0 | not named by the mirror | 0 | 5 | 0 |
| cloudnativelabs/kube-router | v1.6.1 | 4d8eecda1236 | 0 | 2 | 0 |
| cloudposse/terraform-aws-components | v0.0.0-20250422174527-1f74a966a0b4 | 1f74a966a0b4 | 1809 | 5 | 0 |
| cloudstateio/cloudstate | v0.6.0 | not named by the mirror | 0 | 0 | 44 |
| cockroachdb/cockroach | v19.2.12+incompatible | not named by the mirror | 5 | 0 | 72 |
| confluentinc/terraform-provider-confluent | v1.83.2 | bf8a8bef0696 | 230 | 0 | 7 |
| containerd/containerd | v1.7.36 | 2892c2042ee7 | 0 | 14 | 4 |
| cosmos/cosmos-sdk | v0.55.2 | c65ac3c00905 | 0 | 23 | 147 |
| dapr/java-sdk | v1.18.1 | fb1853de556c | 0 | 8 | 2 |
| denoland/deno | v2.9.7+incompatible | 0c071246a412 | 0 | 11 | 0 |
| envoyproxy/envoy | v1.40.2 | b2d89e0ae539 | 0 | 49 | 896 |
| envoyproxy/java-control-plane | v1.0.55 | 6847f05bee8c | 0 | 5 | 705 |
| etcd-io/etcd | v2.3.8+incompatible | not named by the mirror | 0 | 0 | 19 |
| etcd-io/jetcd | v0.0.0-20260921130924-9f509770201e | 9f509770201e | 0 | 5 | 10 |
| facebook/react | v19.3.1+incompatible | 61aa00df822d | 0 | 26 | 0 |
| golangci/golangci-lint | v1.64.8 | 8b37f1416204 | 0 | 7 | 0 |
| google/closure-compiler | v0.0.0-20261014180112-32d70bfc7ef2 | 32d70bfc7ef2 | 0 | 3 | 10 |
| google/guice | v0.0.0-20261002181930-b8cab7e4e947 | b8cab7e4e947 | 0 | 1 | 0 |
| google/j2cl | v0.0.0-20261014222137-0e326a3ea1b6 | 0e326a3ea1b6 | 0 | 4 | 8 |
| google/tsunami-security-scanner | v0.2.0 | 32920de1868c | 0 | 4 | 12 |
| googleapis/googleapis | v0.0.0-20261014221013-9fe792aa92a6 | 9fe792aa92a6 | 0 | 0 | 7450 |
| googleapis/java-pubsub | v1.150.2 | d21882fae39f | 0 | 8 | 6 |
| googleapis/java-spanner | v6.113.0+incompatible | 9260f13be0f0 | 0 | 9 | 22 |
| googleapis/sdk-platform-java | v2.68.0+incompatible | 7eca1959ff13 | 0 | 15 | 136 |
| googlemaps/google-maps-services-java | v2.2.0+incompatible | 1b07d44b018a | 0 | 3 | 0 |
| goreleaser/goreleaser | v1.26.2 | d7c23c168fa6 | 0 | 11 | 0 |
| grpc-ecosystem/grpc-spring | v2.15.0+incompatible | 12264f72a30b | 0 | 2 | 2 |
| grpc-ecosystem/java-grpc-prometheus | v0.6.0 | b2d7390716c0 | 0 | 2 | 1 |
| grpc/grpc-java | v1.85.0 | 73a9039966d1 | 0 | 4 | 198 |
| grpc/grpc | v1.84.0 | 3252a89f10d8 | 0 | 6 | 171 |
| hashicorp/packer | v1.16.3 | 806a0ab4c623 | 0 | 12 | 0 |
| hashicorp/terraform-guides | v0.0.0-20260220100004-081835f17429 | 081835f17429 | 125 | 0 | 0 |
| hashicorp/terraform-provider-google-beta | v1.20.0 | not named by the mirror | 18 | 0 | 0 |
| hashicorp/vagrant | v2.4.9+incompatible | 97d5ea2501e8 | 0 | 16 | 1 |
| helm/helm | v2.17.0+incompatible | not named by the mirror | 0 | 0 | 13 |
| hetznercloud/terraform-provider-hcloud | v1.72.0 | 0d22ee924f66 | 100 | 5 | 0 |
| home-assistant/core | v0.0.0-20261014233640-40881ede942c | 40881ede942c | 0 | 15 | 0 |
| istio/api | v1.32.2 | 22190d5fd67f | 0 | 0 | 109 |
| kube-hetzner/terraform-hcloud-kube-hetzner | v3.2.1+incompatible | 74a4d647e6f8 | 44 | 3 | 0 |
| kubernetes-sigs/cluster-api | v1.15.1 | b56eefae9e83 | 0 | 9 | 0 |
| ministryofjustice/cloud-platform-infrastructure | v0.0.0-20261224121110-0154500db667 | 0154500db667 | 151 | 4 | 0 |
| neovim/neovim | v0.12.6 | 779c36969e31 | 0 | 21 | 0 |
| nozaq/terraform-aws-secure-baseline | v2.1.0+incompatible | 7c4a1e5b8764 | 85 | 2 | 0 |
| onnx/onnx | v1.23.2 | e1ac8e74b620 | 0 | 24 | 8 |
| open-telemetry/opentelemetry-java-contrib | v1.61.0 | 9cf14dc4b9ce | 0 | 22 | 0 |
| open-telemetry/opentelemetry-java | v1.67.0 | b4b3a1b35442 | 0 | 21 | 1 |
| open-telemetry/opentelemetry-proto | v1.11.1 | b3f75588eb23 | 0 | 5 | 11 |
| openconfig/gnmi | v0.14.1 | 8b7dd494c4f6 | 0 | 1 | 5 |
| opentofu/opentofu | v1.13.13 | 2128d3c7da48 | 1615 | 11 | 24 |
| oracle/terraform-provider-oci | v2.2.4+incompatible | not named by the mirror | 221 | 0 | 0 |
| ovh/terraform-provider-ovh | v1.8.0 | 2cd42b15eca3 | 3 | 1 | 0 |
| philips-labs/terraform-aws-github-runner | v6.1.0+incompatible | dfbaeed50cdf | 145 | 8 | 0 |
| poseidon/typhoon | v1.36.1 | 36754cc03841 | 156 | 1 | 0 |
| prometheus/node_exporter | v1.13.1 | 0192dd896337 | 0 | 7 | 0 |
| quarkusio/quarkus | v0.0.0-20261014210551-d690b7909916 | d690b7909916 | 0 | 16 | 91 |
| rclone/rclone | v1.76.1 | 90b51bb9bccc | 0 | 5 | 0 |
| salesforce/reactive-grpc | v1.2.4 | 31d12dd8bf9f | 0 | 0 | 52 |
| scaleway/terraform-provider-scaleway | v1.17.2 | not named by the mirror | 0 | 1 | 0 |
| seata/seata | v2.7.0+incompatible | 49fef81747c3 | 0 | 10 | 51 |
| signalapp/Signal-Android | v8.31.2+incompatible | 142bdc57c922 | 0 | 7 | 28 |
| signalapp/Signal-Server | v7.57.0+incompatible | not named by the mirror | 0 | 1 | 3 |
| square/wire | v0.0.0-20260928144801-82f49bf4e1d7 | 82f49bf4e1d7 | 0 | 4 | 452 |
| stacklok/minder | v0.4.0 | 70f5f9ca2c0a | 0 | 24 | 2 |
| symfony/symfony | v8.1.9+incompatible | b766a1e59ba8 | 0 | 11 | 0 |
| temporalio/api | v1.64.6 | 4a4b6b7f797b | 0 | 6 | 72 |
| temporalio/sdk-java | v1.40.0 | 7c04e2fd96e8 | 0 | 8 | 4 |
| tensorflow/tensorflow | v2.22.1+incompatible | fde59a78b2b7 | 0 | 17 | 351 |
| terraform-aws-modules/terraform-aws-eks | v21.29.0+incompatible | 91f11ea01656 | 87 | 6 | 0 |
| terraform-google-modules/terraform-example-foundation | v7.0.0+incompatible | 4930e0a36cdf | 295 | 4 | 0 |
| terraform-ibm-modules/terraform-ibm-landing-zone | v8.22.6+incompatible | ba4ed9431fbe | 207 | 2 | 0 |
| trinodb/trino | v0.0.0-20261014191352-eaf70f50a37f | eaf70f50a37f | 0 | 11 | 18 |
| vercel/next.js | v14.2.15+incompatible | 737c29e49f95 | 0 | 22 | 0 |
| vespa-engine/vespa | v8.763.13+incompatible | f4223f132506 | 1 | 11 | 18 |
| vitejs/vite | v2.6.14+incompatible | not named by the mirror | 0 | 4 | 0 |
| withastro/astro | v0.0.12 | not named by the mirror | 0 | 4 | 0 |

FIX READY 280600241d048ce1d424f579b6ecc47986c9481f
