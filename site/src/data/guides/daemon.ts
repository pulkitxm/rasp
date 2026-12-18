import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Performance",
  lead: "`rasp daemon` keeps a warm rasp process running for one project. While it runs, `rasp check` and `rasp spell` hand their work to it instead of starting from scratch, and it rechecks files in the background as you save them. Start it when you run rasp many times an hour, from git hooks, an editor or a coding agent.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "`rasp daemon start` launches `rasp daemon serve` in the background for the project you are in. The project is the same root rasp uses for config: the nearest directory with a `.git` folder or a `rasp.toml` with `root = true`, walking up from where you run the command. A lock file held for the daemon's whole life makes sure there is at most one daemon per project, even when several `rasp daemon start` commands race.",
        "The daemon listens on a local socket that only your user can use. On macOS and Linux it is a file named `daemon.sock` in the project's folder of the [result cache](/docs/performance/#the-result-cache). If that path would be longer than 100 characters, the socket goes in the system temp folder instead, and clients only connect to a socket that your user owns. On Windows it is a named pipe whose name is a hash of your cache folder, and its access list lets only the user who started it connect.",
        "When you run `rasp check` or `rasp spell`, rasp first checks that a daemon holds the lock and answers within two seconds. If so, the run is sent to it with its paths, `--fix`, `--rule` and `--config` settings, and the daemon answers with the findings. Your terminal prints them exactly as a local run would, and the exit code is the same. The command runs locally instead when no daemon is running, the daemon does not answer in time (except for `--fix`, see below), it belongs to another rasp binary, or the run belongs to another project root, such as a nested package with its own `rasp.toml`. A daemon never changes what you see, only how fast you see it.",
        "The daemon serves each connection on its own thread, so a client that connects and never sends anything cannot block other runs. It gives up on a request that is not sent within ten seconds.",
        "The daemon keeps the result cache in memory, so it skips the disk read that a fresh process pays on every run. It also watches the project's directories for changes. Every quarter of a second it rechecks the files that changed since the last run, skipping the ones a full run would skip, such as gitignored folders like `node_modules` or `dist`, using the settings of the last request it served and never applying fixes, so the next `rasp check` finds them already done. It writes the cache to disk every five seconds and when it stops.",
        { h3: "When it stops" },
        {
          list: [
            "`rasp daemon stop`, which saves the cache first.",
            "`rasp cache clean`, which stops this project's daemon before it deletes anything, and `rasp cache clean --all`, which stops every project's daemon. Nothing is written back afterwards.",
            "When its lock file, its socket or the project folder is deleted by anything else. It then exits without saving.",
            "After 30 minutes without a `rasp check` or `rasp spell` run. It saves the cache first.",
          ],
        },
        { h3: "Who uses it" },
        {
          list: [
            "`rasp check` and `rasp spell`, from your shell or from any script.",
            "[Git hooks](/docs/hooks/) whose commands call `rasp check` or `rasp spell`.",
            "The [coding agent hooks](/docs/commands/hook/) and the [MCP server](/docs/commands/mcp/) `check` tool, which check files through the same path.",
          ],
        },
        "`rasp fmt`, `rasp lint`, `rasp run` and the other commands always run in their own process. `rasp fmt` still benefits from the on-disk result cache.",
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "On a large repository where you run `rasp check` or `rasp spell` many times a session.",
            "When a coding agent checks every file it edits, so each hook call returns quickly.",
            "When pre-commit hooks run rasp and you commit often.",
          ],
        },
        "Do not start it in CI. A CI job runs rasp a few times and exits, so a background process only adds work. Set `RASP_NO_DAEMON=1` there if a daemon might be started by a setup script.",
      ],
    },
    {
      title: "Subcommands",
      blocks: [
        {
          options: [
            { flag: "rasp daemon start", text: "Start the daemon for this project in the background and wait up to ten seconds for it to answer. If one is already running from the same rasp binary, it says so and exits `0`. If one is running from a different binary, for example after an upgrade, it stops that one and starts a new one. If the new daemon exits with an error before it answers, `start` fails at once and prints the end of the daemon's log." },
            { flag: "rasp daemon stop", text: "Ask the daemon for this project to stop and wait up to five seconds for it to exit. It saves the cache first. Prints `no daemon running` and still exits `0` when there is nothing to stop." },
            { flag: "rasp daemon status", text: "Print whether the daemon for this project is running, with its process id, uptime, the number of requests it has served and whether file watching is on. Exits `0` when it is running and `1` when it is not, so scripts can test it." },
            { flag: "rasp daemon status --json", text: "Print the same as JSON with `running`, a `daemon` object (or `null` when it is not running), and the `socket` and `log` paths." },
          ],
        },
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "The daemon has no `rasp.toml` table. It reads the project's `rasp.toml` on every request, so config changes apply on the next run without a restart. These environment variables control it:",
        {
          defs: [
            ["`RASP_NO_DAEMON=1`", "Never send runs to a daemon, even when one is running. The command runs locally."],
            ["`RASP_NO_CACHE=1`", "Turn off the result cache. This also stops runs from going to the daemon."],
            ["`RASP_CACHE_DIR`", "Move the result cache, and with it the daemon's lock, log and socket."],
            ["`RASP_DAEMON_TIMEOUT_MS`", "How long a client waits for the daemon's answer before it runs locally, or for `--fix`, exits `2`. The default is 120000, two minutes. The first check that the daemon is alive always waits at most two seconds."],
            ["`RASP_DAEMON_IDLE_SECS`", "How long the daemon waits without a run before it exits. The default is 1800, 30 minutes. Set it on `rasp daemon start`."],
          ],
        },
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "Starting, checking and stopping a daemon looks like this:",
        { code: "$ rasp daemon start\ndaemon started, pid 47063\n$ rasp daemon status\nrunning, pid 47063, up 0s, 0 requests, watching on\n$ rasp check -q\n✓ no problems\nChecked 301 files in 18ms\n$ rasp daemon status\nrunning, pid 47063, up 0s, 1 requests, watching on\n$ rasp daemon stop\ndaemon stopped\n$ rasp daemon status\nnot running" },
        "`rasp daemon status --json` while it runs:",
        { code: '{\n  "running": true,\n  "daemon": {\n    "pid": 47063,\n    "root": "/work/shop",\n    "build": "8a637fe1a372fa50107f9f26516e5fbe",\n    "uptime_secs": 0,\n    "requests": 2,\n    "watching": true\n  },\n  "socket": "/home/you/.cache/rasp/results/a11c237b94b741d1/daemon.sock",\n  "log": "/home/you/.cache/rasp/results/a11c237b94b741d1/daemon.log"\n}' },
        "When the running daemon came from another rasp binary, the status line ends with `built from another rasp binary so clients run locally`. Run `rasp daemon start` to replace it.",
        {
          table: {
            head: ["Command", "Exit code"],
            rows: [
              ["`rasp daemon start`", "`0` when a daemon is running at the end, `2` when the daemon failed or did not answer within ten seconds."],
              ["`rasp daemon stop`", "`0`, whether or not a daemon was running."],
              ["`rasp daemon status`", "`0` when running, `1` when not."],
            ],
          },
        },
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            { command: "rasp daemon start", text: "Start a daemon for the project you are in." },
            { command: "rasp daemon status >/dev/null || rasp daemon start", text: "Start one only if it is not already running, for a shell profile or an editor task." },
            { command: "RASP_NO_DAEMON=1 rasp check", text: "Run one check in this process, for example to compare timings or rule out the daemon while debugging." },
            { command: "rasp daemon status --json | jq .daemon.requests", text: "See how many runs the daemon has served." },
            { command: "RASP_DAEMON_IDLE_SECS=7200 rasp daemon start", text: "Keep the daemon for two hours without runs instead of 30 minutes." },
          ],
        },
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          list: [
            "The daemon writes its errors to `daemon.log` next to its lock file. `rasp daemon status --json` prints the path.",
            "It does not survive a reboot or a logout.",
            "Runs from another project never use this daemon. Each project gets its own, so starting one in a monorepo package that has its own `rasp.toml` with `root = true` starts a daemon for that package.",
            "File watching can fail on very large trees if the OS limit on watches is low. `rasp daemon status` then shows `watching off`, and runs still go through the daemon; only the background rechecks stop. This also happens when watching a folder created later fails.",
            "Fixes are only applied when you ask for them with `--fix`. Background rechecks never change files.",
            "If the daemon is busy with a long run, a second run waits for it. After `RASP_DAEMON_TIMEOUT_MS` the client stops waiting and runs locally.",
            "A `--fix` run is the exception: once it is sent, the client never fixes the same files locally, because the daemon may still be writing them. If the daemon does not answer in time, the command exits `2` and says so; the daemon either finishes the fixes or, when it had not started them yet, drops the run.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/performance/", label: "Performance" },
    { href: "/docs/commands/cache/", label: "rasp cache" },
    { href: "/docs/commands/check/", label: "rasp check" },
    { href: "/docs/hooks/", label: "Git hooks" },
    { href: "/docs/agents/", label: "Coding agents" },
  ],
};

export default guide;
