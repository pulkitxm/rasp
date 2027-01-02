# Far folders: two repairs needed by 17:30 Indian time (12:00 UTC)

Your state fd851899f was read by somebody who did not write it. Everything you had on the list is right, thank you. Required now: 1 (a wrong cached: nothing is worse) and 2, each with a test, as commits of their own, pushed at once. Then measure run warm (limit 3 %, aim below 2 %) and plan with scripts/bench.py count. 3 stays as it is and gets a sentence in the docs. The older READ-FIRST files are done.

**Verdict: take it after repair.** Repair 1 is required, and I recommend 2. I only read the code and ran nothing.

**1. Wrong "cached" through a wide alias: `far/mod.rs:745-747` with `:727`. Sure. Must be repaired tonight.**
- **Input:** the shared base has `"@x": ["libs/x/src/index.ts"]` and `"@libs/*": ["libs/*"]`. `apps/a` imports only `@x`, and `libs/x` imports `@libs/y/foo`. Both tsconfigs extend the base.
- **Before:** `apps/a` followed `@libs/` inside `libs/x` and counted all of `libs`.
- **Now:** `libs/x` carries the same set, so `apps/a` skips it. The reader of `libs/x` then drops the target `libs`, because it contains `libs/x`. A change in `libs/y` leaves `apps/a` cached.
- **Repair:** also push a set that `theirs` contains if one of its aliases used in `reached` has a target, or package of that target, that contains `reached` and is far from `self.dir`. Add this input as a test; none covers it.

**2. Absolute paths dropped silently: `once.rs:409-412`, `mod.rs:578-582`. Sure; rare input. Repair tonight if possible.**
- **Input:** the repository is `/home/u/work/app`, and Gradle has `projectDir = file("/home/u/shared/lib")`.
- **Now:** this is no system folder, but it is not below the repository's parent, so it is skipped. `is_found` is already true, so no doubt is raised. Before, it was counted.
- **Repair:** in this last branch, raise a doubt for every way except `Seen`. Keep the silent skip for system and personal folders.

**3. `.vcxproj` never doubts: `mod.rs:612`. Sure, and the new test shows it is intended. Not tonight.**
- **Input:** `$(SharedDir)\lib.vcxproj`, or a broken own project file. This was "not cached"; now it is cached without that folder.
- **Repair:** limit the exception to known React Native properties. Otherwise name it in the release notes.

**Checked, no blocker**
- **System folders:** repositories in `/tmp`, `/private/var/folders`, `/opt`, `/home/user` or the home folder are safe, because `is_apart` needs the base outside that folder. Paths are canonicalized, which covers links and drive letters. A relative path from `/home/u/repo` into `/opt/shared` is no longer counted (rare).
- **`once.rs`:** it lives in memory only. `complete()` clears `hashes`, and the next key calls `forget()`, so changes made by tasks are seen. I did not trace watch mode separately.
- **One manifest, two meanings:** only tsconfigs outside the package are shared, always read as outside. Packages sharing one tsconfig are fine.
- **`baseUrl`, `extends`, `*` in the middle:** `manifests.rs` is unchanged.
- **Loops and locks:** `aliases_of` does not follow aliases, so there is no recursion. `once` does not hold its lock while it computes.

**Work that is still square (not tonight)**
- `used` checks every alias for every folder, but in memory only.
- `members()` still does disk lookups for the whole closure of each package.
- On a cold run, each finished task discards the memory, so all aliases are resolved again. The new test measures only `plan`.

**Project without far folders:** the early return in `follow_aliases` holds. The extra work is resolving each shared alias once per generation.

**Tests**
- The 200-package test allows 40 s and checks only the count, so it may pass without the repair (not measured). The tester's limit is 5 s for 150 packages.
- The cases for the broken project, broken crate and vcxproj should fail on the old state.

**Fallback:** the tester's patch needs `has_star` and `follow_stars`, which `3d7069d2b` lacks, so it will not apply there. Its base matches `d971efdf8` (`wip-all-repairs-of-0-1-11`). It follows all aliases from the package itself, so it avoids finding 1. If repair 1 cannot be tested before the freeze, take `d971efdf8` plus the patch.
