import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Check and fix",
  lead: "`rasp watch` keeps checking while you work. After every save it runs the native checks, the linters and the dead code search again, but only on the files that changed and on the files whose result depends on them, and prints what is new, what is fixed and what remains. With `--fix` and `--fmt` it also repairs and formats each file you save. Press Ctrl-C to stop it.",
  sections: [
    {
      title: "Try it",
      blocks: [
        "Start it in a terminal next to your editor:",
        { code: "rasp watch" },
        "Save a file with an unused import in it, and a few milliseconds later rasp prints one line for each finding and a summary:",
        {
          code: "new   src/price.py:1:8 error `os` imported but unused ruff/F401\nleft  src/tax.py:2:19 error Undefined name `rate` ruff/F821\n✗ 1 new, 0 fixed, 2 remaining (2 errors and 0 warnings) · checked 1 file in 34ms",
        },
        "Remove the import and save again:",
        {
          code: "fixed src/price.py:1:8 error `os` imported but unused ruff/F401\nleft  src/tax.py:2:19 error Undefined name `rate` ruff/F821\n✗ 0 new, 1 fixed, 1 remaining (1 error and 0 warnings) · checked 1 file in 29ms",
        },
        "More ways to start it:",
        {
          recipes: [
            {
              command: "rasp watch src tests",
              text: "Watch two folders only.",
            },
            {
              command: "rasp watch --fix --fmt",
              text: "Repair and format each file you save.",
            },
            {
              command: "rasp watch --only check,lint",
              text: "Leave the search for unused code out.",
            },
          ],
        },
      ],
    },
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
        "rasp never checks, fixes or formats a file that `.gitignore`, `.ignore`, `.git/info/exclude`, `.raspignore` or `exclude` under `[files]` leaves out, also when you save it. The same holds for `node_modules` and the other [folders that rasp leaves out by default](/docs/raspignore/#how-rasp-chooses-files).",
        "A link to a file or config outside the project is read when rasp starts, when the link is new and when a config changes, not when that file changes.",
        { h3: "Many changes at once" },
        "Changes that arrive together, such as a branch switch or a code generator that writes hundreds of files, are checked in one run. A change made during a run is checked right after it.",
        'A change outside the project starts no run, also when a config in the project names that file, as in `extend = "../shared/ruff.toml"`. Start `rasp watch` again after such a change.',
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
        "In CI and in git hooks, run [rasp check](/docs/commands/check/) and [rasp lint](/docs/commands/lint/) instead. `rasp watch` runs checks only. It does not rerun a build or a test when files change.",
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
        { h3: "Which files --fix and --fmt write" },
        "They rewrite only a file whose text you change while rasp watches, and never the rest of the project. These stay as they are:",
        {
          list: [
            "a file that you only move or rename, and files that a changed ignore file brings back;",
            "files that git writes, as in a branch switch, a merge or a rebase, and files with a merge conflict;",
            "a file whose text is what the git index holds, so a file that you save and `git add` at once stays as you saved it;",
            "every file while git holds `index.lock`. A file that you save in that time is fixed when the lock is gone.",
          ],
        },
        "rasp uses the `git` command to see this. Without it, files from a branch switch are fixed and formatted like your own.",
        "You can keep saving while rasp fixes a file. When the file on disk is no longer the text that rasp read, rasp leaves your version in place and starts again with it.",
        { h3: "Programs that write slowly" },
        "rasp writes a file only when the program that saves it is done:",
        {
          table: {
            head: ["System", "How rasp knows"],
            rows: [
              [
                "Linux",
                "It asks the system whether a program still has the file open for writing. It cannot see the open files of other users and other containers. There it waits until the program closes the file, or has written nothing for 30 seconds.",
              ],
              [
                "macOS and Windows",
                "It waits until the file has not changed for 300 milliseconds. A program that pauses longer and then goes on writing to the same open file can lose that text.",
              ],
            ],
          },
        },
        "So leave files that a program keeps writing to, such as logs, out of the project or out of `--fmt`.",
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "Each line starts with a word that says what happened to the finding:",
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
                "Output sent to a file starts new runs",
                "`rasp watch > watch.log` in the project is fine: rasp sees that the file holds its own summaries, says so once and does not watch it. It cannot recognize filtered output, as in `rasp watch | grep new > new.log`, so send that to a file outside the project.",
              ],
              [
                "A save through another hard link is not noticed",
                "rasp notices it only when that link is in the project too.",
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
