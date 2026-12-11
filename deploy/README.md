# Deploying Fideko on the home server

How a change travels from a branch to the Fideko running at home, and how to set
up the server side once (Docker VM managed with Portainer).

## Delivery flow

1. A feature is built on its own branch and tried locally (`pnpm dev:web`).
2. Once it looks right, the branch is pushed and a pull request to `main` is
   opened. GitHub Actions runs **PR Check** (lint, types, frontend and Rust
   tests, formatting, translations).
3. When every check is green, the **Docker image (staging)** job builds the
   server image, smoke-tests it and publishes it as
   `ghcr.io/rubantome/fideko:staging` (also `:pr-<number>` and `:sha-<commit>`).
4. The `fideko-staging` stack picks it up: open staging, click **Update now** in
   the update dialog (or **Check for Updates** in the settings), and try the
   feature.
5. Merging the pull request builds `ghcr.io/rubantome/fideko:latest`. The
   production Fideko then shows **New update available**; **Update now**
   installs it. Data stays in the `fideko-data` volume, and the server backs the
   database up before running any migration (see
   [backups](../docs/self-host/backups.md)).

### How the update check works

After publishing an image, CI moves the git tag `image-latest` (from `main`) or
`image-staging` (from a pull request) to the commit it built. Each image knows
its own commit (`FIDEKO_BUILD_SHA`). The server compares the two through the
public GitHub API (at most once an hour) and, when they differ, offers the
update. **Update now** asks the stack's updater (a
[Watchtower](https://github.com/nicholas-fedor/watchtower) container) to pull
the image and recreate the Fideko container; the page reloads when the new
version answers. Images built locally carry no commit and never offer updates.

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

Docker Compose treats `$` as the start of a variable, hence `$$`. After
deploying, check _Containers > fideko > Inspect > Env_: the hash must read
`$argon2id$v=19$...` with single `$`.

_Deploy the stack_, then open the address above and log in.

### 3. Create the staging stack

Same steps with the name `fideko-staging` and
[`portainer/fideko-staging.yml`](portainer/fideko-staging.yml). Use its own
values: a **different** master key (its data is separate), the staging address
(`http://<vm-ip>:8089`) for `WF_CORS_ALLOW_ORIGINS`, and optionally
`FIDEKO_STAGING_PORT`. Its volume starts empty; to try a feature on real data,
restore a production backup there (see [backups](../docs/self-host/backups.md)).

The staging image exists only after a first pull request has passed its checks.

## Troubleshooting

- **The update button is missing** (only _View Changelog_): `WF_UPDATER_URL` /
  `WF_UPDATER_TOKEN` are not set on the Fideko container.
- **"The updater rejected the token"**: `FIDEKO_UPDATER_TOKEN` differs between
  the two containers of the stack; fix it and redeploy the stack.
- **The update never finishes**: look at the logs of `fideko-updater` in
  Portainer. Pulling needs the package to be public (see above).
- **Manual update without the button**: Portainer _Stacks > fideko > Editor >
  Update the stack_ with _Re-pull image_ enabled. Data is kept the same way.
