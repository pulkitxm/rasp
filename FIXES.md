# FGL: rasp files, rasp grep and rasp loc against fd, ripgrep and tokei

Base c1f7ce4673daa4e6a937c5eea334bd3651c401fd of train-ci-parts, later merged up to 47733658 of the same branch, because main did not hold #982 yet.
Originals: the official binaries of ripgrep 16.0.0, and fd 10.5.2 and tokei 15.0.0. Machine: Linux x86_64, 4 cores.

The short of it: the three commands do what the originals do on 58 public projects and in about 40,000 comparisons on made-up folders. Five faults were found and fixed. One of them loses results: `rasp grep -l` typed at a prompt could leave out files.

## Faults and fixes

1. **`rasp grep -l` left out files when stderr was a terminal.** To print "Found N matches in M files", rasp read every file to its end. When a zero byte came late in a file, the file then counted as binary, was not listed, and the command ended with 1 instead of 0. ripgrep stops at the first match and lists the file. It also happened in `rasp grep -l X | xargs ...` at a prompt, because only stderr has to be a terminal. In a pipe with stderr redirected all was well, so the parity tests never saw it.
   To see it: `yes needle | head -40000 > late.txt; printf '\0\n' >> late.txt; rasp grep -l needle` printed no file and "Found 37,448 matches in 1 file".
   Now `-l` and `--files-without-match` stop as early as ripgrep and the last line counts the files that were listed ("Found 1 file"). Before, `--files-without-match` ended with a number that had nothing to do with its list. It is also faster on a terminal: see Speed.
   Commit "List the same files with rasp grep -l on a terminal as in a pipe". Test: grep_lists_the_same_files_on_a_terminal_as_in_a_pipe (tests/timing_footer.rs), seen to fail without the fix.
2. **`rasp files -L` left out everything behind a link to a parent of the start folder**, without a word. To see it: `mkdir -p a/start a/beside; touch a/beside/x; ln -s .. a/start/up; cd a/start; rasp files -L`. fd 10.5.2 lists `up/beside/x`. The reason: fd 10.5.2 ships the crate ignore 0.4.34, and rasp shares the walker of rasp grep, which is ignore 0.4.35, where such a link counts as a loop. rasp grep keeps that rule, as ripgrep has it.
   Commit "List what is behind a followed link to a parent of the start folder in rasp files". Test in tests/files_cli.rs.
3. **`rasp files -x`, `-X` and `-l` said "Found 0 files"** on a terminal after they had handled files. Commit "Count the files that rasp files hands to a program". Test in tests/timing_footer.rs.
4. **A refused `-X` command showed a usage line without `files`** (`rasp files -X echo {} {}`). Commit "Name rasp files in the usage of a refused batch command". Test in tests/files_cli.rs.
5. **`rasp files -h` named the ignore files as `.(git|rasp files|rasp)ignore`**, now `.(git|fd|rasp)ignore`. Commit "Name the ignore files that rasp files reads in its short help". Test in tests/files_cli.rs.

## Results before and after

A job is one command line in one folder, run with both programs; exit code, output and messages are compared. Order is only compared where it is promised.

| What | Jobs | Differences before | after | What is left |
| --- | --- | --- | --- | --- |
| grep, 58 projects, 67 option sets | 3886 | 6 | 6 | one binary file in kops; ripgrep differs from itself there from run to run, equal with `--sort path` |
| files, 58 projects, 65 option sets | 3770 | 53 | 53 | the order of `-X`, and which file `-1` picks |
| loc, 58 projects, 16 option sets (2 on webpack) | 914 | 9 | 9 | tokei crashes ("capacity overflow") with `-f -s files`, rasp does not |
| random ignore files and links, all three | 3348 | 21 | 18 | older rules in fd and tokei, see below |
| the same against fd and tokei rebuilt with ignore 0.4.35 | 3348 + 3686 | not run | 5 + 3 | the wording of tokei's log, and the link of fault 2 |
| random patterns, contents and options, grep | 8000 | 0 | 0 | |
| the same with stderr on a terminal | 3300 | not run | 67 | the wording of `-M`, see below |
| odd files (names, encodings, binary, links, pipes) with stderr on a terminal | 436 | 28 | 14 | see below |
| random options, files | 5000 | 3 | 3 | ignore files with a broken line |
| random sources, loc | 3600 files, 7 formats | 1 | 1 | order of two equal rows |

Also equal: files and folders without read permission (as a user that is not root), git worktrees, nested repositories, .git/info/exclude, global ignore files, config files and environment, arguments that are not UTF-8, limits of 10 to 24 open files, a 5 GB sparse file, a 198 MB file and a line of 39 MB, and a pipe that is closed early in 13 forms (rasp ends quietly; tokei panics or complains in two).

## Known differences, left as they are

- fd 10.5.2 lists a broken link under `-L` although an ignore file excludes it. rasp leaves it out.
- fd 10.5.2 and tokei 15.0.0 drop rules of an ignore file that has a byte order mark or a broken line. rasp uses the good lines, as ripgrep does.
- tokei crashes with JSON output on names that are not UTF-8, and with `-f -s files` on nine projects. rasp works.
- `rasp loc -e '['` is refused with exit code 2; tokei logs it and goes on.
- With stderr on a terminal, `rasp grep -M N` says "[Omitted long line with 3 matches]" where it says "[Omitted long matching line]" otherwise, and `-U --crlf --trim` can print other line ends. The last line of rasp turns on the counting of ripgrep, and ripgrep prints the same with `--stats`.
- For the same reason `rasp grep -c` on a terminal is slower than ripgrep when a pattern hits nearly every character: `-c .` on kops 2.6 s against 0.13 s, `-c e` 0.27 s against 0.11 s, `-c import` 75 ms against 69 ms. A cure has to change what the last line counts, so it is a decision for the owner.
- In a parallel search a binary file can give more or fewer lines from run to run, in ripgrep as well: how much is read before the zero byte is seen depends on the thread. `--sort path` or `-j1` makes it steady.

## Speed

Median of 11 runs in ms, warm file cache, output thrown away. rasp was built without link-time optimization, as the job "No command gets slower" builds it, so a release is a little faster. More than 1x means that rasp is faster.

(to follow)

## For others

- The guide of rasp files on the site says that every fd flag is there. `fd --gen-completions` is not: `rasp files --gen-completions bash` ends with "unexpected argument" and code 2.

## Checks

(to follow)

## Projects

Shallow clones, deleted afterwards.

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
