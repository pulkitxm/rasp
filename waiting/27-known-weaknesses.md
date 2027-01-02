# known-weaknesses

Planned for 0.3.0, released earlier if it is proven in time. rasp names dependencies with known weaknesses, in place of npm audit, bun audit, pnpm audit, yarn audit, cargo audit, pip-audit, govulncheck's list of modules and osv-scanner (Apache 2.0).
1. Read the lockfiles that rasp knows already (src/ and crates for deadcode, licences and the cache) and the missing ones, each with exact versions, for the whole workspace.
2. Ask the public database OSV (api.osv.dev, querybatch), nothing else; only names and versions of public packages are sent, never the project's name, path or private packages (own registry, workspace packages, git and path dependencies). The docs say exactly what is sent. Answers are kept in rasp's cache with an age; --offline uses only them. No network: said clearly, with its own exit code, never "clean".
3. Output: package, version, weakness, severity, first repaired version, and the chain of dependencies that brings it in; JSON and SARIF as the other commands. Settings in rasp.toml: lowest severity that fails, exceptions with a reason and an end date, leave out development dependencies.
4. Compare with npm audit, cargo audit, pip-audit and osv-scanner on 60 public projects: missing, added, time. Every difference explained. Tests use a small local server with made-up answers. A docs page.
