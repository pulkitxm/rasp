# What an independent reader found

Your part is origin/wip-packages-battle-5: P1 and P2 in any case, then P3 and P4. Found by reading only: prove each point first, then one commit for each repair with a test that fails without it. Afterwards move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0. Delete this file, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

I read code only and ran nothing. `wip-packages-battle-5` was force-pushed while I read; its lines refer to the new head `56ecea520`, which differs from the old one only in a test.

## First: tonight, release 0.1.11

I found nothing in the workflow that publishes a wrong file or overwrites the released archives. The Apple silicon test sits inside the `build` call, so a broken Mac build stops the release. Four things need a hand:

**T1. The VS Code extension will be skipped.**
- **Where:** `.github/workflows/vscode-publish.yml:19` runs only if the whole Release run succeeded.
- **What happens:** the packages report says the AUR still refuses the key. That job fails, so neither store gets 0.1.11.
- **Sure:** certain in code; the AUR state comes from the report.
- **Repair:** after the release, run `gh workflow run vscode-publish.yml -R pulkitxm/rasp --ref v0.1.11`. Or repair the AUR key first.

**T2. Launchpad can fail while the job stays green.**
- **Where:** `.github/workflows/ppa.yml` ends after `dput`.
- **What happens:** the report says 0.1.10 failed this way on 26.04 and 27.04.
- **Sure:** certain.
- **Repair:** look at the PPA page by hand. Retry failed builds there.

**T3. The attached `.rpm` and `.apk` are unsigned.**
- **Where:** `release.yml:94-98` passes no signing keys to `scripts/package.sh`.
- **What happens:** the report says `rpm -i` on Fedora 45 refuses the 0.1.10 file. The dnf and apk repositories are signed separately.
- **Sure:** certain.
- **Repair:** point users to the repositories tonight. Commit `135981fa3` repairs it for 0.2.0.

**T4. apt, dnf and apk can stay at 0.1.10 unnoticed.**
- **Where:** `scripts/site-from-ci.sh` takes the newest Site run of the commit without checking its package version.
- **Input:** deploying the site before the Site run that follows the Release run.
- **Sure:** certain.
- **Repair:** deploy only after that run is green. Then check `Version:` in the published apt index.

Missing secrets also leave jobs green (crates.io, npm, Docker Hub, WinGet, Chocolatey, Snap, PPA). For the tap and bucket, a missing app permission gives only a warning. Read the run summary, not the colour.

## wip-packages-battle-5

**P1. Launchpad now delays other channels.**
- **Where:** `3b1a21fc5`, `.github/workflows/ppa.yml:104-108`, called from `release.yml`.
- **What happens:** the Release run stays open up to 170 minutes longer. `site.yml:25` and `vscode-publish.yml:4` start only when it completes, so a slow Launchpad delays apt, dnf, apk and VS Code.
- **Sure:** certain.
- **Repair:** move the wait into its own workflow, started with `gh workflow run`. Or start Site directly after `packages`.

**P2. A missing doctor index blocks its own repair.**
- **Where:** `a2be4f9be`, `site/scripts/doctor.mjs:68`, used in `site.yml:202`.
- **Input:** one bad deployment makes `/doctor/v1/index.json` answer 404.
- **What happens:** every later Site build fails, so CI cannot build the site that would restore it, nor new package repositories.
- **Sure:** certain, but rare.
- **Repair:** add a `workflow_dispatch` input that allows a missing index once. Keep the failure as the default.

**P3. The Launchpad check proves less than the report says.**
- **Where:** `scripts/check-ppa.py:83-86`.
- **What happens:** the report says it waits for publication, but it reads only `buildstate`. A package that is built but not yet published passes.
- **Sure:** certain.
- **Repair:** also query `getPublishedBinaries` for each architecture. Otherwise correct the report.

**P4. Installers do not notice an older rasp on PATH.**
- **Where:** `install.sh:112`, `install.ps1:80`; older than this branch.
- **Input:** on Windows, an older `rasp.exe` from Chocolatey. The installer appends its folder to PATH, so the old one still starts. `install.sh` has the same gap when its folder is already on PATH behind another.
- **Sure:** certain.
- **Repair:** after installing, compare the `rasp` that PATH finds with the new file. Name the older one and how to remove it.

I found no loosened tests, no unpinned action and no printed secret. This branch shares no changed file with the new base.

## wip-faster-and-smaller

**F1. The released Linux programs get a new linker without shown proof.**
- **Where:** `c20525ff4`, `build.rs:282-300`.
- **What happens:** all published Linux files are musl. They now link with Rust's lld and `--icf=all`, very likely instead of the system linker. The report gives release sizes for glibc only and mentions no musl or aarch64 test.
- **Sure:** the gap is certain; an actual fault is unknown. I found no compared function addresses in rasp's own code, but did not read the dependencies.
- **Repair:** run `build.yml` for both musl targets on the merged branch. Then run the gate and start the aarch64 program on real hardware.

**F2. The size claim is too large for users.**
- **Where:** `WORK-REPORT.md`, "binary bytes" -6.5%.
- **What happens:** that build has LTO off and uses glibc. The 7.1 MB of unwind tables were already missing from musl; only folding (2.6% on glibc) is new there.
- **Sure:** certain.
- **Repair:** measure the five release archives before and after. Repeat the instruction counts on the new base, which has 73 more commits.

**F3. Folding can vanish silently.**
- **Where:** `build.rs:293`.
- **What happens:** without `gcc-ld/ld.lld` in the toolchain, the build continues unfolded and says nothing.
- **Sure:** certain.
- **Repair:** print a `cargo:warning`. Let the release build fail in that case.

**F4. Merging needs care.**
- **Where:** `src/rules.rs`, `src/cli.rs:2432`, `crates/rasp-write/Cargo.toml:14`.
- **What happens:** `json_duplicate_keys` returns `Option<Finding>` in the new base, and `as_json` changed here. The new `rasp-diff` pin says `=0.1.10`.
- **Sure:** certain; the compiler or `check-version.sh` reports each.
- **Repair:** keep the base's warning and return `None` on the quick path. Run `bump-version.sh` after merging.

The shortcuts I read (JSON, secrets, nesting, Go, sourcing, merging) keep the same results, and most have comparison tests. I only sampled the Ruby hash-map changes.

## Verdict for 0.2.0

- **wip-packages-battle-5: yes**, after P1 and P2.
- **wip-faster-and-smaller: yes**, after F1 and F4. If F1 cannot be proven before Sunday 06:30, leave out `c20525ff4` and take the rest.
