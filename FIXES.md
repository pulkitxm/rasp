# FGL: rasp files, rasp grep and rasp loc against fd, ripgrep and tokei

Work in progress. Base c1f7ce4673daa4e6a937c5eea334bd3651c401fd of train-ci-parts, branch find-far.
Originals: fd 10.5.2, ripgrep 16.0.0, tokei 15.0.0.

## Faults and fixes

1. `rasp files -L` left out everything behind a link that points to a parent of the start folder, without a word. fd 10.5.2 lists it. To see it: `mkdir -p a/start a/beside; touch a/beside/x; ln -s .. a/start/up; cd a/start; rasp files -L`. Fixed in crates/rasp-grep/src/ignore/walk.rs, dir.rs and src/files/walk.rs. rasp grep keeps the rule of ripgrep.
2. `rasp files` with `-x`, `-X` or `-l` said "Found 0 files" on a terminal after it had handled files. Fixed in src/files/exec/job.rs.
3. `rasp files -X echo {} {}` was refused with a usage line without `files`. Fixed in src/files/opts.rs.
4. `rasp files -h` said ".(git|rasp files|rasp)ignore" where it means ".(git|fd|rasp)ignore". Fixed in src/files/opts.rs.

## Projects

58 projects, shallow clones.

| Project | Commit | Files |
| --- | --- | --- |
| Alamofire/Alamofire | e2b7fd322870 | 573 |
| ansible/ansible | c27ae0968dfa | 5950 |
| BurntSushi/ripgrep | 496a9db8afad | 231 |
| clap-rs/clap | 275db34ea9ac | 645 |
| cli/cli | 0c8853fe5d5b | 1727 |
| curl/curl | e31d22f8650c | 4801 |
| django/django | bb4be85f88aa | 7109 |
| elixir-lang/elixir | 3e5c396f9fba | 784 |
| expressjs/express | 43fca52d28a4 | 216 |
| facebook/react | 599f5cd016e1 | 7353 |
| flutter/samples | 6e54d9000b5d | 2887 |
| fmtlib/fmt | ec3aa082b5df | 148 |
| gin-gonic/gin | 27797b155561 | 136 |
| git/git | b8df996a24bc | 4882 |
| gohugoio/hugo | 6db7f67a95e7 | 2715 |
| google/guava | 8828ed0cfa6f | 3284 |
| hashicorp/terraform | ff79b3b490ca | 5687 |
| jekyll/jekyll | 97c3bdc822df | 815 |
| JetBrains/kotlin-web-site | 1c0bacf795bd | 2173 |
| jgm/pandoc | 26e2f66c0d55 | 3103 |
| jqlang/jq | d1b398572f8a | 440 |
| JuliaLang/IJulia.jl | ab94cf078bbf | 65 |
| jupyter/notebook | 03fb31e32ebb | 387 |
| kubernetes/kops | 1b5582d67aae | 17933 |
| laravel/laravel | a61022aaf79c | 66 |
| lf-lang/lingua-franca | f1e9cb82d4e2 | 2003 |
| microsoft/TypeScript-Website | 0f42ac73308b | 1086 |
| neovim/neovim | fccbf6028b2c | 3938 |
| nlohmann/json | f19ae72ba9be | 1690 |
| numpy/numpy | fdcb378fee5e | 2353 |
| nvim-lua/kickstart.nvim | 33f589f61165 | 18 |
| ocaml/dune | da85e11b8578 | 8696 |
| ohmyzsh/ohmyzsh | 85eb471f6088 | 1235 |
| pallets/flask | 49943b5a9441 | 236 |
| phoenixframework/phoenix | 5d4037f2bcef | 513 |
| postgres/postgres | 124a4093ef74 | 7790 |
| prettier/prettier | 7daf52eaa213 | 9938 |
| prometheus/prometheus | e35825187246 | 1801 |
| psf/requests | 76dfda3dbbe3 | 130 |
| pytest-dev/pytest | b252dc21da10 | 717 |
| python/mypy | cf6a17086cfc | 1952 |
| rails/rails | 3a4fc24cdeab | 5087 |
| redis/redis | a69622cf98a9 | 1963 |
| rust-lang/cargo | 02e765c49a63 | 3111 |
| scikit-learn/scikit-learn | d7914e80432c | 1812 |
| serde-rs/serde | 8efca9250535 | 361 |
| sharkdp/bat | 902b7eb37fd4 | 1031 |
| sharkdp/fd | d5e53849ce96 | 61 |
| spring-projects/spring-petclinic | 3be767b4d6eb | 134 |
| square/okhttp | 2fe847b8d81f | 846 |
| sveltejs/svelte | 2185d00b751f | 10870 |
| symfony/console | eb4702f0b13c | 628 |
| tokio-rs/tokio | 5b726c6fd0b0 | 900 |
| twbs/bootstrap | 1ad03a13b2e7 | 1015 |
| vuejs/core | 2f58b1377667 | 710 |
| webpack/webpack | de6b7842804e | 124717 |
| withastro/astro | 828cedfc8053 | 7730 |
| XAMPPRocky/tokei | c14f74471627 | 261 |
