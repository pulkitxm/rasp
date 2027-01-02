import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Check and fix",
  lead: "`rasp watch` keeps checking while you work. After every save it runs the native checks, the linters and the dead code search again, but only on the files that changed and on the files whose result depends on them, and prints what is new, what is fixed and what remains. With `--fix` and `--fmt` it also repairs and formats each file you save.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "rasp first checks the whole project, so the summary always counts every finding and not only those in the files you touched. After that it waits for changes and answers in two steps:",
        {
          defs: [
            [
              "The saved files",
              "[rasp check](/docs/commands/check/) and the linters that answer at once run on the files you saved, and the summary is printed. When a linter needs more than about a tenth of a second, the summary comes without it and says `still linting`.",
            ],
            [
              "What depends on them",
              "In the background, rasp then runs the slower linters, checks every file whose result can change with yours, and looks for unused code again. It prints a second summary when that is done. A new save stops this step and starts it again with both changes.",
            ],
          ],
        },
        "Every result comes from the same `rasp check`, `rasp lint` and `rasp deadcode` you run by hand, with the same config files.",
        "Linting can run code of the project, as ESLint, RuboCop and Cargo do on their own: a file that `.rubocop.yml` names under `require`, or a `build.rs` when clippy builds the crate. So watch only projects you trust.",
        { h3: "What depends on a changed file" },
        {
          table: {
            head: ["Changed file", "Checked again"],
            rows: [
              ["`rasp.toml`", "Every file."],
              [
                "`.gitignore`, `.ignore` or `.raspignore`",
                "The files that are no longer left out. Findings in files that are left out from now on go away.",
              ],
              [
                "A linter config, such as `ruff.toml`, `.oxlintrc.json`, `tsconfig.json`, `.shellcheckrc`, `.rubocop.yml` or `.editorconfig`, or a file it extends",
                "The files of the linters that read it, in the folder of the config. A config in a folder above the project, and one that git ignores, counts too. On macOS a new config above the git repository is only seen after a restart.",
              ],
              [
                "A Rust, Go or Dart file",
                "Its crate, module or package, because clippy, `go vet` and `dart analyze` read it as a whole.",
              ],
              [
                "A JavaScript or TypeScript file",
                "When your oxlint config uses type-aware or import rules: its workspace package, the packages that depend on it and the packages that import it by its path.",
              ],
              [
                "A file that shows which SQL dialect the project uses, such as `schema.prisma`, `sqlc.yaml` or `package.json`",
                "Every SQL file.",
              ],
              [
                "A SQL file",
                "The other SQL files in the folder above its own, because rasp can choose their dialect by the files around them.",
              ],
              [
                "A C or C++ header, or a shell script that others source",
                "The files that include it.",
              ],
              [
                "Any file of a JavaScript, Python or Rust project",
                "Unused code in that project.",
              ],
            ],
          },
        },
        { h3: "What it does not check" },
        "Files that `.gitignore`, `.ignore`, `.git/info/exclude`, `.raspignore` or `files.exclude` leave out are never checked, fixed or formatted, also when you save them, and neither are `node_modules` and the other [default excludes](/docs/raspignore/). A save that leaves the text as it was checks that file again and prints only when its findings changed. On Linux and macOS so do new permissions. rasp does this three times for a file, and then not before something else changes. When a file and a link to it have the same finding, it is shown at the file. A link to a file or config outside the project is read when rasp starts, when the link is new and when a config changes, not when that file changes.",
        "You can send the output to a file in the project, as in `rasp watch > watch.log`. rasp sees that the file holds its own summaries, says so once and does not watch that file. Send filtered output, as in `rasp watch | grep new`, to a file outside the project: rasp cannot recognize it, and each run would start another one, at most about one a second.",
        "Changes that arrive together, such as a branch switch or a code generator that writes hundreds of files, are checked in one run. A change made during a run is checked right after it.",
        "A change outside the project starts no run, also when a config in the project names that file, as in `extend = \"../shared/ruff.toml\"`. Start `rasp watch` again after such a change.",
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "In a terminal next to your editor, to see findings from every language in one place.",
            "With `--fix --fmt`, when your editor does not format on save.",
            "Next to a coding agent that edits many files.",
          ],
        },
        "In CI and in git hooks, run [rasp check](/docs/commands/check/) and [rasp lint](/docs/commands/lint/) instead. To rerun a build or a test when files change, use a task runner; `rasp watch` runs checks only.",
      ],
    },
    {
      title: "Options",
      blocks: [
        {
          options: [
            {
              flag: "[paths]...",
              text: "Files or directories to watch. Changes outside them are ignored. They must be inside the project.",
              default: "the project root",
            },
            {
              flag: "--fix",
              text: "Apply the safe fixes of `rasp check --fix` and `rasp lint --fix` to each file you save.",
            },
            {
              flag: "--fmt",
              text: "Format each file you save, like `rasp fmt`.",
            },
            {
              flag: "--only <CHECKS>",
              text: "Run only some checks: `check`, `lint` or `deadcode`, separated by commas.",
              default: "all three",
            },
            {
              flag: "--exit-code",
              text: "On Ctrl-C, exit with `1` when findings remain and with `2` when a check failed or was still running.",
            },
          ],
        },
        "`--fix` and `--fmt` rewrite only files whose text you change while rasp watches, never the rest of the project, not the files that a changed ignore file brings back, and not a file that you only move or rename. A file that rasp wrote itself does not start another fix.",
        "Files that git writes, as in a branch switch, a merge or a rebase, are checked but not rewritten: rasp leaves a file alone when its text is what the git index holds or when it has a merge conflict, and writes nothing while git holds `index.lock`. So a file that you save and `git add` at once stays as you saved it. A file of your own that you save in that time is fixed when the lock is gone. For this rasp needs the `git` command; without it, files from a branch switch are fixed and formatted like your own.",
        "You can keep saving while rasp fixes a file. When the file on disk is no longer the text that rasp read, rasp leaves your version in place and starts again with it.",
        "rasp checks a file at once, but writes it only when the program that saves it is done. On Linux rasp asks the system whether a program still has the file open for writing, and looks again right before it replaces the file, so a program that writes slowly keeps all of its text. rasp cannot see the open files of other users and other containers; there it waits until the program closes the file, or has written nothing for 30 seconds. On macOS and Windows it waits until the file has not changed for 300 milliseconds, so a program that pauses longer and then goes on writing to the same open file can lose that text there: leave such files, for example logs, out of the project or out of `--fmt`. A file that is written through another hard link is only noticed when that link is in the project too.",
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        {
          code: "new   src/cart.ts:4:3 warn debug leftover `console.log(` debug-leftovers\nfixed src/price.py:1:8 error `os` imported but unused ruff/F401\nleft  src/tax.py:9:12 error Undefined name `rate` ruff/F821\n✗ 1 new, 1 fixed, 2 remaining (1 error and 1 warning) · checked 2 files in 38ms",
        },
        {
          defs: [
            [
              "`new`",
              "Findings that this change brought. Up to 20 are listed.",
            ],
            [
              "`fixed`",
              "Findings that are gone. A finding that only moved to another line, or with a renamed file, is neither new nor fixed.",
            ],
            [
              "`left`",
              "Findings that were there before. Up to 10 are listed; the last line counts all of them.",
            ],
            [
              "`error`",
              "A check that could not finish, such as a linter that crashed or a config file with a mistake. The last line says how many checks did not finish, and the earlier findings of those files stay until the check runs again.",
            ],
            [
              "`note`",
              "Something to know that is no failure, such as files that were not checked because their package does not compile. Their earlier findings stay until it compiles again.",
            ],
          ],
        },
        "On a terminal the screen is cleared before each summary. When the output goes to a file or a pipe, summaries follow each other and nothing is cleared.",
        {
          table: {
            head: ["Exit code", "Meaning"],
            rows: [
              [
                "`0`",
                "Stopped with Ctrl-C. With `--exit-code`: no findings remain.",
              ],
              ["`1`", "With `--exit-code`: findings remain."],
              [
                "`2`",
                "rasp could not watch the project. With `--exit-code` also: a check failed or was still running.",
              ],
            ],
          },
        },
        "Ctrl-C also stops every linter that is still running.",
      ],
    },
    {
      title: "Examples",
      blocks: [
        {
          code: "rasp watch\nrasp watch src tests\nrasp watch --fix --fmt\nrasp watch --only check,lint",
        },
      ],
    },
    {
      title: "Common problems",
      blocks: [
        {
          table: {
            head: ["Problem", "What to do"],
            rows: [
              [
                "Linux says the limit on watched folders is reached",
                "Raise it with `sudo sysctl fs.inotify.max_user_watches=524288`, or watch fewer folders, as in `rasp watch src`.",
              ],
              [
                "Changes on a network drive or in a shared container folder are not seen",
                "Those file systems often send no change events. Run rasp on the machine that holds the files.",
              ],
              [
                "The first summary has fewer findings than the second",
                "The slower linters and the dead code search come with the second summary. The first one says `still linting` when linters are still running.",
              ],
            ],
          },
        },
      ],
    },
  ],
  related: [
    { href: "/docs/commands/check/", label: "rasp check" },
    { href: "/docs/commands/lint/", label: "rasp lint" },
    { href: "/docs/commands/fmt/", label: "rasp fmt" },
    { href: "/docs/commands/deadcode/", label: "rasp deadcode" },
  ],
};

export default guide;
