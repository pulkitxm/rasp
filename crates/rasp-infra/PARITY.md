# Terraform and Protocol Buffers parity

Last update: 2026-12-22

| Part | Official tool | Files compared | Identical | Different |
| --- | --- | --- | --- | --- |
| Terraform formatting | terraform fmt 1.17.3 | 0 | 0 | 0 |
| Protobuf formatting | buf format 1.76.0 | 0 | 0 | 0 |
| Protobuf lint | buf lint 1.76.0 | 0 | 0 | 0 |
| Terraform lint | tflint 0.66.0 | 0 | 0 | 0 |

## State

- The crate and the comparison program exist. No formatter works yet, and nothing is wired into rasp.

## How to compare

`cargo run --release -p rasp-infra --example compare -- hcl|proto INPUT_DIR EXPECTED_DIR`, where `EXPECTED_DIR` holds the output of the official tool. A file the official tool rejects is missing from `EXPECTED_DIR`.

## Next

1. The Terraform formatter.
2. The Protocol Buffers formatter.
3. The default rules of `buf lint`.
4. The default rules of tflint.
