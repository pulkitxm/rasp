# Terraform and Protocol Buffers parity

Last update: 2026-12-22

| Part                 | Official tool        | Files compared | Identical | Different                                  | Both reject |
| -------------------- | -------------------- | -------------- | --------- | ------------------------------------------ | ----------- |
| Terraform formatting | terraform fmt 1.17.3 | 16355          | 14585     | 1262, all proven bugs of the official tool | 508         |
| Protobuf formatting  | buf format 1.76.0    | in progress    |           |                                            |             |
| Protobuf lint        | buf lint 1.76.0      | not started    |           |                                            |             |
| Terraform lint       | tflint 0.66.0        | not started    |           |                                            |             |

The Terraform formatter is wired into `rasp fmt`, and rasp no longer downloads Terraform. `tests/terraform_parity.rs` compares it with the official binary.

## Terraform formatting

- Input: every `.tf`, `.tfvars` and `.tftest.hcl` file of 50 public repositories at pinned commits, listed below.
- No file is accepted by one tool and rejected by the other.
- A second run changes nothing in any file.
- About 53000 more files made by changing spaces, comments and line breaks of real files, and by generating programs from the grammar: 30163 identical, 22061 rejected by both, the others are the bugs below.
- Speed on the 16355 files, one after the other: 1.4 s for rasp-infra on one thread, 26 s (33 s of processor time) for `terraform fmt`.
- Size added to the binary: not measured yet.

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

- The lexer and the parser are new. `hcl-edit` rejects 9 of the 16355 files that Terraform accepts, accepts 2 that Terraform rejects, and does not give the tokens that a formatter of tokens needs.
- The code is written from the public HCL specification and from the output of the official binary. No source of Terraform, HCL or tflint was read.
- Message texts are our own.

## How to compare

`cargo run --release -p rasp-infra --example compare -- hcl|proto INPUT_DIR EXPECTED_DIR`, where `EXPECTED_DIR` holds the output of the official tool. A file the official tool rejects is missing from `EXPECTED_DIR`.

The repositories come from the public Go module mirror, which gives the content of a repository at a commit without its nested Go modules and `vendor` directories.

## Next

1. The Protocol Buffers formatter.
2. Wire it into rasp. The download of buf stays until its lint rules are built in.
3. The default rules of `buf lint`.
4. The default rules of tflint.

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
