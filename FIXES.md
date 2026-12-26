# SHD: shell scripts and Dockerfiles

Base: `train-ci-parts` at `c1f7ce4673`, merged again at `f0d11bc` before the last tests. `origin/main` did not hold #982 yet.

rasp was compared with ShellCheck 0.12.0, shfmt 3.15.0 and hadolint 2.16.1 on 175 public projects: 14,369 shell files, 1,676 Dockerfiles and 87,358 findings of the official tools. Each project kept its own `.shellcheckrc`, `.editorconfig`, `.hadolint.yaml` and `.gitignore`. Three faults were found and fixed. None of them is a finding that is wrong or missing on these projects without an explanation.

## Faults and fixes

### 1. `rasp fmt` rewrote `.sh` files of other languages as bash

`Leave files named .sh in another language as they are`

```sh
printf '#!/usr/bin/perl\nmy $x = 1;\nprint $x;\n' > a.sh
rasp fmt a.sh
```

- Before: the semicolons are gone, so Perl refuses the script. Files for node, python, csh, fish or ucode either lost text in the same way or made the run fail with exit 2. `lint --fix` could also turn the backticks of a node or ucode file into `$(...)`.
- After: `rasp fmt` leaves the file as it is and says that its first line runs another program. `lint --fix` does not touch it. `lint` still reports SC1071 or SC1008, as ShellCheck does.
- Shaders named `.sh` were already left alone. In a run over several files this was not said; now it is.
- shfmt itself has the first fault, so this is a new, documented difference (`DIVERGENCES.md`, and one sentence on the page of the languages).
- Test: `a_script_of_another_language_is_left_as_it_is` in `tests/shell_parity.rs`, and a unit test in `src/tools/shell/other.rs`.

### 2. `lint --fix` broke a here-document between backticks for dash

`Leave a here-document between backticks out of lint --fix`

```sh
printf '#!/bin/sh\nx=`cat <<EOF\nhi\nEOF`\necho "$x"\n' > a.sh
rasp lint --fix a.sh; dash a.sh
```

- Before: the last line became `EOF)`, and dash stops with "Syntax error: end of file unexpected". bash only warns.
- After: the finding (SC2006) stays and the script is not changed.
- Test: `lint_fix_leaves_a_here_document_between_backticks` in `tests/shell_parity.rs`.

### 3. `SHELLCHECK_OPTS` in the environment changed the findings in Dockerfiles

`Lint Dockerfiles without the options of SHELLCHECK_OPTS`

```sh
printf 'FROM debian:12\nRUN cd /tmp && echo $x\nRUN cd /tmp\n' > Dockerfile
SHELLCHECK_OPTS='-S error' rasp lint
```

- Before: `-S error` dropped SC2164 and SC2086 without a word, `-e SC2086` cancelled the exclusions of rasp and gave a false SC2154, and `-f gcc` left the run incomplete.
- After: the findings are the same as without the variable, as with hadolint, which does not read it. For shell scripts and for actions the variable still counts, as with ShellCheck and actionlint.
- Test: `options_for_shellcheck_in_the_environment_change_nothing` in `tests/docker_parity.rs`.

The three tests fail with the binary of the base commit.

## The projects, before and after

| Project | Commit | Shell files | Dockerfiles | Findings of the official tools | Before: missing / extra | Before: files formatted in another way | After: missing / extra | After: files formatted in another way | Exit before (lint, fmt) | Exit after (lint, fmt) |
|---|---|---|---|---|---|---|---|---|---|---|
| acmesh-official/acme.sh | `f5e0d74f8472` | 310 | 1 | stopped | see note | 0 | as before | 0 | 2, 0 | 2, 0 |
| adoptium/containers | `b017c944b616` | 88 | 132 | 408 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| ahgraber/homelab-gitops-k3s | `fbd82258a810` | 16 | 1 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| akash-network/awesome-akash | `f036bf56907b` | 91 | 100 | 1397 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| akinomyoga/ble.sh | `152942758f56` | 149 | 0 | 1145 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| alanhe421/alfred-workflows | `6c5895cc1035` | 19 | 0 | 43 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 0 |
| AlbanAndrieu/ansible-windows | `a1d0aa0f5a49` | 6 | 3 | 30 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| alexfazio/plankton | `085d6727f0fd` | 56 | 1 | 145 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| alpinelinux/alpine-make-rootfs | `104d1f34c9a1` | 1 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| angristan/openvpn-install | `b330a02a1a30` | 10 | 2 | 6 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| anthropics/rattle | `3237c1496bb7` | 182 | 0 | 1133 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| apache/airflow | `efc5542fb6f0` | 102 | 31 | 35 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| apache/spark-docker | `f5aa23cb05f3` | 60 | 221 | 1074 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| apptainer/apptainer | `380e3c6e20d5` | 12 | 4 | 39 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| aqzt/kjyw | `2c1b738a7436` | 247 | 0 | 6601 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| archivy/archivy-docker | `f8b7cced5993` | 2 | 2 | 21 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| archlinux/arch-install-scripts | `22493153c753` | 0 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| archlinux/archinstall | `2c25540ad56b` | 1 | 0 | 1 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| Aridhia-Open-Source/PHEMS_federated_node | `13edb704c402` | 24 | 1 | 36 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| asdf-community/asdf-php | `5bac2089e53c` | 4 | 0 | 1 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| asdf-vm/asdf | `b067cb840953` | 38 | 0 | 10 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| attevon-llc/OpenTranscribe | `04005003d57d` | 125 | 9 | 353 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| ausaccessfed/valhammer | `c91d8a08439d` | 0 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| auto-mobile-oss/auto-mobile | `c6edacc84f7c` | 684 | 1 | 867 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| awslabs/amazon-eks-ami | `e7b9ad15f0bd` | 84 | 2 | 248 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| awslabs/aws-ec2rescue-linux | `a5699acc409d` | 2 | 0 | 79 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| ayutaz/piper-plus | `8005ea91d691` | 39 | 13 | 69 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| azlux/log2ram | `888083c67a46` | 5 | 0 | 1 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| Azure-Samples/azuresandbox | `7ba0c235354d` | 29 | 1 | 98 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| Bash-it/bash-it | `45c1e76bb259` | 368 | 0 | 11 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| basherpm/basher | `7c3d238ce263` | 30 | 1 | 110 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| bashup/events | `c11ca0f424f7` | 1 | 0 | 2 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| bats-core/bats-core | `76427d918113` | 279 | 2 | 15 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| bevry/dorothy | `605bcd8332c0` | 55 | 0 | 713 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| BGforgeNet/FO2tweaks | `ad80fd8d9de0` | 5 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| bitnami/containers | `77400bad4c0c` | 2135 | 259 | 1268 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| BitterSecurity/Decepticon | `0854c6632507` | 17 | 11 | 84 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| bitwarden/self-host | `f8a61b5f0f65` | 18 | 1 | 138 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| blobcity/db | `2df5506baaf4` | 4 | 1 | 16 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 0 |
| borgmatic-collective/docker-borgmatic | `8d5accb82a3e` | 10 | 1 | 1 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| bububa/MongoHub-Mac | `304eeae7c9d3` | 1 | 0 | 1 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 0 |
| bugsnag/bugsnag-js | `895c7ca1baa6` | 9 | 32 | 103 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 0 |
| buildroot/buildroot | `e77a08cbbe3a` | 176 | 1 | 639 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| caelestia-kde/caelestia | `b5bc04ba86df` | 279 | 0 | 1923 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| canonical/authd | `d9b84a40782a` | 34 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| catppuccin/kde | `6606b5179cfc` | 7 | 0 | 13 | 6 / 0 | 0 | 6 / 0 | 0 | 1, 0 | 1, 0 |
| cdrage/containerfiles | `e302c33f547f` | 19 | 17 | 153 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| ChrisTitusTech/linutil | `ed23c167da1d` | 201 | 0 | 4 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| CISOfy/lynis | `a9527dc768f4` | 3 | 0 | 71 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| civiform/civiform | `34f2f0101edd` | 10 | 6 | 57 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| cloudnative-pg/postgres-containers | `e3de366a7cc2` | 0 | 1 | 4 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| coder/xum | `b49037cbfad6` | 51 | 3 | 11 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| confluentinc/kafka-images | `91e51554074e` | 5 | 5 | 43 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| containers/conmon-rs | `1605b2c0508a` | 0 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| coollabsio/coolify | `e3e8348ef09f` | 29 | 8 | 105 | 3 / 0 | 0 | 3 / 0 | 0 | 1, 1 | 1, 1 |
| dehydrated-io/dehydrated | `48866b0e85b4` | 0 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| developeranaz/MEGA-INDEX-CLOUDFLARE | `f5d2f058f4be` | 4 | 1 | 29 | 0 / 0 | 0 | 0 / 0 | 1 | 1, 0 | 1, 0 |
| devops-infra/action-pull-request | `35138b6e085d` | 13 | 1 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| Devsoul2026/Hermes-One-Click | `39bac76c4b43` | 26 | 2 | 126 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| Didstopia/7dtd-server | `7735933e36b2` | 8 | 1 | 22 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 0 |
| direnv/direnv | `3d0b4ae1ed83` | 8 | 0 | 9 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| docker-library/buildpack-deps | `db70a774dee0` | 4 | 28 | 40 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| docker-library/golang | `a7395c6849d5` | 4 | 28 | 79 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| docker-library/mysql | `4fc9c40422de` | 8 | 4 | 63 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| docker-library/official-images | `fb68f6f191ab` | 123 | 1 | 495 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| docker-library/php | `2e2631b4be57` | 4 | 70 | 771 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| docker-library/postgres | `5f4fd2610c1a` | 47 | 20 | 550 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| docker-library/python | `89e9db243d3a` | 4 | 40 | 252 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| docker-library/redis | `6a0352007d6a` | 16 | 11 | 127 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| docker-library/wordpress | `d1af2245d896` | 43 | 36 | 310 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| docker-mailserver/docker-mailserver | `88751d6e2a02` | 136 | 1 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| dokku/dokku | `a920b64f660d` | 200 | 39 | 91 | 1 / 0 | 0 | 1 / 0 | 0 | 1, 0 | 1, 0 |
| dylanaraps/neofetch | `ccd5d9f52609` | 0 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| dylanaraps/pure-bash-bible | `8c19d0b482b0` | 2 | 0 | 1 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| EISMGard/github-audit-tool | `e90ccf544da0` | 0 | 1 | 1 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| elastic/dockerfiles | `40738b6c3d1a` | 0 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| EratoLab/erato | `50074daa4a78` | 22 | 10 | 31 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| facioquo/stock-indicators-dotnet | `ff23e390ac0e` | 12 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| facioquo/stock-indicators-python | `bb03c97d130f` | 2 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| freelensapp/freelens | `593cac1e2550` | 3 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| getknit/knit | `b9f43329c4a9` | 29 | 0 | 16 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| ggoneiESS/h5cpp | `d43b7af56802` | 4 | 3 | 87 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| GhostWriters/DockSTARTer | `6ab357657223` | 280 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| gitwatch/gitwatch | `09f5f6102d01` | 12 | 1 | 66 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| gliderlabs/docker-alpine | `25d285ff5901` | 21 | 46 | 6 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| go-ap/fedbox | `527e4bd89957` | 8 | 0 | 28 | 0 / 0 | 0 | 0 / 0 | 2 | 1, 2 | 1, 2 |
| google-coral/coralnpu | `4fbfcb1f9896` | 18 | 3 | 91 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| grafana/docker-otel-lgtm | `708b6480d055` | 45 | 17 | 6 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| grafana/grafana-ansible-collection | `e312340e870a` | 11 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| grafana/grafana-docker | `984f4e02876e` | 5 | 2 | 12 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| grafana/k8s-monitoring-helm | `1f28a3825077` | 19 | 1 | 6 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| hadolint/hadolint | `1e102c0188d9` | 2 | 1 | 2 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| HariSekhon/Dockerfiles | `ac3d9aa424e0` | 101 | 100 | 100 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| HariSekhon/Templates | `6eade79a0455` | 3 | 1 | 13 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| hassio-addons/addon-base | `b77ddcae6a24` | 0 | 1 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| hassio-addons/repository | `0698fe25755e` | 1 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| heroku/heroku-buildpack-go | `0d7662867665` | 7 | 0 | 162 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| heroku/heroku-buildpack-nodejs | `2b84e3d54069` | 19 | 0 | 38 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| heroku/heroku-buildpack-php | `a3c47847dd31` | 12 | 0 | 2 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| heroku/heroku-buildpack-python | `a58c95b1e49e` | 28 | 1 | 12 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| HHS/simpler-grants-gov | `2836845e2495` | 23 | 5 | 84 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| home-assistant/docker | `8820e8bf4819` | 0 | 2 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| hwdsl2/setup-ipsec-vpn | `ab2c4290e41f` | 18 | 0 | 15 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| ironfox-oss/IronFox | `31a921c93351` | 47 | 1 | 6 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| jaclu/tmux-menus | `1943234dcb00` | 106 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| jamulussoftware/jamulus | `58f5ab290dc5` | 19 | 0 | 843 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| jdx/mise | `682173a579dc` | 60 | 12 | 23 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| jenkinsci/docker | `9813165180fa` | 12 | 13 | 34 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| joehillen/sysz | `8da8e0dcbfde` | 1 | 0 | 1 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| junegunn/fzf | `1ae21f2e1d85` | 6 | 1 | 53 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| jupyter/docker-stacks | `b9ddbd74e6e4` | 30 | 31 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| ko1nksm/getoptions | `139d121807db` | 20 | 1 | 88 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| koalaman/shellcheck | `d41442190ed3` | 0 | 8 | 68 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| kubernetes/git-sync | `bbc067cb7d33` | 14 | 5 | 26 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| kubernetes/ingress-nginx | `dbb11b92ddb7` | 25 | 13 | 135 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| kward/shunit2 | `f39734a3dd56` | 21 | 0 | 16 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| linuxserver/docker-baseimage-alpine | `d76d781fac76` | 0 | 3 | 12 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| mailcow/mailcow-dockerized | `2dbcac6c142f` | 61 | 15 | 1331 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| masonr/yet-another-bench-script | `d0f58f674d59` | 3 | 0 | 4 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| moby/moby | `507bc98d1dc6` | 23 | 15 | 212 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| mvdan/sh | `43f11140a9ca` | 10 | 1 | 162 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| nextcloud/all-in-one | `138f697e3460` | 49 | 22 | 34 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| nextcloud/docker | `d4b0e03ac41a` | 28 | 28 | 365 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| nginx/docker-nginx | `0f97ccfcfb9b` | 31 | 16 | 249 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| NOAA-EMC/global-workflow | `87e478715d95` | 255 | 0 | 67 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| nodejs/docker-node | `bfa129e664ab` | 26 | 24 | 96 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| NomicFoundation/slang | `cafe96c63f44` | 9 | 1 | 13 | 8 / 0 | 0 | 8 / 0 | 0 | 1, 0 | 1, 0 |
| NVIDIA/go-dcgm | `53a164a78541` | 5 | 1 | 6 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| nvie/gitflow | `d2eee63886e2` | 1 | 0 | 3 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| nvm-sh/nvm | `16b74e58f04b` | 8 | 1 | stopped | see note | 0 | as before | 0 | 2, 0 | 2, 0 |
| ohmybash/oh-my-bash | `94c2977eda06` | 230 | 0 | 2599 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| ohmyzsh/ohmyzsh | `85eb471f6088` | 17 | 0 | 192 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| openwrt/openwrt | `6189edf2ca2a` | 141 | 0 | 2470 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| openzipkin/docker-java | `35f905d53395` | 1 | 1 | 10 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| Pagefind/pagefind | `189c45f2c854` | 18 | 2 | 35 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| palletone/go-palletone | `8877b0e1e36f` | 170 | 9 | 3282 | 0 / 0 | 0 | 0 / 0 | 42 | 1, 2 | 1, 0 |
| petervanderdoes/gitflow-avh | `40fc2df960d0` | 1 | 0 | 15 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| php/php-src | `c95e850383b0` | 19 | 1 | 137 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| PHPCSStandards/PHP_CodeSniffer | `bb83abc76a35` | 4 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| phusion/baseimage-docker | `81490388e598` | 14 | 1 | 60 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| pi-hole/pi-hole | `f961c0b318cb` | 34 | 18 | 79 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| pivpn/pivpn | `dc449dff210d` | 26 | 0 | 5 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| primalmotion/SSHTunnel | `6048a657adbc` | 6 | 0 | 6 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 0 |
| puppeteer/puppeteer | `31a9f82ac01c` | 1 | 1 | 2 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| pyenv/pyenv | `4c96c6f8973d` | 66 | 1 | 268 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| Rath-Team/OpenRath | `f39331700fb4` | 8 | 1 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| rbenv/rbenv | `305403b95d96` | 26 | 0 | 28 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| rbenv/ruby-build | `3f76961400e8` | 15 | 0 | 11 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| romkatv/powerlevel10k | `00919c410b0b` | 2 | 0 | 54 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| rupa/z | `d37a763a6a30` | 1 | 0 | 23 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| rust-lang/docker-rust | `44c173e3455c` | 0 | 16 | 36 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| sameersbn/docker-gitlab | `0251f55b0909` | 5 | 1 | 19 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| SamWarden/user_service | `220542f176dd` | 0 | 1 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| SeleniumHQ/docker-selenium | `e1485ae52ac1` | 66 | 23 | 976 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| shellspec/shellspec | `f2d13f991885` | 253 | 4 | 837 | 0 / 0 | 2 | 0 / 0 | 2 | 1, 2 | 1, 2 |
| Shopify/toxiproxy | `b8b62b6238c2` | 0 | 1 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| sorin-ionescu/prezto | `a7c61670c349` | 0 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| Sovereign-Engineering/obscuravpn-client | `5b695de4782f` | 33 | 3 | 4 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| SpriteLink/NIPAP | `44a1703ff6f5` | 4 | 2 | 43 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| sstephenson/bats | `03608115df20` | 30 | 0 | 22 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| super-linter/super-linter | `e6a2014800d8` | 72 | 9 | 34 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| termux/termux-packages | `da65ca9bfb14` | 4059 | 2 | 48503 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| testssl/testssl.sh | `e64c0d860402` | 19 | 3 | stopped | see note | 0 | as before | 0 | 2, 0 | 2, 0 |
| The-DevOps-Daily/devops-daily | `c164ca351e5d` | 2 | 1 | 4 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |
| tiangolo/uvicorn-gunicorn-docker | `1b0ada4358bb` | 4 | 4 | 11 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| timescale/timescaledb-docker | `81354fbede11` | 3 | 1 | 36 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| tj/git-extras | `823b9d1b086b` | 86 | 0 | 103 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| tj/n | `443f75e6bb42` | 16 | 0 | 2 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| trimstray/htrace.sh | `a5d0a3c24d99` | 3 | 0 | 29 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| TypedDevs/bashunit | `80469f90a940` | 549 | 1 | 408 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 2 | 1, 2 |
| wting/autojump | `ee21082751da` | 2 | 0 | 29 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| XuehaiPan/nvitop | `2dc93ee47311` | 2 | 3 | 13 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| zdharma-continuum/zinit | `2cfdb49d2acd` | 3 | 1 | 4 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| zsh-users/zsh-autosuggestions | `85919cd1ffa7` | 1 | 1 | 19 | 0 / 0 | 0 | 0 / 0 | 0 | 1, 0 | 1, 0 |
| zsh-users/zsh-syntax-highlighting | `0c549153c86f` | 0 | 0 | 0 | 0 / 0 | 0 | 0 / 0 | 0 | 0, 0 | 0, 0 |

### Notes to the table

- "Missing / extra" counts findings by file, line, column and rule. Files that only one side reads are left out on both: folders such as `vendor`, `build` and `dist`, and files that `.gitignore` names.
- `acmesh-official/acme.sh`, `nvm-sh/nvm` and `testssl/testssl.sh`: the official ShellCheck was stopped at 4.5 GB of memory, so there is nothing to compare. rasp names the scripts that it linted without data flow and ends with exit 2.
- `bitnami/containers`: one official run over all 2,135 scripts was stopped after 170 seconds. In 115 runs, one for each version of an image, it gives 908 findings, and rasp gives the same 908.
- `NomicFoundation/slang` and `catppuccin/kde`: SC1107 for a mistake in `.shellcheckrc`. ShellCheck repeats it for each script, rasp says it once.
- `coollabsio/coolify`, `dokku/dokku` and `testssl/testssl.sh`: DL1000 for `dockerfile.js`, `dockerfile.yaml` and `dockerfile.md`, which are not Dockerfiles and which only my comparison gave to hadolint.
- `shellspec/shellspec`: two files for which shfmt needs a second run to settle. rasp writes the settled text.
- `palletone/go-palletone` (42 files), `go-ap/fedbox` (2) and `developeranaz/MEGA-INDEX-CLOUDFLARE` (1) are formatted in another way only after the fix: these files start with `#!/usr/bin/expect`, and shfmt rewrites them as bash. This is fault 1, and the reason why `fmt` no longer ends with exit 2 in seven of the projects: the others hold Perl, node, csh or similar files that shfmt refuses.
- Where rasp ends `fmt` with exit 2 in both columns, shfmt refuses at least one script of the project too, mostly zsh syntax in a `.sh` file.
- hadolint 2.16.1 crashes on a few Dockerfiles; these files are not compared.

### What a fix does to a script

For 171 projects the syntax tree that bash reads was compared before and after `rasp fmt`, and before and after `rasp lint --fix`. No script that bash or dash could read became unreadable, and no file was lost. All differences are rewrites with the same meaning, which shfmt makes too: `$[a+1]` to `$((a + 1))`, backticks to `$(...)`, `[ -h x ]` to `[ -L x ]`, `$name` to `${name}` where the project turns SC2250 on.

2,700 changed Dockerfiles (lines dropped, doubled, moved or cut) were given to rasp and hadolint: 6,690 findings, and 2 files with another result. Both are invalid: a `COPY` before the first `FROM` with `# hadolint shell=bash`, and `RUN <<-E` inside a continued command.

## Known differences, not changed

- Scripts without an ending are neither formatted nor linted. In a run over a project rasp does not say so. 7,112 such scripts are in these projects. Named on the command line, `rasp lint` says that the file has no linter, and `rasp fmt` fails with exit 2.
- A zsh script named `.sh` gets SC1071, as from ShellCheck. rasp formats it when shfmt can read it, as shfmt does.
- `Dockerfile-dev` is not taken for a Dockerfile. `Dockerfile.dev` and `dev.Dockerfile` are.
- Folders such as `vendor`, `build` and `dist` are left out.

## For others

- A file that git tracks although `.gitignore` names it is not checked, and rasp says nothing. The page says that `.gitignore` is honoured, so this may be wanted. Seen in SeleniumHQ/docker-selenium, whose `.gitignore` holds `[Ss]cripts` while `scripts/ci/install_envsubst.sh` is tracked.

  ```sh
  git init -q . && printf 'scripts\n' > .gitignore && mkdir scripts
  printf '#!/bin/sh\necho $1\n' > scripts/a.sh && printf '#!/bin/sh\necho ok\n' > b.sh
  git add -f . && rasp lint             # Checked 1 file, no problems
  rasp lint scripts/a.sh                # SC2086
  ```
- `cargo clippy --no-default-features --bin rasp -- -D warnings` fails with 66 findings, 36 of them in `src/python_lean.rs` and none in the files of this branch. CI does not run this check, it only runs the tests of that build.

## Checks

On Linux, at `f41ceb35fd9f`, which holds `train-ci-parts` at `f0d11bc`:

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo test --no-default-features --bin rasp`: it compiles again with the repair of `src/python_lean.rs`, and all tests pass.
- `scripts/clippy-elsewhere.py` for Windows and macOS: clean. `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean, with the stand-in C compiler of that script, because the container has no Windows SDK.
- `cargo test --workspace --no-fail-fast`: 8,922 passed, 1 failed. The failed one, `the_installed_programs_name_the_same_options`, starts `dnf`, which was broken in the container (a package for Python 3.12 under 3.13). With a `dnf` that starts, it passes.
- Each of the three new tests and the new unit test ran 30 times, 8 at a time on 4 busy cores: no failure.
- `tests/honest_files.rs` and 16 other test files that take a permission away passed as a user that is not root.
- `scripts/bench.py count`: the largest change is +1.2% (`lint warm`), the others are at most 0.1%.

`train-ci-parts` got one more commit (`4773365`, `watch` and `rasp-write`) after the last full test run. It is not in the branch, so that the pushed commit is the tested one. It merges without a conflict.

## What could not be tried

- macOS and Windows: only linted, no test ran there.
- `swift-format` could not be installed for the parity tests, because its step needs Docker.
- The official ShellCheck on acme.sh, nvm and testssl.sh, for lack of memory. For them only rasp before and after was compared: no finding changed.
- `rkhunter/rkhunter` could not be cloned. `drwetter/testssl.sh` is `testssl/testssl.sh` and was left out.
- The formatted and fixed scripts of the projects were not run, only read by bash and dash.

FIX READY f41ceb35fd9fe672652c6afdd6e2cf927f244373
