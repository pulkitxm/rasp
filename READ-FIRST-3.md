# One more task for windows and signals (17:30 Indian time, 12:00 UTC)

Please finish what you have first and push it. Then this, as a commit of its own, for 0.2.0.

**Fault, shown twice with 0.1.10 on macOS:** `rasp daemon serve` uses 70 to 100 % of a core for as long as it lives when the drive that holds the rasp program itself disappears (normal with node_modules on an external drive). When only the project disappears, the daemon ends by itself within 16 seconds; that works.

Repeat it on macOS:
1. `hdiutil create -size 150m -fs APFS -volname raspgone raspgone.dmg`, attach it, copy the rasp program onto it, and beside it a git project with 4,000 small .ts files and a rasp.toml.
2. `RASP_DAEMON_AFTER_MS=0 <the mounted image>/rasp check`, twice; `rasp daemon status` shows it running.
3. `hdiutil detach -force <the mounted image>`, wait 15 seconds, look at the CPU time of the process.

**Likely cause, by reading, not proven:** after a forced unmount no page of the program can be read, so every instruction gives a bus error. The handler that Rust installs for SIGBUS lies in the same file, so it faults as well, and the process never gets on. So no code of rasp can end it; only the system can.

**Ideas:**
- unsafe code is forbidden in rasp and stays forbidden, so giving SIGBUS back to the system with `signal` is out, unless an established crate offers it with a safe function.
- A CPU limit: nix has `setrlimit(RLIMIT_CPU)` as a safe function. The daemon sets the soft limit to what it has used plus a margin and moves it forward at every tick; when it only spins, the system ends it with SIGXCPU. Mind three things: children inherit the limit, so the shadow runs (src/daemon/server.rs, `shadow`) need the old one back; a healthy round in a very large project must not reach it; the hard limit stays as it was.
- If you find something simpler that is proven, take that.

**Proof wanted:** a test for macOS with the disk image as above: the process is gone after at most a minute or two of CPU time. It must fail without the repair. You have no Mac: write the test so that it runs in the macOS job of CI and say in WORK-REPORT.md that it still has to be seen there. The same on Linux with a mounted image or a tmpfs when it can be unmounted there (`umount -l` keeps the file alive, so that is not the same).
