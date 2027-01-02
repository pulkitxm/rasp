# Hosts, merges and keys

## Hosts

`recipe` is `cloudflare-workers` or `cloudflare-pages`. Both use the wrangler in the lock file of the project. For every other host, `run` takes any command. It has no keyboard, so a tool that asks a question fails. Write the name of a secret into the command, never its value.

```toml
[deploy.docs]
recipe = "cloudflare-pages"
args = ["dist", "--project-name", "shop-docs"]
before = ["install", "build"]
env_file = ".env.deploy"
needs_env = ["CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"]

[deploy.vercel]
before = "ci"
run = 'npm exec --no -- vercel deploy --prod --yes --token="$VERCEL_TOKEN"'
rollback = 'npm exec --no -- vercel rollback --yes --token="$VERCEL_TOKEN"'
env_file = ".env.deploy"
needs_env = ["VERCEL_TOKEN", "VERCEL_ORG_ID", "VERCEL_PROJECT_ID"]

[deploy.netlify]
before = "ci"
run = "npm exec --no -- netlify deploy --prod --dir=dist"
env_file = ".env.deploy"
needs_env = ["NETLIFY_AUTH_TOKEN", "NETLIFY_SITE_ID"]

[deploy.api]
before = "ci"
run = "flyctl deploy --remote-only"
env_file = ".env.deploy"
needs_env = "FLY_API_TOKEN"
check = { url = "https://example.com/health", timeout = 120 }

[deploy.server]
before = "ci"
run = 'rsync --archive --compress --delete dist/ "$DEPLOY_HOST:/srv/www/shop/"'
env_file = ".env.deploy"
needs_env = "DEPLOY_HOST"
```

Without a `rollback`, and with `cloudflare-pages`, going back deploys the last good commit again from a clean checkout, which has no installed packages. So `before` needs a task that installs: `run = "npm ci"` with `setup = true`. `rasp deploy --dry-run` says so when it is missing.

## A check that knows the new version

Right after a deployment the old version may still answer. Let the page say which commit it is:

```toml
[tasks.build]
run = "npm run build && git rev-parse HEAD > dist/version.txt"
cache = false

[deploy.site]
before = "build"
recipe = "cloudflare-workers"
check = { url = "https://example.com/version.txt", text = "{commit}" }
```

## After each merge

```toml
[[hooks.post-merge.commands]]
name = "deploy"
run = "rasp deploy --if-new"
```

`rasp deploy --if-new` does nothing and exits `0` when the commit is out already or was taken back. The hook runs after `git merge` and `git pull` on this machine, but not after a squash, a merge with conflicts or a pull that rebases local commits, for which git has `post-rewrite`. A merge on GitHub starts no hook: `rasp deploy --follow` stays open, looks at the branch every minute and deploys each new commit from a clean checkout. Start it only when the user wants that, because it runs until it is stopped.

## Keys of `[deploy.<name>]`

| Key               | Default                    | Meaning                                                                          |
| ----------------- | -------------------------- | -------------------------------------------------------------------------------- |
| `recipe` or `run` | none, one is required      | What puts it out                                                                 |
| `args`            | none                       | More arguments for the `recipe`                                                  |
| `before`          | none                       | Task or pipeline that must pass first, or a list of them                         |
| `env_file`        | none                       | Files with the secrets, which git must ignore                                    |
| `needs_env`       | none                       | Names that must be set. rasp prints their values as `***`                        |
| `env`             | none                       | Variables that are no secret                                                     |
| `branch`          | `"main"`                   | Branch it may go out from, `"*"` for any                                         |
| `clean`           | `true`                     | Refuse changes that are not committed                                            |
| `check`           | none                       | `url`, `status`, `text` and `timeout` in seconds                                 |
| `rollback`        | the last good commit again | Command that goes back. The recipe `cloudflare-workers` uses `wrangler rollback` |
| `agents`          | `false`                    | Whether coding agents may start it                                               |
| `cwd`, `shell`    | the project, `sh`          | Where and with what the command runs                                             |

What is out is stored in this clone. rasp does not know of a deployment from another machine.
