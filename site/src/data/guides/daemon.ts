import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Performance",
  lead: "`rasp daemon` shows and stops the daemon of rasp, a small background process. On a large project it remembers the last answer of `rasp check`, so the next check only looks at what changed. It starts by itself, prints exactly what a run without it prints, and ends when nobody uses it. There is nothing to set up.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "The first `rasp check` in a project runs in full. When it took 60 ms or longer, rasp starts a daemon for the project as it exits. The daemon works out the same answer again in the background and keeps it in memory.",
        "Every later `rasp check` asks the daemon first. The daemon compares the size, the times and the inode of every file and folder with what it remembers, and replies in one of three ways:",
        {
          table: {
            head: ["What changed", "What happens"],
            rows: [
              ["Nothing", "You get the answer that the daemon kept."],
              [
                "Some files were saved",
                "Your command checks only these files and puts the result together with the answer that was kept.",
              ],
              [
                "Files were added, removed or renamed, or an ignore file or `rasp.toml` changed",
                "Your command runs in full, and the daemon prepares a new answer.",
              ],
            ],
          },
        },
        "The daemon also watches the project, but only to prepare new answers early. A missed event can make a run slower, never wrong, because each run compares every file again.",
        { h3: "What uses it" },
        {
          list: [
            "`rasp check`, and plain `rasp`, for the whole project, with every `--format`.",
            "[Git hooks](/docs/hooks/) and scripts that call `rasp check` this way.",
            "The `check` tool of the [MCP server](/docs/commands/mcp/), when it checks the whole project.",
          ],
        },
        "`rasp check` with paths, `--staged`, `--changed` or `--affected` reads only the folders it needs, which is faster than comparing the whole project. These runs, `rasp check --fix` and all other commands, such as `rasp fmt` and `rasp lint`, always do the work themselves.",
        "The daemon runs on macOS and Linux. On Windows every command runs in full.",
        { h3: "When it stops" },
        {
          list: [
            "After 30 minutes without a request.",
            "When an update replaces the rasp binary. The new binary starts its own daemon.",
            "When the project folder or its `.git` is moved or deleted.",
            "With `rasp daemon stop` or `rasp cache clean`.",
          ],
        },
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
      title: "When rasp runs in full",
      blocks: [
        "`rasp daemon status` names the reason when a daemon runs and a command did not use it. In these cases rasp works without the daemon, and the output is the same:",
        {
          table: {
            head: ["Where", "Reason"],
            rows: [
              [
                "The command",
                "`--config` names a file with other settings than the project has on its own.",
              ],
              [
                "The command",
                "The full run prints a warning, for example about a file it cannot read.",
              ],
              [
                "The command",
                "More than 8 different commands take turns, such as checks with 9 different sets of `--rule`. The daemon keeps the answers used last.",
              ],
              [
                "The command",
                "`CI` or `GITHUB_ACTIONS` is set, and `RASP_DAEMON_AFTER_MS` is not.",
              ],
              [
                "The project",
                "It is not in a git repository, or the repository ignores its folder, as with one in `node_modules`.",
              ],
              [
                "The project",
                "The repository holds more than 500,000 files and folders that git does not ignore.",
              ],
              [
                "The project",
                "A folder below the project has a `rasp.toml` of its own.",
              ],
              [
                "The project",
                "The repository is your home folder, has a folder that rasp cannot read, or is a git worktree that is linked with a relative path.",
              ],
              [
                "The project",
                "The check covers a file whose name is not valid UTF-8.",
              ],
              [
                "The changes",
                "More than 1,000 of the checked files changed at once, for example after a switch to another branch. The daemon then prepares a new answer.",
              ],
              [
                "The answer",
                "It takes more than 4 MB, because the check finds so many problems. A run in full is as fast then. The daemon tries again after 5 minutes.",
              ],
              [
                "The answer",
                "The daemon does not send it within a quarter of a second.",
              ],
              [
                "The system",
                "The repository is not on ext4, XFS, Btrfs, ZFS, F2FS, bcachefs, overlayfs, APFS or HFS+, or another file system is mounted inside it. On network file systems, for example, file times can lag behind.",
              ],
              [
                "The system",
                "rasp runs in a sandbox that sets `no_new_privs`, as many tools for coding agents do on Linux. The daemon could see files that the sandbox hides.",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "Good to know",
      blocks: [
        {
          list: [
            "Each project, user and rasp binary has its own daemon, and on Linux also each set of groups, privileges and mounts, as in a container. At most four run for one project.",
            "The daemon listens on a socket in `~/.cache/rasp/daemon`, in `$XDG_CACHE_HOME/rasp/daemon` when that is set, or in a folder of its own in the temporary directory when that path is too long or not private. rasp uses the folder only while it belongs to you and nobody else can open it.",
            "A disk with a running daemon cannot be unmounted until `rasp daemon stop`.",
            "On Linux a running program cannot be overwritten in place. To update rasp by hand, put the new file next to the old one and rename it, as `cargo install` and package managers do, or run `rasp daemon stop` first.",
            "On macOS, rasp cannot tell that it runs in a sandbox. When a sandbox hides files of the project but lets rasp open unix sockets, set `RASP_NO_DAEMON=1` in it.",
            "The daemon reads only these variables of your environment: `HOME`, `PATH`, `TMPDIR`, `XDG_CACHE_HOME`, `RAYON_NUM_THREADS` and those of the rasp cache and the daemon.",
            "The times of a file that was written a moment ago cannot be trusted yet, so the daemon checks it again until they can: for 0.2 seconds, or 2 seconds on a file system that stores only whole seconds. For a minute after a change it also compares the content, because a program that keeps a file mapped in memory does not always change its times.",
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
