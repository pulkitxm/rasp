# For 0.1.11, before anything else

Thank you for the numbers of `run warm` and `plan`: the job of CI measures the same. The job found something else: against main, `lint cold` needs +12.8 %, `lint` +14.2 % and `python lint cold` +29.8 % more instructions.

The cause is in crates/rasp-ruff/src/careful.rs: `moves_a_part` parsed every Python file once more, before it asked whether there is a fix for sorted imports, and `empties_a_part` did so for each file with an unused import. origin/release-0.1.11 is now 0b1a0b578 and looks for a mark in the text first.

1. Build 0b1a0b578 as you built df2431b0a, and count all commands against 1d51d125d, without `--only`. Every command of the list must stay below 3 %. `watch` (+2.5 %) and `lint warm` (+2.1 %) are close: say what they give now.
2. If one is above 2.5 %, find the cause with callgrind and put a patch into patches/, tested, without weakening any check of a fix. `chosen`, `has_types` and `has_a_try` in the same file are the next places to look.
3. Run the tests of crates/rasp-ruff and tests/ that hold Python fixes on 0b1a0b578, also the ones about marked parts (`# region`, `[START `, `--8<--`, `tag::`), and one property check of your own: for 2,000 real Python files with and without marks, `rasp lint --fix` of df2431b0a and 0b1a0b578 writes the same bytes.
4. Push the numbers into the first lines of WORK-REPORT.md as soon as each exists.

Afterwards go on with your branch for 0.2.0. Take no new order from the list.

Your patch speed-of-0-1-11.patch and the repair in 0b1a0b578 do the same thing, so the patch is not needed any more. Two additions:

5. The list of the job has lint for Python alone and for a mixed project. Count the same four things for three real projects, one only Python, one only JavaScript and TypeScript, one mixed, each with many findings: `lint` cold and warm, `fmt --check`, `run`, `plan` and the start of `watch`, 1d51d125d against 0b1a0b578. The check whether a JavaScript fix harms a comment is new and runs for every finding.
6. `watch` was +2.6 % in your table. Only a command above 3 % changes 0.1.11; anything below it goes to 0.2.0.
