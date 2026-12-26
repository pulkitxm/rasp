# rasp init, migrate, doctor and explain on projects of others

Task MIG. Base: main at 2a970346e (#982), with the branch options-honest (42133f7d8) merged into it first and main at 0f78158ec (#1007) merged at the end.

## What was done

- 176 public projects were cloned: 126 at their newest commit, and 60 at an older tag from the time when they still used ESLint 8, Black, isort or Flake8 (10 are in both groups).
- Python, 52 projects: Black 26.12.0, isort 9.0.2 and Flake8 7.5.0 ran with the project's own config. Then `rasp config migrate`, `rasp lint` and `rasp fmt --check` ran in a fresh clone, and the findings were compared by file, line and code.
- JavaScript, 45 projects with an `.eslintrc`: ESLint 8.57.1 against `rasp config migrate` and `rasp lint`, compared by file, line and rule. Shared configs and plugins that are not installed were taken out of the configs for both sides.
- 8 projects with an `eslint.config.js` were installed, migrated and linted (Leaflet, markdown-it, mongoose and mocha have such a config; koa, cookie, cheerio and multer have none that applies).
- `rasp hooks migrate` ran on 56 projects with Husky, lint-staged, pre-commit or lefthook.
- `rasp init`, `rasp init --ci github` and `rasp config migrate --dry-run` ran on all 126 current projects.
- `rasp doctor` ran on 9 projects, and samples of its advice were read against the code they name.

## Faults and fixes

Each line is one commit with a test that fails without it, except the two about Node versions and `expect`, which share one.

| Command         | Fault that a project showed                                                                                                                                                              | After                                                                                                   |
| --------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| migrate, ESLint | A rule option that oxlint cannot read (`eqeqeq: allow-null` in express and eslint-plugin-import) made every later `rasp lint` stop with exit code 2                                      | the rule runs with its defaults, the report names the options                                           |
| migrate, ESLint | `eslint:recommended` was left out as "covered", so errors became warnings or were lost                                                                                                   | 55 rules written as errors, the 6 others named                                                          |
| migrate, ESLint | `no-unused-vars` reported unused catch parameters and `eqeqeq` refused `allow-null`, other than ESLint 8                                                                                 | the defaults of ESLint 8 are written out                                                                |
| migrate, ESLint | `@typescript-eslint/no-unused-vars` and other twins of ESLint rules were unknown while the base rule was off                                                                             | the level of the twin counts for the one rule of oxlint                                                 |
| migrate, ESLint | An `.eslintrc` in YAML with `//` comments (ace) stopped with `invalid .eslintrc`                                                                                                         | read                                                                                                    |
| migrate, ESLint | The advice for an `.eslintrc.js` named a command that only prints its usage                                                                                                              | the whole command, and the packages it needs                                                            |
| migrate, Black  | `target-version = py36` made every later run stop (pip-tools and others)                                                                                                                 | `py37`, named                                                                                           |
| migrate, isort  | `add_imports` was cut at spaces, and ruff refused the config (kombu, jupyterhub, locust and others)                                                                                      | whole statements                                                                                        |
| migrate, isort  | Beside Flake8 the order of imports was no longer checked, without a word (kombu, django-oscar, django and others)                                                                        | `extend-select = ["I"]`                                                                                 |
| migrate, isort  | Changed defaults for wrapping and width were not named                                                                                                                                   | named                                                                                                   |
| migrate, Flake8 | Without `max-line-length` lines of 80 to 88 columns were no longer reported (redis)                                                                                                      | 79 is written                                                                                           |
| migrate, Flake8 | `per-file-ignores` with several files or with spaces lost ignores or applied them to other files                                                                                         | read as Flake8 reads it                                                                                 |
| migrate, Flake8 | `[tool.flake8]` in pyproject.toml was skipped without a word                                                                                                                             | read                                                                                                    |
| migrate, Flake8 | `max-complexity = -1` and `C` in select turned complexity on                                                                                                                             | off, named                                                                                              |
| migrate, Flake8 | Settings for docstrings and quotes were written without their rules (pydantic)                                                                                                           | `D` and `Q` are selected                                                                                |
| migrate, Flake8 | F824 was lost without a word                                                                                                                                                             | named                                                                                                   |
| migrate, Python | An existing array in the ruff config lost its comments and its lines                                                                                                                     | kept                                                                                                    |
| migrate         | `--remove-sources` wrote package.json again and changed tabs and numbers                                                                                                                 | only the key goes                                                                                       |
| migrate         | Configs below the top folder were skipped without a word                                                                                                                                 | named                                                                                                   |
| migrate         | The lint rules of a biome.json were skipped without a word                                                                                                                               | named, with what to do                                                                                  |
| migrate         | "rerun with --remove-sources" was printed when nothing could be deleted                                                                                                                  | printed only when a config can go                                                                       |
| init            | `--ci github` wrote `branches: [main]` in 56 of 126 projects that have another default branch, so the workflow never ran after a merge                                                   | the default branch of origin                                                                            |
| doctor          | Python advice for a newer Python than the project supports                                                                                                                               | the oldest version of each package counts                                                               |
| doctor          | `node:`, `toSorted()` and others for packages whose `engines.node` is older (114 findings in nodemon, 9 in express); `expect` asked from mocha tests (104 in react-modal, 13 in nodemon) | not reported there                                                                                      |
| doctor          | `# noqa` comments that the project's own config needs were called unused (52 in falcon)                                                                                                  | only codes that the doctor ran                                                                          |
| explain         | Ids of ruff and oxlint that rasp itself prints were "unknown"                                                                                                                            | the command or the page that explains them; all 143 pages that the 9 doctor runs led to answer with 200 |

One more commit gives `src/python_lean.rs` the `byte_range` that options-honest calls: without it a build with `--no-default-features` stops. Main alone does not have this fault.

## Results before and after

Before is main at 2a970346e with options-honest. "Config refused" and "lint failed" mean that every `rasp lint` or `rasp fmt` stopped with exit code 2 after the migration.

What is still lost after the migration was read by hand, and falls into these groups: preview rules of ruff (E2xx, E3xx) and rules or plugins that the engine does not have, which `config migrate` names; `no-undef`, which it names (docsify, handlebars, moment); presets that are named as not expanded; minified files, which rasp leaves out (axios, moment, react-grid-layout, three.js); files that Flake8 cannot parse (E999); isort settings that ruff does not have, which are named (buildbot, django-oscar); the same finding on another line (ace, nightscout, mypy); and "definition for rule not found" of ESLint for plugins that were not installed for this comparison (enzyme, eslint, immutable-js, uptime-kuma).

For Black, "lost" are files that Black would change and rasp fmt would not, and "new" the other way round. For isort, "lost" are files with a finding of isort and none of ruff.

### Python: Black, Flake8, isort

| Project                                  | Commit       | Flake8 findings lost before | after | isort files lost before | after | Black files: rasp fmt before | after            |
| ---------------------------------------- | ------------ | --------------------------- | ----- | ----------------------- | ----- | ---------------------------- | ---------------- |
| PyCQA/bandit                             | ed5626eb6027 | 106                         | 97    | -                       | -     | -                            | -                |
| PyCQA/flake8                             | b88c7dea7291 | 0                           | 0     | -                       | -     | -                            | -                |
| PyCQA/pylint                             | efec6cf5d6ee | -                           | -     | 5                       | 5     | -                            | -                |
| aio-libs/aiohttp                         | 8d67a9e4d5ab | 0                           | 0     | 0                       | 0     | -                            | -                |
| buildbot/buildbot                        | cb3c8e872799 | -                           | -     | 188                     | 188   | -                            | -                |
| celery/celery                            | a81ddb86eb84 | 0                           | 0     | -                       | -     | -                            | -                |
| celery/kombu                             | 93f1a752d7d5 | config refused              | 0     | config refused          | 0     | -                            | -                |
| django-oscar/django-oscar                | b2231ba8e6a8 | 21                          | 21    | 52                      | 52    | -                            | -                |
| django/django                            | bb4be85f88aa | 0                           | 0     | 0                       | 0     | 0 lost, 120 new              | 0 lost, 120 new  |
| elastic/elasticsearch-py                 | 731e43f9a2e4 | 2                           | 2     | 1                       | 1     | -                            | -                |
| fabric/fabric                            | ded51893f02c | 0                           | 0     | -                       | -     | -                            | -                |
| falconry/falcon                          | 826d95e8de58 | -                           | -     | -                       | -     | 15 lost, 0 new               | 15 lost, 0 new   |
| geopy/geopy                              | 402cbba8b093 | 3                           | 3     | 0                       | 0     | -                            | -                |
| jazzband/pip-tools                       | 882ff3fd282f | config refused              | 0     | config refused          | 0     | -                            | -                |
| mkdocs/mkdocs                            | 2862536793b3 | -                           | -     | 0                       | 0     | 10 lost, 3 new               | 10 lost, 3 new   |
| nltk/nltk                                | d5e7ca736722 | -                           | -     | 1                       | 1     | -                            | -                |
| HypothesisWorks/hypothesis (old tag)     | 5b48257d48a1 | 1                           | 1     | -                       | -     | -                            | -                |
| aio-libs/aiohttp (old tag)               | 208a4eb6dbf5 | 13                          | 13    | 0                       | 0     | -                            | -                |
| cookiecutter/cookiecutter (old tag)      | 985b9824c5b0 | 0                           | 0     | -                       | -     | 0 lost, 29 new               | 0 lost, 29 new   |
| dask/dask (old tag)                      | 97494ff0d5d9 | 0                           | 0     | 1                       | 1     | -                            | -                |
| encode/httpx (old tag)                   | 35164b7a64fb | 3                           | 3     | 0                       | 0     | -                            | -                |
| encode/starlette (old tag)               | 2b3f5e680509 | 3                           | 3     | 0                       | 0     | -                            | -                |
| encode/uvicorn (old tag)                 | 65ec8d132c37 | 1                           | 1     | 0                       | 0     | -                            | -                |
| huggingface/transformers (old tag)       | 39cb6f58e645 | config refused              | 67    | config refused          | 5     | config refused               | 0 lost, 694 new  |
| jupyterhub/jupyterhub (old tag)          | 95649a3ece85 | 1                           | 1     | -                       | -     | config refused               | 13 lost, 0 new   |
| kedro-org/kedro (old tag)                | 80c0d3a47166 | 6                           | 6     | 2                       | 2     | 5 lost, 18 new               | 5 lost, 18 new   |
| locustio/locust (old tag)                | 93dc3fd9be17 | config refused              | 0     | -                       | -     | 13 lost, 0 new               | 8 lost, 1 new    |
| matplotlib/matplotlib (old tag)          | 9765379ce6e7 | 3                           | 3     | -                       | -     | -                            | -                |
| mitmproxy/mitmproxy (old tag)            | 4511ea7c24a3 | 18                          | 18    | -                       | -     | -                            | -                |
| pallets/click (old tag)                  | 9da166957f58 | 1                           | 1     | -                       | -     | -                            | -                |
| pallets/flask (old tag)                  | 2f0c62f5e6e2 | 0                           | 0     | -                       | -     | -                            | -                |
| pallets/jinja (old tag)                  | 417f822196f6 | 1                           | 1     | -                       | -     | -                            | -                |
| pallets/werkzeug (old tag)               | af160e0b6b7d | 0                           | 0     | -                       | -     | -                            | -                |
| pandas-dev/pandas (old tag)              | f00ed8f47020 | 0                           | 0     | 0                       | 0     | 22 lost, 118 new             | 22 lost, 118 new |
| pydantic/pydantic (old tag)              | fbf8002cefd1 | 6                           | 6     | 0                       | 0     | -                            | -                |
| pydata/xarray (old tag)                  | 12590005f2c3 | 0                           | 0     | 0                       | 0     | -                            | -                |
| pytest-dev/pytest (old tag)              | 3554b833c24f | config refused              | 0     | config refused          | 0     | config refused               | 39 lost, 1 new   |
| python-attrs/attrs (old tag)             | 83d3cd70f90a | -                           | -     | 0                       | 0     | 13 lost, 1 new               | 13 lost, 1 new   |
| python-poetry/poetry (old tag)           | 85993df4fa7b | 2                           | 2     | 0                       | 0     | 162 lost, 0 new              | 162 lost, 0 new  |
| python/mypy (old tag)                    | f5fc579cf07f | 24                          | 24    | -                       | -     | -                            | -                |
| redis/redis-py (old tag)                 | c02d7209be5a | 3                           | 2     | -                       | -     | -                            | -                |
| scikit-learn/scikit-learn (old tag)      | 9b033758ec68 | 0                           | 0     | -                       | -     | 71 lost, 22 new              | 71 lost, 22 new  |
| tox-dev/tox (old tag)                    | c2e2e3441af7 | 1                           | 1     | 0                       | 0     | 2 lost, 7 new                | 2 lost, 7 new    |
| paramiko/paramiko                        | e93073265bd7 | 0                           | 0     | -                       | -     | -                            | -                |
| pennersr/django-allauth                  | a95478684b56 | 0                           | 0     | 0                       | 0     | -                            | -                |
| psf/black                                | f958484d6643 | 0                           | 0     | 0                       | 0     | 0 lost, 19 new               | 0 lost, 19 new   |
| pyinstaller/pyinstaller                  | fc9324166217 | 0                           | 0     | -                       | -     | -                            | -                |
| pyqtgraph/pyqtgraph                      | 3fbfd734ce86 | -                           | -     | 0                       | 0     | 1 lost, 6 new                | 1 lost, 6 new    |
| spyder-ide/spyder                        | 3b4af7988707 | -                           | -     | -                       | -     | 82 lost, 7 new               | 82 lost, 7 new   |
| stripe/stripe-python                     | 5cf9510ea918 | 24                          | 24    | -                       | -     | -                            | -                |
| tornadoweb/tornado                       | e58d19ff023d | 0                           | 0     | -                       | -     | 0 lost, 23 new               | 0 lost, 23 new   |
| wemake-services/wemake-python-styleguide | 9530704d94eb | 0                           | 0     | -                       | -     | -                            | -                |

### JavaScript: ESLint 8 configs

| Project                                       | Commit       | ESLint findings       | lost before | after | of these, rule not named by migrate | extra errors before | after |
| --------------------------------------------- | ------------ | --------------------- | ----------- | ----- | ----------------------------------- | ------------------- | ----- |
| MithrilJS/mithril.js                          | 092989a259f2 | 0                     | 0           | 0     | 0                                   | 271                 | 271   |
| ajaxorg/ace                                   | 2e1b35190636 | 108                   | 11          | 11    | 11                                  | 16                  | 16    |
| caolan/async                                  | 3921e54bd070 | 0                     | 0           | 0     | 0                                   | 24                  | 20    |
| chartjs/Chart.js                              | 75ccd56ecb4f | ESLint does not start | -           | -     | -                                   | -                   | -     |
| django-oscar/django-oscar                     | b2231ba8e6a8 | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| expressjs/express                             | 43fca52d28a4 | 0                     | lint failed | 0     | 0                                   | 0                   | 0     |
| gulpjs/gulp                                   | 61f22dc11bb1 | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| highlightjs/highlight.js                      | 23ca096184f5 | ESLint does not start | -           | -     | -                                   | -                   | -     |
| karma-runner/karma                            | 84f85e7016ef | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| knex/knex                                     | e25d54bcb707 | 0                     | 0           | 0     | 0                                   | 0                   | 1     |
| louislam/uptime-kuma                          | 90ad84f78c9f | 52                    | 52          | 52    | 50                                  | 0                   | 0     |
| metafizzy/isotope                             | 1dd4cd186a59 | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| nightscout/cgm-remote-monitor                 | c6a0d8ed6563 | 80                    | 40          | 40    | 35                                  | 19                  | 3     |
| npm/cli                                       | 7acc37758c66 | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| TryGhost/Ghost (old tag)                      | 9eaada9384b1 | 3                     | 0           | 0     | 0                                   | 0                   | 0     |
| airbnb/enzyme (old tag)                       | 88dae28d8bda | 15                    | 15          | 15    | 15                                  | 0                   | 0     |
| axios/axios (old tag)                         | 008dd9d46616 | 11702                 | 9987        | 9987  | 1247                                | 108                 | 63    |
| babel/babel-loader (old tag)                  | 972985db1e98 | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| docsifyjs/docsify (old tag)                   | a2132c89eabc | 450                   | 450         | 449   | 0                                   | 0                   | 0     |
| emberjs/ember.js (old tag)                    | 6efc59c95912 | ESLint does not start | -           | -     | -                                   | -                   | -     |
| eslint/eslint (old tag)                       | 83cc8a6823d7 | 43                    | 43          | 43    | 43                                  | 0                   | 0     |
| handlebars-lang/handlebars.js (old tag)       | a9a8e4032135 | 2396                  | 2029        | 2029  | 1                                   | 1                   | 1     |
| immutable-js/immutable-js (old tag)           | 2ddb5c235f54 | 1013                  | 495         | 495   | 369                                 | 12                  | 9     |
| import-js/eslint-plugin-import (old tag)      | 6d34c88a91a9 | 688                   | lint failed | 579   | 216                                 | 0                   | 3     |
| jashkenas/underscore (old tag)                | 7054a54d63af | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| jquery/jquery (old tag)                       | 0cc1ad64ab0f | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| moment/moment (old tag)                       | 000ac1800e62 | 2106                  | 1524        | 1521  | 520                                 | 14                  | 0     |
| mrdoob/three.js (old tag)                     | 860af3c01291 | 100036                | 99877       | 99877 | 51                                  | 6                   | 6     |
| mui/material-ui (old tag)                     | 85598e74b85a | ESLint does not start | -           | -     | -                                   | -                   | -     |
| pmndrs/zustand (old tag)                      | 9e8e7d0ebc32 | ESLint does not start | -           | -     | -                                   | -                   | -     |
| ramda/ramda (old tag)                         | c207cf1be650 | 583                   | 9           | 9     | 0                                   | 50                  | 48    |
| react-dates/react-dates (old tag)             | 9acb2a55cc7a | 9                     | 9           | 9     | 3                                   | 0                   | 0     |
| react-grid-layout/react-grid-layout (old tag) | d09b586dfe91 | 118                   | 118         | 118   | 115                                 | 0                   | 0     |
| react-hook-form/react-hook-form (old tag)     | e2038a3b37fd | ESLint does not start | -           | -     | -                                   | -                   | -     |
| reduxjs/redux (old tag)                       | 97a7798e8379 | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| remix-run/react-router (old tag)              | 7a891467987b | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| styled-components/styled-components (old tag) | 14e215811b6f | 176                   | 176         | 176   | 167                                 | 0                   | 0     |
| trpc/trpc (old tag)                           | 97607308fd92 | ESLint does not start | -           | -     | -                                   | -                   | -     |
| typeorm/typeorm (old tag)                     | d7d19e94dc93 | ESLint does not start | -           | -     | -                                   | -                   | -     |
| vercel/swr (old tag)                          | ce95f491c19d | ESLint does not start | -           | -     | -                                   | -                   | -     |
| vuejs/vue (old tag)                           | 612fb8954771 | ESLint does not start | -           | -     | -                                   | -                   | -     |
| webpack/webpack (old tag)                     | 400a0f94ab45 | ESLint does not start | -           | -     | -                                   | -                   | -     |
| reactjs/react-modal                           | e66ab51b65e6 | 276                   | 251         | 248   | 183                                 | 0                   | 0     |
| remy/nodemon                                  | df00a4e46354 | 0                     | 0           | 0     | 0                                   | 0                   | 0     |
| shadcn-ui/ui                                  | 7d685c2bd1f4 | ESLint does not start | -           | -     | -                                   | -                   | -     |

### The other projects

These ran through `rasp init`, `rasp init --ci github` and `rasp config migrate --dry-run`, and many through `rasp hooks migrate`, `rasp doctor` or the comparison of an `eslint.config.js`. Commit: the newest one at the time of the test, looked up afterwards.

Automattic/mongoose 9f2da42c3cdd, Leaflet/Leaflet 462326d476a6, PyCQA/isort 39cbc1ddfde6, Semantic-Org/Semantic-UI 597843ab84d5, SortableJS/Sortable 48b626bbc61a, Supervisor/supervisor abc60468ea4b, asottile/pyupgrade 70a9e6b82ac5, axios/axios 336118113ba9, beetbox/beets c7422d1933b2, benoitc/gunicorn 5ced50eedef4, bevacqua/dragula 09ab978dd550, biomejs/website 6b22ef3653cd, bottlepy/bottle 4bf4816ab208, calcom/cal.com f54cedca20f5, cheeriojs/cheerio c9d97eb76d64, colinhacks/zod 43ef1883df72, cookiecutter/cookiecutter c88fbe921c97, cookiecutter/cookiecutter-django c05a9863250e, dask/dask b1e40047e49b, date-fns/date-fns a9739fb3e538, django-cms/django-cms a6e9244d43ad, django-extensions/django-extensions 9bdf31556675, electron/fiddle f6a0a814b63d, encode/django-rest-framework e95187f0ba20, expressjs/multer 2c380d06cdaa, fabricjs/fabric.js 67290ce58e5f, fastify/fastify 683453c4734e, freeCodeCamp/devdocs ed8394ce3315, freqtrade/freqtrade 6649ba69cc80, getsentry/sentry-python 5b827c434e20, graphql-python/graphene 82903263080b, h5bp/html5-boilerplate 257742f715f4, hexojs/hexo 393c8240319e, hoppscotch/hoppscotch f690151d3f26, jashkenas/underscore 6b47c22d0271, jazzband/django-debug-toolbar 49d535b7651b, jquery/jquery 1bb74a971d61, jshttp/cookie a437ef03993a, kivy/kivy c6d0c282c912, koajs/koa 87a110705c2e, lint-staged/lint-staged ef74d6e77fb0, mapbox/mapbox-gl-js 87e551ad9c0a, markdown-it/markdown-it 3bd0cd70eb91, marshmallow-code/marshmallow 91094c2c2ce0, mochajs/mocha 2276e75ae24b, mozilla/bleach f0355a7af005, mozilla/pdf.js 901028623eab, mozilla/readability ab4027a8b376, nodemailer/nodemailer 90363ad0cb78, pre-commit/pre-commit e2d26b6868e6, pre-commit/pre-commit-hooks 35c228114743, prettier/prettier 021c034ef15a, psf/requests 76dfda3dbbe3, pyca/cryptography d43f0adf1c16, pypa/pip 031a26a7839a, python-telegram-bot/python-telegram-bot 1cfa17daddbc, redis/redis-py c1cf11f90790, reduxjs/redux 82edd722b273, reduxjs/reselect 9bb024cb2b4a, request/request 3c0cddc7c8eb, sanic-org/sanic 5ffc7b371083, scrapy/scrapy 5a327c210739, sequelize/sequelize 80cbfbae761a, serverless/serverless 06864f54e54e, slackapi/bolt-js 659be9df5f45, socketio/socket.io 14be6b2215da, sphinx-doc/sphinx 456bf308c6fd, spotify/luigi 24a1d17e8513, sqlalchemy/sqlalchemy 2f22510e534e, standard/standard 753309b21bfd, t3-oss/create-t3-app 4709861f7e67, t3-oss/t3-env 7d26a645904a, tj/commander.js 6d7d1143f1a6, tox-dev/tox 9b921f9cf49d, tqdm/tqdm 58cfdc637a73, twbs/bootstrap 1ad03a13b2e7, typicode/husky 3f0023dc10d7, unjs/nitro f247103a3b6a, vercel/turborepo be504030ff0b, videojs/video.js 5683a97edcde, wagtail/wagtail 3578701d1742, webpack/webpack a9e5e6e275e1, withastro/astro 828cedfc8053, yargs/yargs c2304a432bc7, zulip/python-zulip-api 65705ebaa615

## Known differences, not changed

- `no-undef` is left out of `eslint:recommended` and named. The version in oxlint is marked unfinished and does not read `/* global */` comments, so it gave hundreds of wrong errors (moment 566, react-modal 126). The official `@oxlint/migrate` leaves it out too. A project that sets `no-undef` itself keeps it.
- `no-implicit-globals` of oxlint also reports CommonJS files named `.js` (271 in mithril.js). The official oxlint 1.98.0 does the same.
- `@typescript-eslint/no-unused-vars` keeps the default of oxlint for catch parameters, which is the one of typescript-eslint 8. With version 7 or older a project sees more findings, never fewer.
- `I` stays selected when isort had settings that ruff does not have (custom sections, other wrapping styles). The report names those settings, and `rasp lint` then reports imports that isort accepted (102 files in django-allauth, 73 in pydantic). Losing the check without a word would be worse.
- ruff's formatter and Black 26.12.0 differ in a few places (blank lines after imports, long assignment targets, implicitly joined strings).
- The preview rules of pycodestyle (E302 and others) stay off and are named.
- ruff also checks `.pyi` and `.ipynb`, which Flake8 does not (tornado, 28 F401), and reports an unused import on the line of the name in imports over several lines.
- A `# noqa` inside a string over several lines is not read by ruff (redis).
- Minified files are left out by oxlint and by rasp; ESLint checks them (axios, moment, react-grid-layout).
- `rasp config migrate` on an `eslint.config.js` needs the installed packages of the project. In 25 of the 126 projects they were missing, and the message says what to do.

## Choices

- `rasp init --pipeline NAME` does not check that the pipeline exists: init is often run before `rasp.toml` is written.
- A nested config is named, not imported. oxlint and ruff both take nested configs, but merging levels of `root`, `extends` and overrides by guess could change the meaning.
- The rules of a biome.json are named, not converted.

- `options-honest` and main (#1007) disagreed about a language in `locales` of `[i18n]` that has no file: the branch stopped with exit code 2, main prints a warning and has a test that forbids the 2. The merge keeps main's warning, and the branch's error for an unknown `source` and for `paths` without a file. src/i18n is not a file of this task; without this change the test `a_configured_locale_without_a_file_is_named` fails for everyone who merges options-honest.

## For others

- Whoever lands options-honest: take the change of src/i18n from the merge of main on this branch, see above.
- src/python_lean.rs has the same history: options-honest needs the `byte_range` that this branch adds.
- src/hooks: `rasp hooks run pre-commit --all-files` in PyCQA/pylint, after `rasp hooks migrate`, stops with `rasp: cannot start sh: Argument list too long (os error 7)`. The list of files is not split.

## Checks

All on Linux, on the merge of main at 0f78158ec (#1007).

| Check                                                                                                                                       | Result                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `cargo fmt --all --check`                                                                                                                   | clean                                                                                                                                                                                                                                                                                                                                                              |
| `cargo clippy --workspace --all-targets -- -D warnings`                                                                                     | clean                                                                                                                                                                                                                                                                                                                                                              |
| `scripts/clippy-elsewhere.py`, for x86_64-pc-windows-msvc and aarch64-apple-darwin                                                          | clean                                                                                                                                                                                                                                                                                                                                                              |
| `cargo nextest run --workspace` as in CI                                                                                                    | 9007 tests, 8909 passed. The 98 others needed official tools that were not installed (Knip, Vulture, oxlint, ruff, ripgrep 16, Prettier), except one about `[i18n]`, see Choices. With the tools in the versions of `.github/actions/parity-tools` and that fix, all 349 tests of those files and of the i18n and config files pass                                |
| `cargo nextest run --no-default-features --bin rasp`                                                                                        | 1114 passed, after a commit that gives `src/python_lean.rs` the `byte_range` that options-honest calls                                                                                                                                                                                                                                                             |
| Every new test with the program from before                                                                                                 | fails                                                                                                                                                                                                                                                                                                                                                              |
| `config_migrate` whole, and the new tests of `doctor_cli`, `pipelines` and `rule_ids`, 30 times each, 8 at once on 4 cores beside a compile | 120 of 120 runs passed                                                                                                                                                                                                                                                                                                                                             |
| Tests that take a permission away, as a user that is not root                                                                               | `honest_files` 26 of 26, and `ci_unchecked`, `fmt_unchecked`, `hostile_trees`, `left_files_fail`, `lint_locked_folder`, `mcp_unread`, `unchecked_files`, `unsaved_fixes` and others pass. The Rust tests, `daemon` and one test each of `ci_import` and `hard_links` could not run there: that user had no cargo, no CA file and no right to write to `target/tmp` |
| `scripts/bench.py count --limit 3` against main                                                                                             | no command above the limit; the largest are `lint warm` +1.3% and `check cold` +0.1%, the binary grows by 0.1%                                                                                                                                                                                                                                                     |
| Each fix commit alone                                                                                                                       | compiles (`cargo check` on each of the 26)                                                                                                                                                                                                                                                                                                                         |

`cargo test --workspace --doc` finds no doc tests and passes. `rasp --deny-warnings` and `rasp fmt --check` on this repository find nothing.

## What could not be tried

- 12 of the 45 ESLint projects use a parser or a config that does not start without the packages of the project, so only the migration was read there, not the findings.
- macOS and Windows. Their code was only linted from Linux.
- `rasp doctor` with signed packs from the network in every version; the built-in packs were used.
- Turborepo has no command in this area: `rasp init` and `rasp migrate` do not read turbo.json.

FIX READY 759dbfedf1287f27e18b87a5f16b7db1ac57aae2
