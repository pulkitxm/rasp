# local-ci-of-real-projects

Base: origin/settings-with-all-reviews. People use rasp so that the checks of their CI run on their own machine with one command. Take 50 public repositories with GitHub workflows of different kinds (libraries, web apps, monorepos, Python, Go, Rust, Ruby, PHP), and use rasp ci import and the pipelines of rasp.toml as the docs say.

1. What of each workflow is taken over rightly, what is left out, and does rasp say so clearly? A step that is dropped without a word is a fault.
2. Run the imported checks where they work offline or with public packages, and compare the outcome with the last public run of that commit: green and red must agree, for the same reason.
3. Break each project once (a type error, a failing test, a wrong format): rasp must end red. Green there is the most serious fault.
4. Order, parallel work, needs, conditions, matrix, environment files, services, artifacts, working directories, shells, time limits.
5. The docs page for this, step by step, as somebody who has never seen rasp.
Repairs one commit each, with a test.
