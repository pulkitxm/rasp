---
name: rasp-deploy
description: Deploy a project with rasp deploy, see what is out, go back after a bad release, or describe a deployment in rasp.toml. Use when asked to deploy, ship, publish a site or roll back in a project with rasp, or to set up a deployment to Cloudflare, Vercel, Netlify, Fly.io, Docker or a server.
---

# Deployments

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

Deploy only when the user or the rules of the project ask for it. Never run wrangler or another tool of the host yourself: then nothing is checked.

## 1. Look

```sh
rasp deploy --list
rasp deploy --status
rasp deploy --dry-run
```

The plan names the commit, the secrets and the way back, and exits `1` with the reason when it would not start. When it ends with `is not started by agents`, ask the user to start it. With several deployments, add the name: `rasp deploy site --dry-run`.

## 2. Deploy

```sh
rasp deploy
```

- Exit `0`: it is out, and its `check` passed. Without a `check`, say that nobody looked whether it works.
- Exit `1`: a step failed. When a task before it failed, nothing went out: repair the cause. When the check failed, the broken version is live: tell the user at once.
- Exit `2`: it was refused and nothing ran, because of changes that are not committed, another branch, a missing secret, or a table that agents may not start.

Never set `agents = true`, `clean = false` or another `branch` to get past a refusal, and do not weaken the `check`. Tell the user.

## 3. Go back

```sh
rasp deploy --rollback
```

It puts the last good release out again and checks it. After a failed check, offer it.

## Describe a deployment

`rasp init` may print a table to start from.

```toml
[deploy.site]
description = "The shop, on Cloudflare Workers"
before = "ci"
recipe = "cloudflare-workers"
env_file = ".env.deploy"
needs_env = ["CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"]
check = { url = "https://example.com/", text = "Welcome to the shop" }
```

- Name the secrets in `needs_env`. The user writes the values there. Add it to `.gitignore`: rasp refuses a file that git tracks. Never open, print or commit it.
- Add a `check` with a text of the working page.
- Commit the table first. What goes out is a commit of `main`, or of the `branch` you name.
- Agents may start it only with `agents = true`. Let the user decide that.
- Take the deploy job out of the hosted CI.

For other hosts, merges and every key, read [hosts.md](references/hosts.md).
