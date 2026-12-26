# rasp check and rasp spell on 149 public projects (CHK)

Base: `4773365a8457e0e21695a33be2184b6c469ac085` of `train-ci-parts`. It became `main` as 2a97034 (#982) with the same content, and the commits of this branch stand on that.

Compared with typos 1.53.0, the version that rasp names, and gitleaks 8.30.1. All 149 projects, with 496,598 tracked files, were checked by the program before and after the changes. The projects and their commits are listed at the end. No secret that was found is printed here. The tests put their tokens together from parts that are made up.

## Result

Seven faults, all in the built-in rules. Each has its own commit with a test, and the tests fail on the sources of the base.

| Rule                | Findings before | After  | What changed                                              |
| ------------------- | --------------- | ------ | --------------------------------------------------------- |
| trailing-whitespace | 99,009          | 99,009 |                                                           |
| final-newline       | 59,256          | 59,256 |                                                           |
| no-em-dash          | 29,414          | 29,414 |                                                           |
| debug-leftovers     | 14,574          | 14,087 | 487 calls in comments are no longer reported              |
| secrets             | 2,776           | 2,549  | see the next table                                        |
| invisible-unicode   | 1,242           | 1,242  |                                                           |
| json-syntax         | 470             | 441    | 29 files whose tool reads comments are no longer reported |
| max-file-size       | 278             | 278    |                                                           |
| conflict-markers    | 26              | 26     |                                                           |
| toml-syntax         | 16              | 5      | 11 templates are no longer reported                       |

| Kind of secret  | Before | After | Change                                                                                                                                           |
| --------------- | ------ | ----- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| private key     | 1,868  | 1,946 | 81 found for the first time: about 77 in base64, the rest with another name in the header. 3 of the old findings moved to the line of the header |
| AWS access key  | 439    | 312   | 127 examples and placeholders left out                                                                                                           |
| GitHub token    | 213    | 66    | 184 examples and placeholders left out, 37 found for the first time                                                                              |
| Slack token     | 93     | 71    | placeholders left out                                                                                                                            |
| Google API key  | 61     | 59    | placeholders left out                                                                                                                            |
| OpenAI key      | 36     | 43    | the older format is found                                                                                                                        |
| Stripe live key | 29     | 29    |                                                                                                                                                  |
| GitLab token    | 20     | 6     | 19 placeholders left out, 5 found for the first time                                                                                             |
| Anthropic key   | 16     | 16    |                                                                                                                                                  |
| npm token       | 1      | 1     |                                                                                                                                                  |

## Wrong findings of each rule

"Wrong" is what a reader of the file would not call a fault of the kind that the rule describes.

| Rule                                           | Looked at                               | Wrong before                                                             | Wrong after                                                                                                           |
| ---------------------------------------------- | --------------------------------------- | ------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------- |
| secrets, private key                           | 45                                      | 0                                                                        | 0                                                                                                                     |
| secrets, tokens                                | every finding that the change removed   | the 227 fewer findings in total are documented examples and placeholders | 1 known, an example of aws-cli with a key that is cut short                                                           |
| debug-leftovers                                | every finding in a comment              | 487                                                                      | 0 known                                                                                                               |
| trailing-whitespace                            | 110                                     | 0                                                                        | 0                                                                                                                     |
| toml-syntax                                    | all 16                                  | 13                                                                       | 2                                                                                                                     |
| json-syntax                                    | all 470, by group                       | 29                                                                       | 0 known. 307 are schemas of Kafka that begin with comments and are not strict JSON; most others are broken on purpose |
| max-file-size                                  | all 278, by kind                        | 0                                                                        | 0. About 61 are binary files, see the known differences                                                               |
| conflict-markers                               | all 26                                  | 0                                                                        | 0, all are real markers in test data                                                                                  |
| invisible-unicode                              | by kind of character                    | 0 by its definition                                                      | the same                                                                                                              |
| no-comments                                    | 142 of 2,733,910, over 60 kinds of file | 0                                                                        | 0                                                                                                                     |
| no-crlf                                        | all 2,570 files                         | 0                                                                        | 0                                                                                                                     |
| todo-comments, smart-quotes, lockfile-conflict | a sample                                | 0                                                                        | 0                                                                                                                     |

`max-lines` was run (12,377 findings) and not judged, since it only counts.

## Faults and fixes

1. `secrets` reported documented examples and placeholders: AWS keys that end in `EXAMPLE`, the two example tokens of the GitHub documentation, `xoxb-your-bot-token`, tokens filled up with `X`. These are left out now. Every output still masks them.
2. `secrets` missed tokens in longer formats without a word: GitHub refresh tokens (76 characters), the newer installation tokens of GitHub (`ghs_`, a number and a JSON web token), GitLab tokens with a routing part, and OpenAI keys of the older format.
3. `secrets` missed a private key with another name in its header, such as `SM2`, `ECDSA`, `X25519` or `ML-DSA-65`.
4. `secrets` missed a private key in base64, as in a Secret of Kubernetes, and other rules could print a part of it. It is found and masked now.
5. `debug-leftovers` reported calls in comments, mostly examples in doc comments. A language whose comments rasp cannot tell for certain is handled as before.
6. `json-syntax` reported comments in files whose tool allows them: `appsettings*.json`, `api-extractor*.json`, `tsconfig-*.json`, `cspell.json`, `typedoc.json`, `.mocharc.json` and five more. These are still checked: anything other than a comment or a trailing comma is reported.
7. `toml-syntax` reported templates of TOML files. A file that parses once its `{{ }}` and `{% %}` tags are taken out is fine. Otherwise the error is the one from before.

`site/src/data/rules.ts` has one sentence for each of these that a user would notice.

## Spelling compared with typos

- 213,024 findings are the same. None is only in rasp. 18,216 are only in typos: 18,214 in folders that rasp leaves out by default (`vendor`, `dist`, `thirdparty`, `external`, `node_modules`) and 2 in encrypted files. Both are documented.
- `rasp spell --fix` changed 683 lines in 542 files. The 80 that were looked at are right. The 106 Python, JSON, TOML and YAML files among them that parse have the same meaning as before, apart from the text of docstrings in Python, and a second run changed nothing.

No fault was found in the spelling, and nothing was changed there.

## Secrets compared with gitleaks

Only the kinds that both know, counted in lines.

- Both find 2,149 lines before and 2,113 after. The difference is the examples that rasp now leaves out.
- Only gitleaks, before: 148 private keys, 31 GitHub tokens, 5 GitLab tokens, 6 OpenAI keys, 5 AWS keys, 6 Stripe keys.
- Only gitleaks, after: no GitLab token and no OpenAI key. 76 private keys, which are headers in code and text without a key. 150 GitHub tokens, which are the documented examples. 5 AWS keys that are pieces of longer encoded test data. 6 Stripe test keys: rasp looks for live keys only.

## Fixes of rasp check

`rasp check --fix` changed 40,254 files. The 8,036 Python, JSON, TOML and YAML files among them that parse were compared before and after: none changed its meaning. 369 more were left out of this comparison because of their size, and 782 did not parse before either. A second run had nothing left to fix. Changes of dashes are only in comments and prose, not in headings, which links depend on.

No run crashed, hung or wrote to the error output, and every tracked file is counted as checked, skipped or left out.

## Known differences

- `max-file-size` reports a large binary file whose name rasp does not know, though its page speaks of text files. This was left as it is, because `check-added-large-files` of pre-commit is moved to this rule and its users count on such a finding.
- `json-syntax` reports the schemas of Kafka that begin with comments, and files named `.json` that hold one JSON value per line. Neither is JSON.
- `console.log` in scripts, command-line programs and tests is reported. `allow_paths` is the option for it.
- `invisible-unicode` reports direction marks in Hebrew, Arabic, Persian and Kurdish translations. They can hide code, so they stay.
- 30 `.gltf` files, which are JSON, are skipped as binary because of their extension, and named as skipped.
- One key of an example in aws-cli that is cut short is still reported.

## For others

- `src/hooks/migrate.rs` moves `check-added-large-files` to `rasp check --rule max-file-size`, but a file with a known binary extension is never measured. In a project with `max-file-size = "error"`, a file `a.png` of 3 MB passes and the same bytes as `a.scene` are reported: `head -c 3000000 /dev/zero > a.png; cp a.png a.scene; rasp check`. A user who moves from pre-commit loses the check for images and archives.

## Checks

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `cargo check --all-targets --target x86_64-pc-windows-msvc` pass.
- `cargo test --workspace --no-fail-fast`, with the official tools of `.github/actions/parity-tools`: 8,926 passed, 13 ignored, 1 failed. The one that failed asks `dnf` for its options, and the `dnf` of this container could not start with its Python. With the right Python the test passes.
- The 7 new tests fail on the sources of the base and pass with the fixes. Each passed 30 times out of 30, with 12 at a time on 4 cores while two release builds ran.
- As a user that is not root: `honest_files`, `honest_lint`, `honest_owner`, `honest_reports`, `honest_formatters`, `honest_strict`, `left_files_fail`, `unchecked_files`, `hard_links`, `foreign_group`, `hostile_trees`, `few_open_files`, `file_changed_while_running`, `kept_files_checked`, `result_cache`, `check_private_keys` and `native_rules` pass.
- `scripts/bench.py count --limit 3`, built as in the job "No command gets slower", passes. The largest changes are `lint warm` +1.3% and `check cold` +0.7%. Every other command stays within 0.1%.

## What could not be tried

- macOS and Windows. The Windows check compiles all Rust code, but the C files of dependencies that need Microsoft headers were replaced by an empty one, since they are not available here.
- The comparison with `swift-format`, whose program comes from a container image that cannot be fetched here.
- Deleting the branch `wip-check-far`: the server answered 403 to `git push origin --delete wip-check-far`. It holds an earlier state of these commits and nothing else, and can be deleted.
- Whether a token that was found is real. None was sent anywhere.

## Projects

| Project                                 | Commit                                   | Tracked files |
| --------------------------------------- | ---------------------------------------- | ------------- |
| Alamofire/Alamofire                     | e2b7fd322870326a017e5612c99d66862e4256d2 | 573           |
| AutoMapper/AutoMapper                   | 6fb123e235695267d63355a5871773c206db200b | 599           |
| BurntSushi/ripgrep                      | 496a9db8afade4e21334133af92fabff15f7cf4e | 231           |
| JamesNK/Newtonsoft.Json                 | 52fa3aef1f2cadcd3a3f874251eddc98d3efbbaa | 1,176         |
| JetBrains/Exposed                       | 6e282810f94495f863b75f51dc0dcd9d56a32573 | 5,956         |
| JuliaLang/IJulia.jl                     | ab94cf078bbf8da7f340e3a4f585621eac5bd769 | 65            |
| OWASP/NodeGoat                          | c5cb68a7084e4ae7dcc60e6a98768720a81841e8 | 111           |
| TanStack/query                          | 591530f5225c75c7a2383fcab4a7fed61736a0cf | 5,629         |
| Tencent/rapidjson                       | 297637bc0a0f00dc504dbc1a47ebdaa577f8ae19 | 314           |
| WordPress/gutenberg                     | 9c08286a48614b96fe30071887709d42415ecd9b | 14,542        |
| Yelp/detect-secrets                     | 5e141933554a0b74e7341841f318be21e895339c | 214           |
| alacritty/alacritty                     | 407c3980a89f5e938d0bc3facfa2222fe0af2a79 | 339           |
| ansible/ansible-lint                    | 7f6e75818039aa283745d98bb8c40715ede636cb | 1,170         |
| apache/kafka                            | 56f70ed34ca882c8fc4ea68b4c83851630dc5686 | 7,751         |
| apple/swift-nio                         | f033a1d0689152221d207c59d6be15ba88f18d9d | 808           |
| auth0/node-jsonwebtoken                 | b924272f29192e12926b5414546f7c5bfcc9579d | 84            |
| aws/aws-cli                             | 2c1e118978d07f4fa9ac5306cad9f29c907df6f3 | 12,288        |
| awslabs/git-secrets                     | 7d6b970cbd3c216353cb22b383b70c150140662e | 27            |
| axios/axios                             | 336118113ba94460b58e93842315e8701163ab9f | 538           |
| bats-core/bats-core                     | 76427d91811320feb57b36edb6107ef6791af692 | 385           |
| bevyengine/bevy                         | e715d2d183c4a01b0d105338288f6facd53ae6e8 | 3,373         |
| bitnami/charts                          | 1cadd10cd52ce1632757576bd206901daa566e74 | 4,125         |
| boto/boto3                              | c847a5a756362f986a2d9b270f27d5e3940b7bf3 | 2,443         |
| caddyserver/caddy                       | 5d7ae8cad6598afddddab8fe68dcae058d67b0d6 | 789           |
| celery/celery                           | a81ddb86eb84ee395cc776ee18caa4b226ffcfc5 | 872           |
| certbot/certbot                         | 8ed2492b2d0957019e805ba392f491ab2a690d10 | 1,252         |
| chartjs/Chart.js                        | 75ccd56ecb4f19b4ae28acec85cab66aa189c4d5 | 1,908         |
| clap-rs/clap                            | 275db34ea9ac56b0f07bba784ab77a535bb492cc | 645           |
| cli/cli                                 | 0c8853fe5d5b5ec65e967daaf026b1f8ea130771 | 1,727         |
| colinhacks/zod                          | 43ef1883df72bf73116cd49c5f9e5be057a6ced1 | 752           |
| composer/composer                       | d188823570c1b64623d06a411133076d1ddf38d1 | 1,162         |
| containerd/containerd                   | 8a19275eac2b844abe9bfbff0625dee7f2d20d23 | 6,883         |
| crate-ci/typos                          | 72fe4e964b134b2d69c09253f1bfb284fec7a8c0 | 251           |
| curl/curl                               | e31d22f8650c2d7673f1db78aa1f404f8bdbd133 | 4,801         |
| d3/d3                                   | 04628441044a8259892ea722146872eb7c58a41e | 175           |
| dart-lang/http                          | 3dff6d3baae03f091b9ca615fc281d12fd4efbfd | 727           |
| date-fns/date-fns                       | a9739fb3e5384a810e90d7376446f6d84ecc5029 | 2,070         |
| diesel-rs/diesel                        | 7418251144f204db416ca29eb76fcd0bdf121d6f | 2,489         |
| django/django                           | bb4be85f88aa6535bcebf2cf2f7ea5661d8b45b5 | 7,109         |
| docker/awesome-compose                  | 2fee7d3e736cd8a6576bdbc8ac8b85508b5f5959 | 513           |
| dotnet/samples                          | 0548526c92d9ade7f272bf53fbd9c04fc2618688 | 7,804         |
| elixir-lang/elixir                      | 3e5c396f9fba18a9d7fc9d1871951a2fe1062c8d | 784           |
| encode/httpx                            | e347fb5e93b91f7cf63a575f595f33db8d90fe20 | 125           |
| erlang/rebar3                           | db3bb9f63e67b2a2c6ec1da29a14e13f6388071f | 455           |
| eslint/eslint                           | 1f911d79da7333141dcb4cc2ab6cd57da2aa9a11 | 2,378         |
| expressjs/express                       | 43fca52d28a422c8be48fd489cbd4f2d6152bab6 | 216           |
| facebook/docusaurus                     | a6c9d9316f02af063c25d68faa5e2ef0789d12ba | 4,427         |
| fastapi/fastapi                         | a2041abbd9a840b67d3e0567852ac548303bbdde | 3,306         |
| fastify/fastify                         | 683453c4734ec0e15e11de66d1ce659a232a9776 | 404           |
| fastlane/fastlane                       | 9da0c9fff1c8a05edf1c75d8ba3d88bbc69c8525 | 3,089         |
| firebase/firebase-js-sdk                | 5cde592b76ca7cdfd5b423dded1390e5fab7eb24 | 3,332         |
| flutter/samples                         | 6e54d9000b5d39be3e29c4938a248da570579347 | 2,887         |
| fmtlib/fmt                              | ec3aa082b5df5b3bf57add08f065d8a74fe75bc9 | 148           |
| gin-gonic/gin                           | 27797b1555615c36e807deaa7fe0b8623475c425 | 136           |
| github/docs                             | 4810584fb4e8cbac9a162cda0bdcad0b35de0dea | 13,702        |
| gitleaks/gitleaks                       | 5f6ec56cfa6f8c67648d863582c7ae2f206d5c1c | 454           |
| go-gitea/gitea                          | 3289b75dde8116eb4296682772adf2dcd190d106 | 6,917         |
| gohugoio/hugo                           | 6db7f67a95e7fe431df9c2b83e88aa4befdd832e | 2,715         |
| golang/crypto                           | 9fdfd382df7f17deb32950432791f73cc86f1ffd | 374           |
| google/googletest                       | 784e0bed096412f1ce2e623283478ad0019411a8 | 261           |
| google/gson                             | e44a74aa314719656369f5f6773fe0d358f8a8cd | 320           |
| google/guava                            | 8828ed0cfa6f7c2b396982d87648854f5e8fc7a1 | 3,284         |
| grpc/grpc-web                           | 306eb6e57558a5761f668b4d983086ce1253840c | 215           |
| guzzle/guzzle                           | add9dcea8aaef8633bd170bb948e562dea536b35 | 193           |
| h5bp/html5-boilerplate                  | 257742f715f4b495ae6547fc0be1c82233e0c64b | 80            |
| hashicorp/terraform                     | ff79b3b490ca06ec4acc0003212f46a0e89c9008 | 5,687         |
| hashicorp/vault                         | 8daa387cc473dbca4749ec00602b6d16f98a5235 | 9,681         |
| heartcombo/devise                       | 05811fb8366edd08874111d0f6fb44543e1c91ef | 275           |
| helm/helm                               | b7d816c989077db831c8a6b7f80bd7f4fe7fd71b | 2,063         |
| hyperium/hyper                          | d08c097f4f2a386ac2893c9b8c1119b190d332ba | 142           |
| jekyll/jekyll                           | 97c3bdc822df9d5bea4c269b29a28de5a5e29d70 | 815           |
| jgm/pandoc                              | a1e11e7e43f28b69b86ef25fca74c1b9833c0a0b | 3,103         |
| jpadilla/pyjwt                          | 690858164defad7b191b9ed8d760cbca445c6df8 | 94            |
| jquery/jquery                           | 1bb74a971d615351d3b9af62ef8a0f0e4b1a6286 | 351           |
| juice-shop/juice-shop                   | 2ce4a9b3f6eabb27affe2cdb80cee71958142ac2 | 1,500         |
| junit-team/junit5                       | d33f47993d543c6e7c40e1e87fcc49a5e34d2fe2 | 2,479         |
| jupyter/notebook                        | 03fb31e32ebb06dfe56bd9c1b5106a729379d4b0 | 387           |
| jwt/ruby-jwt                            | 340f1f5e05225fcf487b30883bc6f28c095d139b | 156           |
| koalaman/shellcheck                     | d41442190ed339cf4b10d13fd3adf65e87c94bd1 | 101           |
| ktorio/ktor                             | 9e23fdd59899757c87b2c282f31adc4b849e7512 | 3,333         |
| kubernetes/examples                     | 22934a040acbb0c0aa103023ccbd871507bf17f6 | 457           |
| kubernetes/ingress-nginx                | dbb11b92ddb77bee9c35e462479129354c84f939 | 1,150         |
| laravel/framework                       | 140cabc12ca4dacf61c87e63390694dafa89ff8f | 3,556         |
| libuv/libuv                             | 44a28327d156ae18ef3787ff6abae544d40c810b | 501           |
| lua/lua                                 | febad3d2559631411aaa9916597617ed5a76a185 | 111           |
| mastodon/mastodon                       | aa681189f3ef03f319cdb8674c3bdb623f6da4f1 | 10,164        |
| minio/minio                             | 7aac2a2c5b7c882e68c1ce017d8256be2feea27f | 1,364         |
| mitmproxy/mitmproxy                     | 484d8a5b4f1354834435fcb6cb57e81d542a9e98 | 1,288         |
| mochajs/mocha                           | 2276e75ae24b99718bf0ef639442d705f05cbbb2 | 704           |
| mrdoob/three.js                         | 0fe7e6bb91025073059da5e532e569a2e0f377a0 | 6,065         |
| neovim/neovim                           | fccbf6028b2cb197d295a64d4f968dfe53d0590f | 3,938         |
| nestjs/nest                             | ae947f4d266fce1cc198a70fb145b73a69748d55 | 2,848         |
| netty/netty                             | da7e3dd7721f261a822729682531e7b5bc1e3267 | 4,373         |
| nlohmann/json                           | f19ae72ba9be6d51f0c360915228bfd52077f114 | 1,690         |
| nvm-sh/nvm                              | 16b74e58f04b71f298642b497ec73409cd7a9443 | 711           |
| octokit/octokit.js                      | fa21b9e783c2aee32425abdad5eff2b6632f701b | 34            |
| ohmyzsh/ohmyzsh                         | 85eb471f60886ff4344dc7ede65b247640ccb287 | 1,235         |
| openssl/openssl                         | 7c7d4fdd966d4b73fb65ca769f433797120854b3 | 6,240         |
| pallets/flask                           | 49943b5a94413a530761350f04e896f76e8d620e | 236           |
| pandas-dev/pandas                       | f6b3856d5baf960c829c804278301d07d730e34d | 2,704         |
| paramiko/paramiko                       | e93073265bd7d3347ccf9f04fc1d37708edf5ea2 | 196           |
| phoenixframework/phoenix                | 5d4037f2bcefd3ccb5afaefbd61382fca1c290b2 | 513           |
| phpseclib/phpseclib                     | 5636a871c11e3235592829d81974763e4fceb58c | 665           |
| prettier/prettier                       | 021c034ef15a1e82e58c300de127ba00a1f60565 | 9,938         |
| prometheus/prometheus                   | e35825187246efe0da4728c9b1819c4392affcdc | 1,801         |
| protocolbuffers/protobuf-go             | 6e31c14511c004c09c001be44fa4b470f50031ef | 647           |
| psf/requests                            | 76dfda3dbbe33933fa68700320ad889a3b97aa6a | 130           |
| puma/puma                               | 64269dba53b3844e18198839f87bd2ed14cfbf31 | 479           |
| pytest-dev/pytest                       | b252dc21da10c669486b2ace7b052a6b049b7e4b | 717           |
| rails/rails                             | 235eac3045f4484e60dd69349b0c0e0a6a57402e | 5,088         |
| redis/redis                             | a69622cf98a9dc4a18629b7603360e4e1cab0ed8 | 1,963         |
| rubocop/rubocop                         | e60a2a5e44851ec993c6cf08b4c56f8ca3267572 | 2,318         |
| rust-lang/mdBook                        | fa459cce6a11308d9e8e522ea98e7e194dc8ce65 | 765           |
| rustls/rustls                           | 2ca1df77470bf62c3ea8232de57baabf5a99e7c1 | 1,111         |
| saltstack/salt                          | e25996f4fcc9b9639e6f518d04921b687a4d336e | 6,066         |
| scikit-learn/scikit-learn               | d7914e80432c3d0ae44911ab67b4aeb0e3c2d391 | 1,812         |
| scrapy/scrapy                           | 5a327c210739f002b1ab422f1d1a4b332df826a3 | 734           |
| serde-rs/serde                          | 8efca92505350244fc238dedb719d9d28b00bb21 | 361           |
| sharkdp/bat                             | 902b7eb37fd4b14d9820d7aa46dceb53f447d419 | 1,031         |
| sinatra/sinatra                         | 2e3f79139154b8bfdaad7ad516f35dcb0e70446a | 292           |
| sindresorhus/awesome                    | bc98e517ddca672f55f9857d714fc3ea3c3540b2 | 23            |
| sindresorhus/got                        | 4167819633e1f340d1279e35a9996676dcbbc35f | 227           |
| slackapi/node-slack-sdk                 | d1ef38fe73a2080506bfab7adb8753aae8ff7d60 | 2,426         |
| socketio/socket.io                      | 14be6b2215da7c359cc3fd4cd7d5b8e0d1850f6f | 869           |
| spf13/cobra                             | 7e347144575b042e329f09a3d14110197f6d293a | 68            |
| spring-projects/spring-petclinic        | 3be767b4d6ebde5e331302c546d31a3e6884737c | 134           |
| square/okhttp                           | 2fe847b8d81f538f6429486df6c45169db230617 | 846           |
| square/retrofit                         | 15c73375c1bd118fcb8ddab24b77c95585b13269 | 1,110         |
| starship/starship                       | d12b19df5f0d7a059ead846708212faec0492266 | 835           |
| streamlit/streamlit                     | 8726ddc00515e26bd35f4aff904596747ac3f4be | 10,553        |
| stripe/stripe-node                      | 82fcffbb9d570af555a919c449a485c17cbbf265 | 1,456         |
| sveltejs/svelte                         | 2185d00b751f361ddbd42311bad75888785100e1 | 10,870        |
| symfony/console                         | 11817897dd89b00a55d3138a662feb201e4ffcce | 628           |
| tailwindlabs/tailwindcss                | 4a74dde2ee972de7f58548ac6f8b626ffc19f002 | 569           |
| terraform-aws-modules/terraform-aws-eks | f057d60777dce405957db9afe9a22cac1783a365 | 185           |
| tidyverse/ggplot2                       | 58993d85fff07dcd5683647cf1575ab4b0ceb6f4 | 1,169         |
| tldr-pages/tldr                         | c7ce2b9080babb298550a6804a6cd7728a3c0a91 | 43,889        |
| tokio-rs/tokio                          | 5b726c6fd0b058af3664fbbfd5fa20a75ebb73be | 900           |
| traefik/traefik                         | b66bd2d9997f3e101644213552880acd6442bf78 | 2,541         |
| trpc/trpc                               | cc244082da130563811707d8d3bd0bbfef1c99dd | 1,916         |
| trufflesecurity/trufflehog              | de08ba546b29b41af0a67d8eb5e2e85f60182a3c | 3,658         |
| twbs/bootstrap                          | 1ad03a13b2e7d34cee40289282ddbfe941108d06 | 1,015         |
| vapor/vapor                             | 7bb6ad2c83fd7e9b2f68306c2255dd0e5e14f7f0 | 929           |
| vim/vim                                 | 040a313aa9003a5a47ce9e4cdd112b8cd064d1d8 | 8,776         |
| vitejs/vite                             | 744c1c3c6a98234674b51a081467c4c17e16337f | 3,127         |
| vuejs/core                              | 2f58b13776679d67f1de87f45e148d72ea73ef9e | 710           |
| webpack/webpack                         | 1da7a551b2b34912ca7bab6b0c5fff05c835cd2f | 124,870       |
| withastro/starlight                     | 4958a7d78099cb9f0e398e575a2843e138c7efdd | 1,149         |
| zigtools/zls                            | ceb8d3f6a070cfd7b596406f799fbb693c3c92ff | 115           |

FIX READY 4f224ee95187a8dace4316c5db07527ea495ccd4
