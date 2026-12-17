import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Performance",
  lead: "`rasp daemon` keeps a warm rasp process running for one project. While it runs, `rasp check` and `rasp spell` hand their work to it instead of starting from scratch, and it rechecks files in the background as you save them. Start it when you run rasp many times an hour, from git hooks, an editor or a coding agent.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "`rasp daemon start` launches `rasp daemon serve` in the background for the project you are in. The project is the same root rasp uses for config: the nearest directory with a `.git` folder or a `rasp.toml` with `root = true`, walking up from where you run the command. There is at most one daemon per project.",
        "The daemon listens on a local socket. On macOS and Linux it is a file named `daemon.sock` in the project's folder of the [result cache](/docs/performance/#the-result-cache). On Windows it is a named pipe called `rasp-<key>`, where the key is a hash of the project root.",
        "When you run `rasp check` or `rasp spell`, rasp first looks for that socket. If it exists, the run is sent to the daemon with its paths, `--fix`, `--rule` and `--config` settings, and the daemon answers with the findings. Your terminal prints them exactly as a local run would, and the exit code is the same. If the socket is missing, the daemon does not answer, or it belongs to another rasp binary, the command runs locally instead. A daemon never changes what you see, only how fast you see it.",
        "The daemon keeps the result cache in memory, so it skips the disk read that a fresh process pays on every run. It also watches the project's directories for changes. Every quarter of a second it rechecks the files that changed since the last run, using the settings of the last request it served and never applying fixes, so the next `rasp check` finds them already done. It writes the cache to disk every five seconds and when it stops.",
        { h3: "Who uses it" },
        {
          list: [
            "`rasp check` and `rasp spell`, from your shell or from any script.",
            "[Git hooks](/docs/hooks/) whose commands call `rasp check` or `rasp spell`.",
            "The [coding agent hooks](/docs/commands/hook/) and the [MCP server](/docs/commands/mcp/), which check files through the same path.",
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
            { flag: "rasp daemon start", text: "Start the daemon for this project in the background and wait up to ten seconds for it to answer. If one is already running from the same rasp binary, it says so and exits `0`. If one is running from a different binary, for example after an upgrade, it stops that one and starts a new one." },
            { flag: "rasp daemon stop", text: "Ask the daemon for this project to stop. It saves the cache first. Prints `no daemon running` and still exits `0` when there is nothing to stop." },
            { flag: "rasp daemon status", text: "Print whether the daemon for this project is running, with its process id, uptime, the number of requests it has served and whether file watching is on. Exits `0` when it is running and `1` when it is not, so scripts can test it." },
            { flag: "rasp daemon status --json", text: "Print the same as JSON with `running` and a `daemon` object, or `null` when it is not running." },
          ],
        },
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "The daemon has no `rasp.toml` table. It reads the project's `rasp.toml` on every request, so config changes apply on the next run without a restart. Three environment variables control it:",
        {
          defs: [
            ["`RASP_NO_DAEMON=1`", "Never send runs to a daemon, even when one is running. The command runs locally."],
            ["`RASP_NO_CACHE=1`", "Turn off the result cache. This also stops runs from going to the daemon."],
            ["`RASP_CACHE_DIR`", "Move the result cache, and with it the daemon socket. See the warning below about long paths."],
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
        { code: '{\n  "running": true,\n  "daemon": {\n    "pid": 47063,\n    "root": "/work/shop",\n    "build": "8a637fe1a372fa50107f9f26516e5fbe",\n    "uptime_secs": 0,\n    "requests": 2,\n    "watching": true\n  }\n}' },
        "When the running daemon came from another rasp binary, the status line ends with `built from another rasp binary so clients run locally`. Run `rasp daemon start` to replace it.",
        {
          table: {
            head: ["Command", "Exit code"],
            rows: [
              ["`rasp daemon start`", "`0` when a daemon is running at the end, `2` when it did not answer within ten seconds."],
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
            { command: "rasp daemon stop && rasp cache clean", text: "Stop the daemon before you clear the cache." },
          ],
        },
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        { callout: "Stop the daemon before `rasp cache clean`. Cleaning deletes the folder that holds the socket, so `rasp daemon status` reports `not running` and new runs go local, but the old process keeps running in the background. If that already happened, find it with `pgrep -fl \"rasp daemon serve\"` and end it.", warn: true },
        { callout: "On macOS and Linux a socket path has a length limit of about 100 characters. If `RASP_CACHE_DIR` points at a deeply nested folder, `rasp daemon start` fails with `did not answer within 10 seconds`. Use a shorter `RASP_CACHE_DIR` or leave it unset.", warn: true },
        {
          list: [
            "The daemon does not stop on its own when idle. Stop it with `rasp daemon stop`; it does not survive a reboot.",
            "Runs from another project never use this daemon. It rejects them and the command runs locally.",
            "Each project gets its own daemon. Starting one in a monorepo package that has its own `rasp.toml` with `root = true` starts a daemon for that package.",
            "File watching can fail on very large trees if the OS limit on watches is low. `rasp daemon status` then shows `watching off`, and runs still go through the daemon; only the background rechecks stop.",
            "Fixes are only applied when you ask for them with `--fix`. Background rechecks never change files.",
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
