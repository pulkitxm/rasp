# Two branches for 0.2.0, finished (CNB8)

Work in progress.

- **Update from 0.1.9, 0.1.10 and 0.1.11** goes to `wip-upgrade-to-0-2-0-5-done`, later `upgrade-to-0-2-0-5-done`. It stands on `settings-with-all-reviews`, with its repairs as single commits. The whole test suite runs on it now; real projects are being compared with all three versions.
- **Type checks** are finished by the session of `rows-finished-b-7`. Three repairs of this session are in its branch already. This branch stands on its state a22ae70b and holds one about the cost of the look for replaced Rust files and sixteen more about the keys of cached tasks: PHPStan files outside of the task, `vendor-dir`, PHP behind a Makefile, the C library of npm packages, conditions in yarn.lock, `yarn install --production`, Yarn Plug'n'Play in a fresh checkout, `bun install`, and environments that the settings of mypy and pyright name, generated types, and shared configs of tsc and pyright. Their tests ran on an earlier state, on this one they are still to run.
