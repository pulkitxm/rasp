# the-daemon-and-the-watcher

Base: origin/settings-with-all-reviews. rasp daemon and rasp watch run for hours on laptops, so they must be right and cost nothing. Another session (windows-and-signals-2) repairs one fault: the daemon that uses a full core when the drive with the rasp program itself disappears. Leave that one to it.

1. Long runs: a daemon and a watcher for three hours each over five public projects of different size, with thousands of changes (editor saves, git checkout of other commits, rebase, npm install, a build that writes 50,000 files, a folder that is moved away and back, a full disk, no more inotify watches). CPU time, memory and open files over time as a table: at rest nearly 0 % CPU, no growth.
2. Every answer that comes from the daemon is compared with the same command without it (RASP_DAEMON=0 or the way the docs name): at least 20,000 comparisons. One difference is a serious fault.
3. Two and more users, projects and versions of rasp at once; a daemon of an older version after an update; a project folder that is deleted, unmounted, replaced by another one at the same path; kill -9 in every phase; a clock that jumps; sleep and wake (SIGSTOP and SIGCONT).
4. rasp watch: no run is missed, no run is started twice without need, the last state always counts.
Repair each fault with a test.

Another reader goes through the code of src/daemon and src/watch since 19:45 (14:15 UTC) and sends its faults as branches. Your part is what needs a running program: points 1 to 4.
