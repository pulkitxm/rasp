# KRN: C as fast as clang-format, every file of the kernel, and never silent when nothing was checked

Base: origin/train-68 at 0b0a212 at the start; that branch then disappeared, so the commits sit on origin/main 9266c92, whose src is the same.

Kernel: torvalds/linux at a79543c10b2022bbe6bc557a4c2f945f3b959e9e, only fs, kernel, mm, net and drivers/net: 11,164 C files, 2,216 of them in fs. clang-format is 23.1.8 with the .clang-format of that commit.

## Point 1: every file of the kernel

| Compared with | Same bytes | Different | Refused by rasp |
| --- | --- | --- | --- |
| one run of rasp against one run of clang-format | 11,157 | 7 | 0 |
| `rasp fmt` against one run of clang-format | 11,079 | 29 | 56 |

This work changes no byte of the output, so the numbers were the same before. clang-format refuses none of the files.

### The 56 files that "could not be formatted"

22 of them are in fs, and they are the 22 of the task. The reason is always the same: the file uses `__LINE__`, directly or in a macro, and the layout would move that use to another line. The code would then compile to something else, so rasp leaves the file as it is. Example:

```c
int a;



int b = __LINE__;
```

clang-format makes two lines fewer of it and `b` becomes another number. The rule is written in crates/rasp-cfamily/PARITY.md ("Line numbers.") and the test `a_file_that_reads_its_line_numbers_keeps_them` demands it. Decision: the rule stays, since it is the promise that a layout never changes the code. Somebody who wants these files formatted has to decide that this promise ends at `__LINE__`; that is a choice for the owner.

- drivers/net/arcnet/arcnet.c: __LINE__ in line 581 became 584
- drivers/net/arcnet/com20020.c: __LINE__ in line 288 became 289
- drivers/net/dsa/mt7530.c: __LINE__ in line 223 became 214
- drivers/net/ethernet/amd/pcnet32.c: __LINE__ in line 1015 became 1020
- drivers/net/ethernet/freescale/ucc_geth.c: __LINE__ in line 2920 became 2836
- drivers/net/ethernet/hisilicon/hns/hnae.h: __LINE__ in line 582 became 576
- drivers/net/ethernet/ibm/ibmvnic.c: __LINE__ in line 6442 became 6462
- drivers/net/ethernet/mellanox/mlx4/resource_tracker.c: __LINE__ in line 1348 became 1399
- drivers/net/ethernet/mellanox/mlx5/core/en/rss.c: __LINE__ in line 142 became 141
- drivers/net/ethernet/mellanox/mlx5/core/mlx5_core.h: __LINE__ in line 195 became 184
- drivers/net/ethernet/microchip/sparx5/sparx5_sdlb.c: __LINE__ in line 283 became 280
- drivers/net/ethernet/microchip/sparx5/sparx5_tc_flower.c: __LINE__ in line 391 became 389
- drivers/net/ethernet/microchip/sparx5/sparx5_vcap_impl.c: __LINE__ in line 829 became 819
- drivers/net/ethernet/microchip/vcap/vcap_api.c: __LINE__ in line 649 became 640
- drivers/net/ethernet/microchip/vcap/vcap_api_debugfs.c: __LINE__ in line 186 became 183
- drivers/net/ethernet/microchip/vcap/vcap_api_debugfs_kunit.c: __LINE__ in line 268 became 267
- drivers/net/ethernet/microchip/vcap/vcap_api_kunit.c: __LINE__ in line 65 became 68
- drivers/net/ethernet/qlogic/qlcnic/qlcnic_83xx_hw.c: __LINE__ in line 2825 became 2818
- drivers/net/ethernet/qlogic/qlcnic/qlcnic_sysfs.c: __LINE__ in line 1138 became 1136
- drivers/net/ethernet/realtek/8139too.c: __LINE__ in line 718 became 734
- drivers/net/ethernet/smsc/smc91x.c: __LINE__ in line 327 became 330
- drivers/net/ethernet/via/via-rhine.c: __LINE__ in line 712 became 791
- drivers/net/ieee802154/adf7242.c: __LINE__ in line 379 became 394
- drivers/net/usb/hso.c: __LINE__ in line 683 became 664
- drivers/net/wireless/ath/ath5k/debug.h: __LINE__ in line 143 became 140
- drivers/net/wireless/intel/ipw2x00/ipw2100.c: __LINE__ in line 1179 became 1172
- drivers/net/wireless/intel/ipw2x00/ipw2200.c: __LINE__ in line 303 became 300
- drivers/net/wireless/intel/iwlwifi/iwl-phy-db.c: __LINE__ in line 212 became 210
- drivers/net/wireless/microchip/wilc1000/sdio.c: __LINE__ in line 876 became 872
- drivers/net/wireless/microchip/wilc1000/spi.c: __LINE__ in line 1212 became 1205
- fs/btrfs/tree-log.c: __LINE__ in line 488 became 496
- fs/ext4/block_validity-test.c: __LINE__ in line 1418 became 1400
- fs/ext4/dir-test.c: __LINE__ in line 495 became 497
- fs/ext4/dir.c: __LINE__ in line 545 became 552
- fs/ext4/extents.c: __LINE__ of the call in line 657 ended in line 659 and now in 658
- fs/ext4/ialloc.c: __LINE__ in line 259 became 265
- fs/ext4/inline.c: __LINE__ in line 121 became 120
- fs/ext4/inode-test.c: __LINE__ in line 1672 became 1663
- fs/ext4/inode.c: __LINE__ in line 880 became 886
- fs/ext4/mballoc.c: __LINE__ in line 2015 became 2037
- fs/ext4/namei.c: __LINE__ in line 291 became 292
- fs/ext4/xattr.c: __LINE__ in line 620 became 619
- fs/f2fs/f2fs.h: __LINE__ in line 2837 became 2877
- fs/lockd/svcsubs.c: __LINE__ in line 266 became 264
- fs/ocfs2/dlmglue.c: __LINE__ in line 2192 became 2186
- fs/orangefs/dcache.c: __LINE__ in line 41 became 39
- fs/orangefs/file.c: __LINE__ in line 519 became 500
- fs/orangefs/namei.c: __LINE__ in line 133 became 115
- fs/smb/client/smbdirect.c: __LINE__ in line 217 became 212
- fs/xfs/libxfs/xfs_dir2_data.c: __LINE__ in line 306 became 294
- fs/xfs/libxfs/xfs_dir2_leaf.c: __LINE__ in line 131 became 122
- fs/xfs/libxfs/xfs_dir2_node.c: __LINE__ in line 91 became 86
- kernel/locking/spinlock_rt.c: __LINE__ in line 48 became 47
- kernel/params.c: __LINE__ in line 972 became 958
- net/dsa/tag_ar9331.c: __LINE__ in line 64 became 63
- net/hsr/hsr_forward.c: __LINE__ in line 213 became 216

### The 29 files that differ

23 of them differ only because rasp formats until nothing changes and clang-format runs once. When clang-format is run again and again on its own result it comes to the text of rasp: in 19 files it is there and stays there after at most 3 runs, in net/core/dev.c after 39. skge.h, sky2.h and defxx.h still change after 40 runs of clang-format; the text of rasp is one of the texts on that way. Example, first and second run of clang-format on fs/hpfs/super.c:

```c
		    le32_to_cpu(superblock->magic) != SB_MAGIC ||
	    le32_to_cpu(superblock->magic) != SB_MAGIC ||
```

- drivers/net/amt.c
- drivers/net/ethernet/broadcom/bnge/bnge_filter.c
- drivers/net/ethernet/broadcom/bnx2x/bnx2x_stats.c
- drivers/net/ethernet/broadcom/bnxt/bnxt.c
- drivers/net/ethernet/marvell/skge.h
- drivers/net/ethernet/marvell/sky2.h
- drivers/net/ethernet/sfc/mcdi_filters.c
- drivers/net/fddi/defxx.h
- drivers/net/fddi/defxx.c
- drivers/net/wireless/ath/ath9k/hif_usb.h
- drivers/net/wireless/realtek/rtlwifi/rtl8188ee/pwrseq.h
- drivers/net/wireless/realtek/rtlwifi/rtl8723ae/pwrseq.h
- drivers/net/wireless/realtek/rtlwifi/rtl8723be/pwrseq.h
- drivers/net/wireless/realtek/rtlwifi/rtl8821ae/pwrseq.h
- fs/hpfs/super.c
- fs/nfs/nfs4xdr.c
- fs/nfsd/nfs4proc.c
- kernel/bpf/core.c
- kernel/rcu/srcutree.c
- kernel/trace/trace_probe.h
- net/mac80211/trace.h
- net/core/dev.c
- net/sctp/sm_statetable.c

6 differ because of rules of rasp that PARITY.md documents. The cause was read from the difference and from PARITY.md, not traced in the code:

- Arguments of a macro that turns them into text or passes them on that way keep their form, as a changed space could change the text: drivers/net/wireless/intel/iwlwifi/mld/mlo.c, kernel/sched/ext/ext.c, mm/kasan/kasan_test_c.c. Example: `#define REASON_CASE(x) case IWL_MLD_EMLSR_BLOCKED_##x: return #x;` stays on its line.
- `sub## _ ##name` is not joined to `sub##_##name`: drivers/net/wireless/ti/wl1251/debugfs.c, drivers/net/wireless/ti/wlcore/debugfs.h.
- `"SQUASHFS: "s` in a header keeps its form, as it is one token in C++11: fs/squashfs/squashfs.h.

## Point 3: nothing was checked

`rasp fmt`, `lint`, `check` and `spell` now say `no file was checked: left out by .prettierignore` (or the file it was), and the JSON report has `noFileChecked` with the `message` and the files in `leftOutBy`. The exit code is as before. Formats made for machines get the line on stderr.

tests/nothing_checked.rs is the table: every command with .gitignore, .prettierignore, .raspignore, excludes of rasp.toml and files given by name, 10 tests.

Faults found and fixed: `fmt` said nothing at all; `check`, `lint` and `spell` never named the file; `lint` said "no problems, Linted 1 file" when `.eslintignore` or `ignorePatterns` left the only file out; patterns of `.raspignore` such as `*.py` did not hold for Python when the folder was named.

Left as it is: the MCP tool `check` already reports files_checked and left_out; `spell` with `extend-exclude` of typos says "turned off in the config" without naming the file. Not checked: whether lint formats that go to ruff alone always carry the line.

## Point 2: speed

Processor time (user and system) of `rasp fmt --check` on fs with an empty cache, five runs each in turn, clang-format with the same files, in seconds:

| | Runs | Mean | Peak memory |
| --- | --- | --- | --- |
| rasp before, 4 cores | 33.36 34.57 35.16 35.64 35.89 | 34.92 | 540 to 633 MB |
| rasp now, 4 cores | 17.86 18.16 18.38 18.75 19.64 | 18.56 | 435 to 470 MB |
| clang-format, 4 processes of 32 files | 16.16 18.03 18.44 19.45 21.14 | 18.64 | 183 MB each |
| rasp now, 1 core | 14.86 15.23 15.32 15.83 16.45 | 15.54 | 272 to 278 MB |
| clang-format, 1 process, 1 core | 15.38 15.53 15.56 15.71 16.20 | 15.68 | 184 MB |

The means are just below those of clang-format, but the lead is smaller than the scatter of this shared machine, so read it as "as fast as", not "faster". rasp on 4 cores (18.56) is above one process of clang-format on one core (15.68). Two earlier rounds of five, before the last change to the layout of the memory, did not reach the goal: 18.15 against 16.96 on 4 cores in the second.

rasp was built with LTO off and one codegen unit for rasp-cfamily, because the release build with fat LTO did not get through in this container (probably memory). The released binary was not timed.

Instructions, callgrind: `rasp fmt --check` on 38 files of fs 2,161M, clang-format on the same files 2,821M. Misses of a 2 MB cache on these files, simulated, formatter alone: 18.2M before the last change, 13.8M after, clang-format 12.2M.

What each change gave, formatter alone on 37 files, in million instructions, 2,350 at the start:

- each style file read once: 1,990
- chains of operators, then plain lines, without the search for breaks: 1,903, then 1,799
- tokens compared in step before the full check: 1,701
- widths, plain gaps, ternaries, equal lines: 1,651, then 1,603
- memory of the search and of the lines used again: 1,547

Then, on the whole command:

- a file that has settled is not formatted a further time: the command ran the formatter three times where two are enough. The crate now tells whether its text comes back unchanged. This was compared on all three sets: right in all 24,057 cases where it was claimed; the 8 other files still get the extra run. Command on 39 files: 2,974M to 2,209M.
- one thread is kept between files, and is replaced after a crash, deep code or a file above 1 MB: about 5% of the time
- changed lines are hashed once (src/fmt/mod.rs, used by every formatter)
- the fields of a token that are read together lie together, the list of changes is smaller and is walked less often: about 5% of the time

What is left is flat: the largest function has about 10% of the instructions. Tried and dropped: one block of memory for all tokens of a file (no gain).

## Checks

- Output against the base formatter: the same for 11,164 kernel files and 5,700 and 14,879 files of the C and C++ projects of eval/repos.toml, with the final formatter code.
- `cargo test --workspace --no-fail-fast` on the final code: 753 test binaries ran, 19 had failures, see below.
- New tests 30 of 30 on busy cores: nothing_checked, layouts, settling, the new test in cfamily_files, the unit tests of `same` and `helper`.
- `scripts/bench.py count` set up as in CI, on ea8c90c: every command within 0.2%, `fmt cold` -1.1%, except `lint warm` +1.3% in the first run. Three repeats gave +1.3%, -0.0% and -0.0%: both binaries jump between 57.52M and 58.28M.

### Tests that failed at some time

- 14 binaries needed tools that were missing or had another version (13 deadcode and oxlint, and ruff_parity). With the versions of .github/actions/parity-tools from npm, PyPI and crates.io all pass, except `help` and `help_short` of oxlint_parity: the npm build of oxlint prints `Usage: <bin>`, the binary that CI uses was not tried.
- fmt_js_unformatted: 1 failure against another prettier, passes with 3.10.3.
- grep_parity: 2 of 9 still fail with ripgrep 16.0.0 built without PCRE2 (`--pcre2-version`, `-P`). A build with PCRE2 was not finished.
- atomic_writes, audit_fix: failed only because the runner had SIGXFSZ or SIGINT ignored; atomic_writes passes with default signals, audit_fix passed in the full run.
- hostile_trees (1) and foreign_group (2): "Permission denied" when they start rasp as another user, as the build folder was below a folder closed to others. That is the likely cause; they were not run again from an open folder.
- A test of mine in nothing_checked and two in rasp-cfamily (layouts, helper) had wrong expectations at first and were corrected.

## Unfinished

The work was ended early on request. Not done:

- `cargo clippy --all-targets` passed on ea8c90c, not run again on the last change to the formatter (85b09c5). `cargo fmt` was run on it.
- `scripts/bench.py count` was not repeated on 85b09c5, which changes only rasp-cfamily.
- `cargo check --all-targets --target x86_64-pc-windows-msvc` stopped in the build script of `psm`, as there is no C compiler for that target here. scripts/clippy-elsewhere.py, which CI uses for this, was not run, so nothing is known about Windows and macOS.
- tests/honest_files.rs and the other tests that take a permission away were not run as a user that is not root.
- hostile_trees, foreign_group and grep_parity with PCRE2, as said above.

The last line is therefore not the usual mark that the work is ready.

NOT READY, checks open: 16ffa7fbdd9e8705a485e5e507c77ed6f3da0e89
