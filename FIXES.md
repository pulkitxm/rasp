# PYD: Python lint, fmt and dead code on public projects

Branch `python-far`, from `train-ci-parts` at c1f7ce4673daa4e6a937c5eea334bd3651c401fd, with the newest `train-ci-parts` (4773365) merged before the last tests. `main` did not hold #982 yet.

## What was compared

78 public projects with 119,468 files of Python (`.py`, `.pyi`, `.ipynb`): libraries, web applications, notebooks, stubs, Python 2 code (web2py, python-future, six, paramiko), syntax of Python 3.14 and 3.15 (cpython, ruff, black, pyright). Each one with its own configuration, unchanged. rasp ran against ruff 0.17.7, vulture 2.16 (in Python 3.13, and 3.14 where a file has t-strings) and deptry 0.25.1.

| Check | Compared | Result |
|---|---|---|
| `rasp lint` against `ruff check` | rule, file, line, column, message | the same findings in every project, apart from the known differences below. home-assistant asks for ruff 0.17.8: both tools stop with exit code 2 and say so |
| `rasp lint` in projects with `fix = true` (10 of them) | both tools with `--no-fix`, because ruff also fixes files in a plain `check` there | the same |
| `rasp lint --fix` against `ruff check --fix` | every file afterwards | the same, apart from generated files, test data and vendored folders, which rasp does not change |
| `rasp fmt` against `ruff format` | every file afterwards, and a second run | the same in 74 projects. ipython, pyright, typeshed and web2py only differ in left out folders. A second run changes nothing |
| Python in Markdown | syntax tree of each block before and after `rasp fmt` | no block changes in meaning |
| stdin | `fmt --stdin-filepath` against `ruff format --stdin-filename`, 5 files of each project | the same |
| Single files, subfolders, and runs from inside a subfolder | 5 files of each project, 3 ways each | the same |
| Cache | lint and fmt: cold, warm, after an edit of up to 60 files and after a change of `line-length`, each against `--no-cache`, on 59 projects | the same |
| `rasp deadcode` against vulture and deptry | file, line, message, confidence | faults, see below |

ruff lint, ruff format, fixes, Markdown, stdin and the cache showed no fault. All faults were in `rasp deadcode`.

## Results before and after

`missing` counts findings of the official tool that rasp does not have, `extra` the reverse. Equal numbers for lint are findings whose text ends in "(not fixed: ...)". A dash means that the tool gives no answer (deptry without a list of dependencies). The deptry columns count findings.

| Project | Commit | Python files | ruff findings | rasp: missing, extra | Files `fmt` changes, ruff and rasp | vulture findings | rasp before: missing, extra | rasp after: missing, extra | deptry findings | rasp before | rasp after |
|---|---|---|---|---|---|---|---|---|---|---|---|
| PyCQA/isort | 39cbc1ddfde6 | 139 | 0 | 0, 0 | 0 and 0 | 49 | 0, 0 | 0, 0 | 4 | 4 | 4 |
| Textualize/rich | 7d1483398fac | 261 | 372 | 0, 0 | 14 and 14 | 138 | 0, 0 | 0, 0 | 16 | 16 | 16 |
| PyCQA/flake8 | b88c7dea7291 | 83 | 79 | 0, 0 | 67 and 67 | 35 | 0, 0 | 0, 0 | - | - | - |
| PythonCharmers/python-future | 2d56f83adab5 | 309 | 4582 | 0, 0 | 258 and 258 | 571 | 0, 0 | 0, 0 | - | - | - |
| ageron/handson-ml3 | ef1c9f5ab110 | 36 | 233 | 0, 0 | 27 and 27 | 2 | 0, 0 | 0, 0 | 247 | 247 | 320 |
| aio-libs/aiohttp | 8d67a9e4d5ab | 189 | 725 | 0, 0 | 43 and 43 | 252 | 0, 0 | 0, 0 | 16 | 16 | 16 |
| Textualize/textual | f69e7d783f28 | 1312 | 1144 | 0, 0 | 90 and 90 | 1620 | 0, 0 | 0, 0 | 1937 | 40 | 40 |
| ansible/ansible | c27ae0968dfa | 1943 | 13102 | 9, 9 | 1487 and 1487 | 1593 | 0, 0 | 0, 0 | 3988 | 3988 | 3988 |
| apache/superset | d2a336d7f6e2 | 4003 | 0 | 0, 0 | 0 and 0 | 4346 | 0, 0 | 0, 0 | 1506 | 1499 | 1499 |
| apache/airflow | efc5542fb6f0 | 9725 | 14 | 0, 0 | 0 and 0 | 5343 | 0, 0 | 0, 0 | 40530 | 40400 | 40400 |
| benjaminp/six | c8e394065cd5 | 7 | 113 | 0, 0 | 4 and 4 | 47 | 0, 0 | 0, 0 | - | - | - |
| astral-sh/ruff | 4372a5d3a0ed | 4355 | 2112 | 66, 66 | 118 and 118 | 3244 | 7, 62 | 3, 61 | 616 | 615 | 616 |
| bottlepy/bottle | 4bf4816ab208 | 34 | 326 | 0, 0 | 30 and 30 | 100 | 0, 0 | 0, 0 | 43 | 43 | 43 |
| celery/celery | a81ddb86eb84 | 480 | 1457 | 0, 0 | 388 and 388 | 1166 | 0, 0 | 0, 0 | - | - | - |
| certbot/certbot | 8ed2492b2d09 | 425 | 0 | 0, 0 | 285 and 285 | 568 | 3, 193 | 0, 193 | - | - | - |
| encode/httpx | e347fb5e93b9 | 92 | 0 | 0, 0 | 0 and 0 | 63 | 0, 0 | 0, 0 | 3 | 3 | 3 |
| django/django | bb4be85f88aa | 2956 | 7858 | 12, 12 | 120 and 120 | 3270 | 0, 0 | 0, 0 | - | - | - |
| dagster-io/dagster | 23a6e44cd7c6 | 7849 | 0 | 0, 0 | 0 and 0 | 7446 | 0, 0 | 0, 0 | - | - | - |
| encode/starlette | a82d6354056b | 120 | 0 | 0, 0 | 0 and 0 | 60 | 0, 0 | 0, 0 | 28 | 28 | 28 |
| fastai/fastbook | 971f0289c3d0 | 81 | 176 | 0, 0 | 44 and 44 | 16 | 0, 0 | 0, 0 | 115 | 115 | 123 |
| fastapi/fastapi | a2041abbd9a8 | 2995 | 0 | 0, 0 | 0 and 0 | 1755 | 0, 0 | 0, 0 | 113 | 107 | 107 |
| getsentry/sentry-python | 5b827c434e20 | 553 | 0 | 0, 0 | 0 and 0 | 994 | 0, 0 | 0, 0 | - | - | - |
| httpie/cli | 5b604c37c6c6 | 159 | 583 | 3, 3 | 118 and 118 | 68 | 0, 0 | 0, 0 | - | - | - |
| hynek/structlog | 3403c4e52671 | 79 | 1 | 0, 0 | 0 and 0 | 93 | 0, 0 | 0, 0 | 29 | 10 | 10 |
| ipython/ipython | a81db90e7595 | 339 | 0 | 0, 0 | 141 and 139 | 547 | 0, 0 | 0, 0 | 75 | 72 | 72 |
| jakevdp/PythonDataScienceHandbook | d66231454ef7 | 153 | 645 | 0, 0 | 114 and 114 | 65 | 0, 0 | 0, 0 | 349 | 349 | 349 |
| huggingface/transformers | f49b28caecaa | 6257 | 85 | 6, 6 | 16 and 16 | 2142 | 0, 0 | 0, 0 | - | - | - |
| jupyter/notebook | 03fb31e32ebb | 58 | 2 | 0, 0 | 0 and 0 | 48 | 0, 0 | 0, 0 | 26 | 26 | 38 |
| jupyterlab/jupyterlab | 88e8203f8599 | 316 | 0 | 0, 0 | 0 and 0 | 247 | 0, 0 | 0, 0 | 72 | 70 | 76 |
| home-assistant/core | 61c263754179 | 21414 | - | -, - | 0 and 0 | 12303 | 0, 0 | 0, 0 | 11485 | 11485 | 11485 |
| langchain-ai/langchain | 3d5bfa35f957 | 2761 | 23 | 0, 0 | 0 and 0 | 1095 | 3, 1389 | 0, 1389 | - | - | - |
| matplotlib/matplotlib | 9a6b98302be7 | 1020 | 0 | 0, 0 | 941 and 941 | 845 | 0, 0 | 0, 0 | 2747 | 388 | 388 |
| microsoft/pyright | c952004ff3de | 6953 | 13977 | 52, 48 | 2913 and 2909 | 4131 | 4131, 0 | 7, 30 | - | - | - |
| norvig/pytudes | f68fbe4cb62f | 154 | 4143 | 0, 0 | 144 and 144 | 32 | 0, 0 | 0, 0 | - | - | - |
| mitmproxy/mitmproxy | 484d8a5b4f13 | 676 | 0 | 0, 0 | 0 and 0 | 891 | 0, 0 | 0, 0 | 245 | 245 | 245 |
| numpy/numpy | fdcb378fee5e | 800 | 2 | 0, 0 | 517 and 517 | 1342 | 0, 0 | 0, 0 | 287 | 286 | 286 |
| openai/openai-cookbook | 451420c3bdca | 849 | 485 | 0, 0 | 107 and 107 | 290 | 46, 68 | 0, 68 | - | - | - |
| pallets/click | fb0a8e1a6283 | 202 | 0 | 0, 0 | 0 and 0 | 143 | 0, 0 | 0, 0 | 27 | 8 | 8 |
| pallets/flask | 49943b5a9441 | 97 | 0 | 0, 0 | 0 and 0 | 341 | 0, 0 | 0, 0 | 53 | 24 | 24 |
| pallets/jinja | b09c8735acaa | 66 | 0 | 0, 0 | 0 and 0 | 174 | 0, 0 | 0, 0 | 19 | 3 | 3 |
| pallets/werkzeug | 48d43973bb93 | 151 | 0 | 0, 0 | 0 and 0 | 299 | 0, 0 | 0, 0 | 232 | 122 | 122 |
| pandas-dev/pandas-stubs | a90e89aaad32 | 435 | 10 | 0, 0 | 27 and 27 | 165 | 0, 0 | 0, 0 | 5 | 5 | 5 |
| pandas-dev/pandas | f6b3856d5baf | 1643 | 0 | 0, 0 | 0 and 0 | 2184 | 0, 0 | 0, 0 | 174 | 173 | 173 |
| paramiko/paramiko | e93073265bd7 | 73 | 599 | 0, 0 | 9 and 9 | 201 | 0, 0 | 0, 0 | 10 | 10 | 10 |
| pdm-project/pdm | d9248f484d11 | 328 | 0 | 0, 0 | 0 and 0 | 111 | 0, 0 | 0, 0 | 12 | 12 | 12 |
| pola-rs/polars | ec8d29d118c7 | 1036 | 128 | 0, 0 | 0 and 0 | 572 | 0, 7 | 0, 7 | - | - | - |
| prefecthq/prefect | 07bc6a2475fa | 2096 | 16659 | 1917, 1917 | 0 and 0 | 5803 | 0, 0 | 0, 0 | 761 | 761 | 761 |
| psf/black | f958484d6643 | 548 | 39424 | 0, 0 | 354 and 354 | 2704 | 7, 21 | 0, 21 | 132 | 15 | 15 |
| psf/requests | 76dfda3dbbe3 | 55 | 0 | 0, 0 | 1 and 1 | 89 | 0, 0 | 0, 0 | 9 | 8 | 8 |
| pyca/cryptography | 268de1cbd84b | 284 | 0 | 0, 0 | 0 and 0 | 327 | 0, 0 | 0, 0 | 278 | 16 | 16 |
| pylint-dev/pylint | efec6cf5d6ee | 2622 | 0 | 0, 0 | 240 and 240 | 5210 | 2, 30 | 0, 30 | 49 | 49 | 49 |
| pypa/hatch | 8ba1ac26edf0 | 501 | 1 | 0, 0 | 2 and 2 | 126 | 0, 0 | 0, 0 | 323 | 31 | 31 |
| pydantic/pydantic | ebc393a05d1a | 3286 | 2 | 0, 0 | 0 and 0 | 13768 | 0, 0 | 0, 0 | 199 | 199 | 199 |
| pypa/packaging | 219904a1428b | 84 | 0 | 0, 0 | 0 and 0 | 219 | 0, 0 | 0, 0 | 29 | 4 | 4 |
| pypa/setuptools | 049ae8e30835 | 353 | 0 | 0, 0 | 0 and 0 | 456 | 0, 0 | 0, 0 | 393 | 389 | 389 |
| pypa/pip | 4a5856756699 | 793 | 0 | 0, 0 | 63 and 63 | 662 | 0, 0 | 0, 0 | 1186 | 79 | 79 |
| pytest-dev/pytest | b252dc21da10 | 298 | 0 | 0, 0 | 0 and 0 | 350 | 0, 0 | 0, 0 | 1480 | 47 | 47 |
| python-attrs/attrs | bc28ba9b9903 | 109 | 0 | 0, 0 | 0 and 0 | 171 | 0, 0 | 0, 0 | 21 | 3 | 3 |
| python-poetry/poetry | 2537ed46f941 | 585 | 0 | 0, 0 | 0 and 0 | 341 | 0, 0 | 0, 0 | 663 | 3 | 3 |
| python/mypy | cf6a17086cfc | 1356 | 0 | 0, 0 | 37 and 37 | 415 | 0, 0 | 0, 0 | 41 | 41 | 41 |
| python/cpython | 571fa87af0af | 2457 | 835 | 56, 56 | 2103 and 2103 | 6241 | 5994, 88 | 189, 395 | - | - | - |
| saltstack/salt | e25996f4fcc9 | 3759 | 876 | 0, 0 | 916 and 916 | 3987 | 0, 0 | 0, 0 | 853 | 0 | 0 |
| python/typeshed | bbe444e00cbd | 5517 | 17 | 0, 0 | 615 and 614 | 298 | 0, 0 | 0, 0 | 221 | 221 | 221 |
| scikit-learn/scikit-learn | d7914e80432c | 1063 | 3739 | 0, 0 | 3 and 3 | 417 | 0, 0 | 0, 0 | 931 | 931 | 931 |
| scipy/scipy | 0a7f401ef975 | 1086 | 5588 | 4, 4 | 961 and 961 | 1849 | 0, 0 | 0, 0 | 556 | 556 | 556 |
| scrapy/scrapy | 5a327c210739 | 569 | 0 | 0, 0 | 0 and 0 | 379 | 0, 0 | 0, 0 | 73 | 73 | 73 |
| simonw/datasette | fa8ff0888421 | 273 | 0 | 0, 0 | 221 and 221 | 265 | 0, 0 | 0, 0 | 44 | 44 | 44 |
| simonw/llm | 57caccaf48cd | 97 | 0 | 0, 0 | 53 and 53 | 194 | 0, 0 | 0, 0 | 9 | 9 | 9 |
| tornadoweb/tornado | e58d19ff023d | 150 | 1238 | 0, 0 | 36 and 36 | 139 | 0, 0 | 0, 0 | 97 | 97 | 97 |
| tiangolo/typer | 6841296f6950 | 762 | 0 | 0, 0 | 0 and 0 | 305 | 0, 0 | 0, 0 | 14 | 14 | 14 |
| sqlalchemy/sqlalchemy | 2f22510e534e | 691 | 18160 | 420, 420 | 508 and 508 | 2852 | 0, 0 | 0, 0 | 72 | 71 | 71 |
| tox-dev/tox | 9b921f9cf49d | 293 | 7 | 0, 0 | 0 and 0 | 133 | 0, 0 | 0, 0 | 353 | 10 | 10 |
| tqdm/tqdm | 58cfdc637a73 | 82 | 121 | 0, 0 | 64 and 64 | 51 | 0, 0 | 0, 0 | 40 | 40 | 42 |
| trailofbits/algo | eac969fe6e17 | 92 | 0 | 0, 0 | 0 and 0 | 34 | 0, 0 | 0, 0 | 64 | 64 | 64 |
| typeddjango/django-stubs | d6040cc0692c | 974 | 9 | 0, 0 | 0 and 0 | 611 | 0, 0 | 0, 0 | 6 | 6 | 6 |
| wagtail/wagtail | 3578701d1742 | 1657 | 0 | 0, 0 | 0 and 0 | 1216 | 0, 0 | 0, 0 | 264 | 264 | 264 |
| web2py/web2py | 78c21615f6b0 | 489 | 26475 | 106, 0 | 225 and 221 | 1508 | 0, 0 | 0, 0 | 283 | 283 | 283 |
| zulip/zulip | c34b9078a0ac | 2521 | 1 | 0, 0 | 0 and 0 | 2113 | 0, 0 | 0, 0 | - | - | - |

What remains for vulture:

- cpython, pyright, ruff, black, pylint: files with syntax that vulture cannot read are read by rasp. Their findings are extra, and the names they use are used. All missing findings but two are explained this way. Those two (`Lib/venv/__init__.py`) lie in a folder named `venv`, which rasp leaves out when it looks for projects.
- cpython, certbot, langchain, openai-cookbook, polars, pyright: several projects in one repository. rasp analyzes each one alone, as documented, so a name that only another project uses is reported.

What remains for deptry: rasp takes the folder `src` and the packages of the project itself for first party without an installation, and warns instead of guessing when the dependencies are dynamic (salt). deptry says DEP003 or DEP001 depending on what is installed beside it.

## Faults and fixes

One commit each. Every test is in `tests/deadcode_python.rs` and fails with the program before the fix.

1. **Python files beside nested projects were not analyzed, without a word.** `rasp deadcode` in cpython gave 335 findings where vulture gives 6,241, and in pyright none, with exit code 0. As soon as one subfolder held a `requirements.txt` or a `pyproject.toml`, every other Python file was left out. They are now one more project, also beside nested JavaScript and Rust projects. `rasp watch` does the same.
2. **Python files in hidden folders were not read** in a repository without a manifest at its root, for example `.github/scripts`. Their findings were missing, and names that only they use were reported as unused.
3. **Only the first of several folders was analyzed.** `rasp deadcode src scripts` dropped `scripts`, and reported what only `scripts` uses.
4. **A named Python file was not analyzed beside a `package.json` or a `Cargo.toml`.** `rasp deadcode a.py` printed nothing and exited 0.
5. **`rasp deadcode src` ignored `[tool.vulture]`** of the `pyproject.toml` in the current folder, which vulture reads. `paths` is not taken over, because the command names the folder.
6. **Virtualenvs and `node_modules` were searched.** In a small project with a `.venv`, 166 of 167 findings were about installed packages.
7. **Imports of notebooks were lost.** One `%%bash` cell, `x = !ls`, `np?` or an indented magic made the whole notebook count as unreadable, and its dependencies as unused (DEP002). In handson-ml3 83 imports without a dependency are now found, and 10 wrong DEP002 are gone.
8. **An unreachable condition that always holds lost one of its two findings.**
9. **A decorator in parentheses** gave a line number that was one or more too low.
10. **A file whose lines end in a carriage return alone** counted as one line, so all findings said line 1.

## Decisions

- With a `package.json` or a `Cargo.toml` at the root, Python in subfolders stays out unless a path is named. The guide says so and the test `a_manifest_at_the_root_turns_discovery_off` asks for it.
- A nested project is analyzed alone, as before. What only loose files use can still be reported there.
- rasp keeps the imports of notebooks that deptry gives up on, so there are more findings than in deptry. This is in `DIVERGENCES.md`, as is the rule about installed packages.

## Known differences, seen again and no faults

- `vendor`, `third_party`, `thirdparty`, `external` and `venv` are left out with a note on stderr (web2py, pyright, ipython, typeshed).
- Test data and generated files are reported and not fixed. 
- `rasp deadcode` exits with 2 when it could not read a file, and with 1 where vulture exits with 3.
- Unknown keys and wrong types in `[tool.vulture]` are ignored without a word, where vulture stops. This was not changed.
- vulture reports a syntax error for the string `"{vg".format(**locals())`; rasp does not.

## For others

- `src/deadcode/mod.rs`: with several folders, JavaScript and Rust are only analyzed in the first one. `rasp deadcode api web` with `web/package.json` says nothing about `web`.
- `src/deadcode/discover.rs`: a `package.json` or a `Cargo.toml` in a hidden folder is not found when the root has no manifest.

## Checks

On Linux in the container, with every parity tool of `.github/actions/parity-tools` except swift-format:

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- Windows: `cargo check --target x86_64-pc-windows-msvc` stops in the build script of a dependency that needs a Windows assembler. `scripts/clippy-elsewhere.py` replaces that compiler and is clean for Windows, with warnings as errors.
- `cargo check --all-targets --no-default-features`: compiles.
- The whole workspace, on the merge with f0d11bc: 8,930 of 8,931 tests pass. `rasp-ci docker::rules::options::tests::the_installed_programs_name_the_same_options` fails: it compares the options of the `pip` and `dnf` installed in the container. This branch does not touch that code.
- After the merge with 4773365, which changes `rasp watch` and `rasp-write`: clippy and fmt are clean, and all 955 tests about dead code, watch, Python, ruff, notebooks, Markdown and honest runs pass.
- Each commit builds and passes the tests of `tests/deadcode_python.rs` that it has. All tests of `tests/deadcode_python.rs` that existed then were run with the program before the fixes, and all 11 failed. The twelfth (loose files beside a nested JavaScript project) was added later: with its files the old program prints nothing and exits 0.
- The new tests ran 80 times in 10 processes at once on 4 cores while a compiler ran, the test in `units.rs` 40 times. None failed.
- As a user that is not root: `honest_files`, `daemon`, `watch`, `fmt_unchecked`, `ci_unchecked`, `mcp_unread`, `scoped_files`, `left_files_fail`, `unchecked_files`, `lint_locked_folder`, `cache_clean_together`, `java_closed_files`, `hostile_trees` and 14 more files. Everything about permissions passes. `rustup_installs_no_toolchain_unless_asked` needs rustup, which that user did not have.
- `scripts/bench.py count`, built as in CI: no command needs more instructions (between -0.3% and +0.0%), the binary grows by 0.0%. The script does not measure `deadcode`.

## Could not be tried

- macOS. The run of `scripts/clippy-elsewhere.py` for macOS stopped when the disk was full.
- Private configurations and very large repositories beyond home-assistant (21,414 Python files).

FIX READY caca272870988393c5d349d161249718ec6e3397
