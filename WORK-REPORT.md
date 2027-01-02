# cached-behind-a-setup-task (CCH): a repair for 0.1.11

Starts from the released commit 1d51d125d.

## What was wrong

Since 1d51d125d the programs that a script names count for the key of its task. Two things followed.

1. A setup task that installs a program it names had one key before its run (program missing) and another one after it (program there). rasp took that for a file that changed during the run, said so, and stored nothing for the task and for everything behind it.
2. Also without that, the key of the task behind was only ever stored with the installed program in it. A fresh machine works the key out with the program missing, so it never found the result.

The same happened with everything else that a setup task adds and that counts for a key: an installed browser, the package.json of Playwright, Puppeteer, Cypress and the like in node_modules, the installed packages of Python and Ruby, and the version files below the home folder. Built-in steps (lint, fmt, audit) behind a setup task had it too.

## What changed

New file src/pipeline/brought.rs. Just before a setup task starts, rasp notes which programs the task itself and the tasks that need it see. After the task passed, rasp looks again. What was missing before and is there now was brought by this setup task.

* A setup task whose key differs only by what it brought itself is no longer "changed during the run".
* Every task behind a setup task now has two keys. The plain key is exactly the one of 0.1.10. The early key is the one a fresh machine works out: what the setup tasks in front brought is seen as it was before they ran, and the name and version of the system and the processor are added. The setup task itself (command, inputs, variables) is in it as a dependency, as before.
* A result is stored under the plain key as before. A very small file under the early key says "the same as that one", so nothing is stored twice, and a failure that drops the result drops it for both.
* rasp run and rasp plan look for the plain key first and for the early key second.
* After every task behind a setup task rasp looks the programs up again, so a program that goes or changes in the middle of the run stores nothing.
* A setup task counts as in front of every task that comes after it, also through other tasks. What follows a reused result knows it by the key of that result, so it finds the same results as the machine that made it.
* A setup task that was not started because a result was found without its program is started after all, before any task behind it that has to run. Example: build needs install, test needs build, only test.sh changed. On a fresh runner build is reused, then install runs, then test. Without this the repair would have started test without the program, which 0.1.10 did not do. Found with random runs, see below.
* The small file under the early key is only written when every setup task in front ran in that same run.

Not reused, on purpose:

* A program that was already there when the setup task started counts by what it contains. A result made with it is no result of the setup task.
* A program that changed after the setup task brought it, that is gone again, or that a setup task replaced instead of adding.
* A program that appeared while another setup task, or a task that names the same program, ran at the same time, unless the script of the setup task names the program. Then nobody can say who brought it. Example: two setup tasks side by side, and one of them runs "apt-get install golang-go", which does not name "go". Remedy: name the program in the script (go version), or put the setup tasks one behind the other.
