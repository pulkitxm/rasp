import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Performance",
  lead: "On a large project, rasp keeps a small background process, the daemon, that remembers the last answer of `rasp check` and which files it came from. The next run only asks whether anything changed. It starts by itself, answers exactly what a normal run would print and stops when it is no longer used, so there is nothing to set up. `rasp daemon` shows and stops it.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "The first `rasp check` in a project runs in full. When that run took 60 ms or longer, rasp starts a daemon for the project as it exits. The daemon works out the same answer once more in the background, comparing the content of every file with the result cache, and keeps it in memory.",
        "Every later `rasp check` asks the daemon first. The daemon then compares the size, times and inode of every file and folder with what it remembers, on several cores, and replies in one of three ways:",
        {
          list: [
            "Nothing changed: it sends the answer it kept.",
            "Some files were saved: it sends the answer it kept and the names of those files. Your command checks only these files and puts the two together.",
            "Files were added, removed or renamed, an ignore file changed, or `rasp.toml` changed: it says so, your command runs in full, and the daemon prepares a new answer.",
          ],
        },
        "The daemon also watches the project, but only to prepare new answers early. A missed event can make a run slower, never wrong, because each run compares every file again. Right after a file was written its times cannot be trusted yet, so it is checked again until they can: 0.2 seconds, or 2 seconds on a file system that only stores whole seconds. For a minute after its last change the daemon also reads the file and compares its content. That catches programs that keep a file mapped in memory, whose later writes do not always change the times. A write of this kind is only missed when the system recorded no change of the file for more than a minute before it. When files come and go while the daemon works out an answer, it throws that answer away and starts over.",
        "Some folders are checked or skipped for what is in them: a `build` folder that git tracks, a `vendor` folder that is a Java package, a virtual environment. The daemon decides about each of them again in every run, with the same code as a full run.",
        { h3: "What uses it" },
        {
          list: [
            "`rasp check`, and plain `rasp`, for the whole project, with every `--format`.",
            "[Git hooks](/docs/hooks/) and scripts that call `rasp check` this way.",
            "The `check` tool of the [MCP server](/docs/commands/mcp/), when it checks the whole project.",
          ],
        },
        "`rasp check` with paths, `--staged`, `--changed` or `--affected` reads only the folders it needs, which is faster than comparing the whole project. These runs, `rasp check --fix` and all other commands, such as `rasp fmt` and `rasp lint`, always do the work themselves.",
        { h3: "When rasp runs in full" },
        {
          list: [
            "The project is not in a git repository, or the repository holds more than 500,000 files and folders that git does not ignore.",
            "The repository is not on ext4, XFS, Btrfs, ZFS, F2FS, bcachefs, overlayfs, APFS or HFS+. On others, such as network file systems, file times can lag behind. Or another file system is mounted inside it.",
            "More than 1,000 of the checked files changed at once, for example after a switch to another branch. The daemon then prepares a new answer.",
            "A folder below the project has a `rasp.toml` of its own.",
            "The check finds so many problems that the answer takes more than 4 MB. A run in full is as fast then, so the daemon does not keep it and tries again after 5 minutes.",
            "More than 8 different commands take turns, such as checks with 9 different sets of `--rule`. The daemon keeps the answers used last.",
            "The repository is a git worktree that is linked with a relative path, or the check covers a file whose name is not valid UTF-8.",
            "rasp runs in a sandbox that sets `no_new_privs`, as many tools for coding agents do on Linux. The daemon could see files that the sandbox hides.",
            "The project is in a folder that the repository ignores, such as one in `node_modules`.",
            "The repository is your home folder, or it has a folder that rasp cannot read.",
            "The full run prints a warning, for example about a file it cannot read, or has more than 32 MB of findings.",
            "`--config` names a file with other settings than the project has on its own.",
            "The daemon does not answer within a quarter of a second.",
            "`CI` or `GITHUB_ACTIONS` is set. rasp then starts no daemon, unless `RASP_DAEMON_AFTER_MS` is set.",
          ],
        },
        "The daemon runs on macOS and Linux. On Windows every command runs in full.",
        { h3: "When it stops" },
        {
          list: [
            "After 30 minutes without a request. It forgets an answer that nobody asked for in 15 minutes when the next change comes.",
            "When the rasp binary is replaced by an update. The new binary never talks to the old daemon and starts its own. On Linux a running program cannot be overwritten in place, so put the new file next to it and rename it, as `cargo install` and package managers do, or run `rasp daemon stop` first.",
            "When the project folder or its `.git` is moved or deleted.",
            "With `rasp daemon stop` or `rasp cache clean`.",
          ],
        },
        "Each project, user and rasp binary has its own daemon, and on Linux also each set of groups, privileges and mounts, as in a container. At most four run for one project. It gets only a few variables of your environment: `HOME`, `PATH`, `TMPDIR`, `XDG_CACHE_HOME`, `RAYON_NUM_THREADS` and those of the rasp cache and the daemon. On macOS, rasp cannot tell that it runs in a sandbox. When a sandbox hides files of the project but lets rasp open unix sockets, set `RASP_NO_DAEMON=1` in it.",
        "The daemon listens on a socket in `~/.cache/rasp/daemon`, in `$XDG_CACHE_HOME/rasp/daemon` when that is set, or in a folder of its own in the temporary directory when that path is too long or not private. rasp uses that folder only while it belongs to you and nobody else can open it. A disk with a running daemon cannot be unmounted until `rasp daemon stop`.",
      ],
    },
    {
      title: "Subcommands",
      blocks: [
        {
          options: [
            {
              flag: "rasp daemon status",
              text: "Print whether a daemon runs for this project, how many files it watches, how many runs it answered and why some commands run in full. Exits `0` when it runs and `1` when it does not. Only a daemon that this command would use counts, so it says `not running` in a sandbox that sets `no_new_privs`.",
            },
            {
              flag: "rasp daemon status --json",
              text: "Print the same as JSON, with `running` and a `daemon` object that is `null` when none runs.",
            },
            {
              flag: "rasp daemon stop",
              text: "Stop every daemon of this project and wait until they have ended. Exits `0`, also when none was running, and `1` when one is still busy after 5 seconds; it then ends soon. The next slow run starts a new one.",
            },
          ],
        },
        {
          code: "$ rasp daemon status\nrunning for /work/shop, pid 47063\n50,000 files watched, 1 answer kept, 12 served from memory, 1 run in full\nAsked the daemon in 1ms",
        },
      ],
    },
    {
      title: "Turning it off",
      blocks: [
        "For everyone who works on the project, in `rasp.toml`:",
        { code: "[daemon]\nenabled = false" },
        "Or with environment variables:",
        {
          defs: [
            [
              "`RASP_NO_DAEMON=1`",
              "Do not ask a daemon and do not start one. The command runs in full.",
            ],
            [
              "`RASP_NO_CACHE=1`",
              "Turn off the result cache, and the daemon with it.",
            ],
            [
              "`RASP_DAEMON_AFTER_MS`",
              "Start a daemon after a full run that took at least this many milliseconds, also in CI. The default is `60`.",
            ],
            [
              "`RASP_DAEMON_WAIT_MS`",
              "How long a command waits for the daemon before it runs in full. The default is `250`. When comparing the files takes longer than that, `rasp daemon status` says so.",
            ],
            [
              "`RASP_DAEMON_IDLE_SECS`",
              "How long a daemon stays without a request. The default is `1800`. A daemon keeps the value it was started with.",
            ],
          ],
        },
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp daemon status",
              text: "See whether your runs are answered from memory.",
            },
            {
              command: "RASP_NO_DAEMON=1 rasp check",
              text: "Run one check in full, for example to compare the two.",
            },
            {
              command: "rasp daemon status --json | jq .daemon.served",
              text: "Count the runs the daemon answered.",
            },
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/performance/", label: "Performance" },
    { href: "/docs/commands/check/", label: "rasp check" },
    { href: "/docs/commands/cache/", label: "rasp cache" },
    { href: "/docs/hooks/", label: "Git hooks" },
  ],
};

export default guide;
