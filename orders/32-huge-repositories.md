# huge-repositories

Base: origin/settings-with-all-reviews. rasp on the largest public repositories that fit on this machine (the Linux kernel, TypeScript, VS Code, Kubernetes, Rust, CPython, Rails, Babylon.js, DefinitelyTyped, and five monorepos with more than 500 packages).

1. fmt --check, lint, check, spell, deadcode, files, grep, plan, and run twice: time, highest memory, exit code, anything that is skipped and whether rasp says so. Against 0.1.10.
2. Panics, hangs, more than 4 GB of memory, work that grows with the square: find the cause with a profile and repair it, with a test that counts work, not seconds.
3. Strange files that only such repositories hold: files of 50 MB in one line, folders 200 deep, 100,000 files in one folder, names that are no UTF-8, links in circles, files without read permission.
4. With 1, 2 and 16 threads the output is byte for byte the same; twenty times each.
