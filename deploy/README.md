# Deploying Fideko on the home server

How a change travels from a branch to the Fideko running at home, and how to set
up the server side once (Docker VM managed with Portainer).

## Delivery flow

1. A change is built on its own branch, named by type (`feat/...`, `fix/...`),
   and tried locally (`pnpm dev:web`).
2. The branch is pushed and a pull request to `main` is opened. GitHub Actions
   runs **PR Check** (lint, types, frontend and Rust tests, formatting,
   translations) and **PR conventions** (title and branch name). See
   [CONTRIBUTING.md](../CONTRIBUTING.md).
3. When every check is green, the **Docker image (staging)** job builds the
   server image, smoke-tests it and publishes it as
   `ghcr.io/rubantome/fideko:staging` (also `:pr-<number>` and `:sha-<commit>`).
4. The `fideko-staging` stack installs it **on its own** within about two
   minutes (its updater checks for a new `:staging` image every 2 minutes).
   Reload staging and try the feature. Every new push to the pull request goes
   through the same steps, so staging always runs the newest green build.
5. The pull request is squashed into one commit on `main`; its branch is kept.
   That builds a new **release**: the image `ghcr.io/rubantome/fideko:latest`
   (also `:<version>`, e.g. `:1.3.0`), the git tag `v<version>` and a GitHub
   release listing the merged pull requests. The production Fideko then shows
   **New update available** with that version and its notes; **Update now**
   installs it. Production never updates by itself. Data stays in the
   `fideko-data` volume, and the server backs the database up before running any
   migration (see [backups](../docs/self-host/backups.md)).

### Versions

Every image built from `main` is a release numbered `MAJOR.MINOR.PATCH`
([Semantic Versioning](https://semver.org)), starting at `1.0.0`. CI picks the
number from the [Conventional Commits](https://www.conventionalcommits.org)
merged since the previous release
([`next_version.py`](../.github/scripts/next_version.py)):

| Merged since the last release                             | Example            | Next version      |
| --------------------------------------------------------- | ------------------ | ----------------- |
| only fixes, chores, docs, refactors...                    | `fix(ui): align`   | `1.2.3` → `1.2.4` |
| at least one `feat`                                       | `feat(chart): ...` | `1.2.3` → `1.3.0` |
| a breaking change (`feat!:` or a `BREAKING CHANGE:` line) | `feat(api)!: ...`  | `1.2.3` → `2.0.0` |

Changes that leave the app as it is (`*.md`, `docs/`, `deploy/`, `e2e/`,
`.github/`) build no image and make no release; their commits count towards the
next one. The version shows in _Settings > About_; a staging build shows the
release it builds on and its pull request, e.g. `1.3.0+pr.7`. The list of
releases is on the repository's _Releases_ page.

Fideko numbers its own releases; the `3.x` versions in `Cargo.toml` and
`package.json` are the Wealthfolio base and are left as they are.

### How the update check works

Each image knows its version (`FIDEKO_VERSION`) and commit (`FIDEKO_BUILD_SHA`).
At most once an hour, through the public GitHub API, the server asks:

- **production** (`WF_UPDATE_CHANNEL=latest`): the newest GitHub release. A
  higher version than its own is offered as an update.
- **staging** (`WF_UPDATE_CHANNEL=staging`): the commit of the git tag
  `image-staging`, which CI moves to each pull request it publishes. A different
  commit is offered as an update.

**Update now** asks the stack's updater (a
[Watchtower](https://github.com/nicholas-fedor/watchtower) container) to pull
the image and recreate the Fideko container; the page reloads when the new
version answers. Images built locally carry no version or commit and never offer
updates.

### Why each stack has an updater container

A container cannot replace itself: something outside it has to pull the new
image and recreate it, with the same volume and settings. That is the updater's
only job, and it needs access to Docker for it. Each stack has its own so that
it only ever touches its own Fideko container (`WATCHTOWER_SCOPE`):

- in **production** it acts only when you click **Update now**;
- in **staging** it also checks for a new image every 2 minutes, so green pull
  requests arrive without clicking.

## One-time GitHub setup

- **Package visibility.** After the first image is published, open the
  repository's _Packages > fideko > Package settings_ and set the visibility to
  **Public**, so the server pulls without credentials. The image contains the
  compiled app only, never data.
- **Merge protection.** The `main` branch requires the **Build Status** check,
  so a pull request cannot be merged while a check fails.

## One-time server setup

### 1. Generate the secrets

On the Docker VM (SSH or Portainer console):

```sh
# Master key (WF_SECRET_KEY) and updater token (FIDEKO_UPDATER_TOKEN)
openssl rand -base64 32
openssl rand -hex 32
# Password hash (WF_AUTH_PASSWORD_HASH): replace MY_PASSWORD
docker run --rm alpine sh -c "apk add -q argon2 && printf '%s' 'MY_PASSWORD' | argon2 \"\$(head -c 12 /dev/urandom | base64)\" -id -e"
```

Store the master key in a password manager: the database and the stored broker
tokens are encrypted with it, and they cannot be read without it.

### 2. Create the production stack

Portainer: _Stacks > Add stack_, name `fideko`, _Web editor_: paste
[`portainer/fideko.yml`](portainer/fideko.yml). Under _Environment variables_
add:

| Name                    | Value                                                           |
| ----------------------- | --------------------------------------------------------------- |
| `WF_SECRET_KEY`         | the base64 master key                                           |
| `WF_AUTH_PASSWORD_HASH` | the `$argon2id$...` hash, every `$` written `$$`                |
| `WF_CORS_ALLOW_ORIGINS` | the address you open Fideko at, e.g. `http://192.168.1.20:8088` |
| `FIDEKO_UPDATER_TOKEN`  | the hex updater token                                           |
| `FIDEKO_PORT`           | optional, host port (default `8088`)                            |
| `WF_SIGNUP_ENABLED`     | optional, `false` refuses new accounts (default `true`)         |

Docker Compose treats `$` as the start of a variable, hence `$$`. After
deploying, check _Containers > fideko > Inspect > Env_: the hash must read
`$argon2id$v=19$...` with single `$`.

_Deploy the stack_, then open the address above and create an account.

**User accounts.** Each person has their own username, password and data. Nobody
can open or reset somebody else's account: keep the recovery code shown at
sign-up. The password behind `WF_AUTH_PASSWORD_HASH` no longer opens the app; it
only proves that you own data from before accounts existed. In that case choose
_Link my existing data to an account_ on the sign-in page **instead of**
creating an account. Once everybody has theirs, set `WF_SIGNUP_ENABLED` to
`false`.

### 3. Create the staging stack

Same steps with the name `fideko-staging` and
[`portainer/fideko-staging.yml`](portainer/fideko-staging.yml). Use its own
values: a **different** master key (its data is separate), the staging address
(`http://<vm-ip>:8089`) for `WF_CORS_ALLOW_ORIGINS`, and optionally
`FIDEKO_STAGING_PORT`. Its volume starts empty; to try a feature on real data,
restore a production backup there (see [backups](../docs/self-host/backups.md)).

The staging image exists only after a first pull request has passed its checks.

Staging runs the **most recent** green pull request. With several pull requests
open at once, the last one to pass its checks wins. To stay on one of them, add
the variable `FIDEKO_STAGING_TAG` = `pr-<number>` (e.g. `pr-7`) and update the
stack; remove it to follow every pull request again.

## Troubleshooting

- **The update button is missing** (only _View Changelog_): `WF_UPDATER_URL` /
  `WF_UPDATER_TOKEN` are not set on the Fideko container.
- **"The updater rejected the token"**: `FIDEKO_UPDATER_TOKEN` differs between
  the two containers of the stack; fix it and redeploy the stack.
- **The update never finishes**: look at the logs of `fideko-updater` in
  Portainer. Pulling needs the package to be public (see above).
- **Manual update without the button**: Portainer _Stacks > fideko > Editor >
  Update the stack_ with _Re-pull image_ enabled. Data is kept the same way.
- **Go back to an earlier version**: in the stack editor, replace
  `fideko:latest` with the version, e.g. `fideko:1.2.0`, and update the stack. A
  version that ran a migration cannot always read the database of an older one:
  restore the backup taken before that migration if the older version refuses to
  start. Put `latest` back to follow new releases again.
