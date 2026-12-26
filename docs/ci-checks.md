# CI checks and test artifacts

## Pull requests

Pull requests run basic checks only, chosen from the changed files, so that a
merge does not wait long. All of them report to **Build Status**, which `main`
requires.

| Check                | Runs when               | What it does                                                            |
| -------------------- | ----------------------- | ----------------------------------------------------------------------- |
| Changes and security | always                  | Selects the checks; refuses new dependencies with known vulnerabilities |
| Interface            | the interface changes   | Translations, design rules, formatting, lint, types, production build   |
| Interface tests      | the interface changes   | The unit tests that the change affects                                  |
| Rust                 | the server or crates do | Formatting, Clippy and tests, without the desktop app                   |
| PR conventions       | always                  | Title and branch name (see [`CONTRIBUTING.md`](../CONTRIBUTING.md))     |

Once they are green, the **Release** workflow builds, smoke-tests and publishes
the `staging` image; merging does not wait for it. See
[`deploy/README.md`](../deploy/README.md).

These do not run on pull requests. Start them from Actions before merging a
change that touches their area:

- **Desktop build**, **Build Mobile**: nothing else compiles the Tauri app;
- **Native secret store**, **Server secret store**, **HTTP client policy**;
- the Playwright suites, locally: see [`e2e/README.md`](../e2e/README.md).

## Full mobile builds

**Build Mobile** runs only when manually launched from Actions. It runs the
reusable Android release APK build, plus iOS device compilation and a full
unsigned debug simulator archive. It uploads test artifacts for seven days and
creates no GitHub release. These are build validations, not store publication.
The simulator archive does not run on physical iPhones.

The cache-warming workflow runs on selected `main` pushes, weekly, or manually.

## Validate a release without publishing

Push the changes to a branch, then manually run both **Desktop build** and
**Release** from **Actions → Run workflow**, selecting that branch. You can also
use the CLI (replace `your-branch` with the branch containing these workflow
changes):

```sh
gh workflow run desktop-build.yml --ref your-branch
gh workflow run release.yml --ref your-branch
gh run list --workflow desktop-build.yml --branch your-branch --limit 5
gh run list --workflow release.yml --branch your-branch --limit 5
gh run watch RUN_ID --exit-status
```

Watch each run ID. **Desktop build** validates all six desktop targets plus the
Linux server tarball, including the Debian 13 smoke test. Signing and macOS
notarization still run, so the repository's usual release secrets are required.
Successful manual runs retain desktop packages and the server tarball/checksum
as Actions artifacts for seven days. **Release** builds and smoke-tests the
Docker image; its publish steps are expected to be skipped.

For refs containing these updated workflows, manual runs never create a tag or
GitHub release and never push registry images. Only a merge into `main` (or a
green pull request, for `staging`) publishes.

**Do not select an older release tag for validation.** GitHub runs the workflow
version stored at the selected ref. Tags created before these guards retain the
old workflows, which can publish Docker images or upload and replace release
assets even when launched manually. Use the updated branch, or `main` after
these changes are merged.

These validation runs exercise builds, signing, packaging, and smoke tests; they
do not verify GitHub release uploads or Docker registry publication permissions.
For PR validation, also check **PR Check** and any selected compatibility
workflows. Mobile packages can be validated separately using **Build Mobile**.

To run the focused regression checks locally:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s .github/scripts -p 'test_*.py'
docker build -t wealthfolio-smoke:local .
python3 .github/scripts/encryption_smoke.py --image wealthfolio-smoke:local
```

For an extracted Linux AMD64 server package, use
`python3 .github/scripts/encryption_smoke.py --package /absolute/path/to/package`.
Both smoke modes require Docker and use disposable containers and data volumes.
They check portable export/restore, persistence, encryption conversion, and
wrong-key rejection when a profile database is opened. A healthy HTTP listener
alone does not prove a database key is valid because profiles open lazily.

## Downloadable test packages

Once merged into the default branch, select a workflow under **Actions → Run
workflow**, choose the branch, and download from the completed run's
**Artifacts** section. Downloads include the source commit in their artifact
names and expire after seven days. These workflows create no tag or GitHub
release.

| Manual workflow                    | Artifact                                                    |
| ---------------------------------- | ----------------------------------------------------------- |
| Build Android APK                  | Release-mode ARM64 APK, signed with a temporary test key    |
| Build Linux Packages               | Release-mode x64 AppImage and `.deb`, built on Ubuntu 24.04 |
| Build Windows Installer (existing) | ARM64 or x64 NSIS installer, optionally Authenticode-signed |
| Build Mobile                       | Android test APK and unsigned iOS simulator archive         |

Android APKs cannot update store installs or APKs from another run because each
run uses a different test signing key. Use a test device or emulator;
uninstalling an existing install deletes its local app data. The key is not
uploaded. These APKs are for sideload testing, not store distribution.

Linux test packages disable updater artifact signing and require a compatible
system with the runtime libraries. Android and Linux use the repository's
existing Connect variables and require no production signing secrets.

## Windows code signing

Windows release jobs Authenticode-sign the app, NSIS and MSI installers through
Azure Artifact Signing. Tauri runs `.github/scripts/windows-signing.ps1` as its
`signCommand`, so signatures are applied before updater `.sig` files are made;
re-signing a release asset afterwards breaks its updater signature.

The jobs use the `windows-signing` GitHub environment. Its variables are
`AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `ARTIFACT_SIGNING_ENDPOINT`,
`ARTIFACT_SIGNING_ACCOUNT`, and `ARTIFACT_SIGNING_PROFILE`. There is no client
secret: the Entra app's federated credential trusts the subject
`repo:wealthfolio@183885451/wealthfolio@806618581:environment:windows-signing`.
The repository uses GitHub's immutable OIDC subjects, which include the owner
and repository IDs, so a recreated credential must use this exact value. A
Windows release fails if signing is not configured or an installer is not
validly signed.

To test signing from a branch, allow the branch in the environment's deployment
rules, then run **Build Windows Installer** with **sign** checked. Artifact
Signing identity validation expires; Azure emails reminders 60 days ahead.
