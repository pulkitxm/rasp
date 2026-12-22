import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Performance",
  lead: "On a large project, rasp keeps a small background process, the daemon, that remembers the last answer of `rasp check` and which files it came from. The next run only asks whether anything changed. It starts by itself, answers exactly what a normal run would print and stops when it is no longer used, so there is nothing to set up. `rasp daemon` shows and stops it.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "The first `rasp check` in a project runs in full. When that run took 60 ms or longer, rasp starts a daemon for the project as it exits. The daemon works out the same answer once more in the background and keeps it in memory.",
        "Every later `rasp check` asks the daemon first. The daemon then compares the size, times and inode of every file and folder with what it remembers, on several cores, and replies in one of three ways:",
        {
          list: [
            "Nothing changed: it sends the answer it kept.",
            "Some files were saved: it sends the answer it kept and the names of those files. Your command checks only these files and puts the two together.",
            "Files were added, removed or renamed, an ignore file changed, or `rasp.toml` changed: it says so, your command runs in full, and the daemon prepares a new answer.",
          ],
        },
        "The daemon also watches the project, but only to prepare new answers early. A missed event can make a run slower, never wrong, because each run compares every file again. Right after a file was written its times cannot be trusted yet, so it is checked again until they can: 0.2 seconds, or 2 seconds on a file system that only stores whole seconds. For a minute after its last change the daemon also reads the file and compares its content. That catches programs that keep a file mapped in memory, whose later writes do not always change the times. When files come and go while the daemon works out an answer, it throws that answer away and starts over.",
        "With `--staged`, `--changed` or `--affected`, the daemon tells rasp which of the selected files belong to the check, so rasp does not walk the project for them.",
        { h3: "What uses it" },
        {
          list: [
            "`rasp check`, and plain `rasp`, for the whole project or for folders, with every `--format`.",
            "[Git hooks](/docs/hooks/) and scripts that call `rasp check`.",
            "The [coding agent hooks](/docs/commands/hook/) and the `check` tool of the [MCP server](/docs/commands/mcp/), when they check folders.",
          ],
        },
        "`rasp check --fix`, runs on single files and all other commands, such as `rasp fmt` and `rasp lint`, always do the work themselves.",
        { h3: "When rasp runs in full" },
        {
          list: [
            "The project is not in a git repository, or the repository holds more than 500,000 files and folders that git does not ignore.",
            "The repository is on a network file system, where file times can lag behind, or on `tmpfs`, or another file system is mounted inside it.",
            "It checks a folder that is ignored, such as `rasp check node_modules/shop`.",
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
            "After 30 minutes without a request. It forgets a single answer after 15 minutes in which nobody asked for it.",
            "When the rasp binary is replaced by an update. The new binary never talks to the old daemon and starts its own.",
            "When the project folder is moved or deleted.",
            "With `rasp daemon stop` or `rasp cache clean`.",
          ],
        },
        "The one change it cannot see is a write through such a mapping that the system did not record in the file times and that comes more than a minute after the last recorded one.",
        "Each project, user and rasp binary has its own daemon, and on Linux also each set of groups and mounts, as in a container. It listens on a socket in `~/.cache/rasp/daemon`, in `$XDG_CACHE_HOME/rasp/daemon` when that is set, or in a folder of its own in the temporary directory when that path is too long. rasp uses that folder only while it belongs to you and nobody else can open it. A disk with a running daemon cannot be unmounted until `rasp daemon stop`.",
      ],
    },
    {
      title: "Subcommands",
      blocks: [
        {
          options: [
            {
              flag: "rasp daemon status",
              text: "Print whether a daemon runs for this project, how many files it watches and how many runs it answered. Exits `0` when it runs and `1` when it does not.",
            },
            {
              flag: "rasp daemon status --json",
              text: "Print the same as JSON, with `running` and a `daemon` object that is `null` when none runs.",
            },
            {
              flag: "rasp daemon stop",
              text: "Stop the daemon of this project and wait until it has ended. Exits `0`, also when none was running, and `1` when it is still busy after 5 seconds; it then ends soon. The next slow run starts a new one.",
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
              "How long a command waits for the daemon before it runs in full. The default is `250`.",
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
