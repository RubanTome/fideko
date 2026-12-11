# CLAUDE.md

The project's technical rules (architecture, commands, validation, code review)
live in `AGENTS.md` and apply in full:

@AGENTS.md

## Project context

- Fideko is a personal continuation of Wealthfolio, hosted at `RubanTome/fideko`
  (remote `origin`).
- The original project (`afadil/wealthfolio`) is upstream. **Never open a pull
  request or issue on it, and never push anything to it.**
- Goal: adapt the app to the owner's needs by adding, removing and changing
  features (see "Planned features" below).
- **Everything in the repository and on GitHub is in English**: code, comments,
  commits, pull requests, documentation, branch names.

## Git workflow

- `main` is the integration branch: everything is merged there.
- **Never develop directly on `main`.** Each feature gets its own branch from an
  up-to-date `main`, with a short English name describing it (e.g. `chart`).
  Only exception: a commit touching nothing but `CLAUDE.md` may go on `main`.
- When a feature is ready and approved by the owner, it is merged into `main`
  through a pull request.
- Commit messages follow Conventional Commits, like the existing history
  (`feat(scope): ...`, `fix(scope): ...`).
- Pull requests target **only `main` of `RubanTome/fideko`**; always pass the
  repository and base explicitly:

  ```sh
  gh pr create --repo RubanTome/fideko --base main --head <branch>
  ```

- Never merge a pull request without the owner's explicit approval.

## Delivery (CI/CD)

Each feature goes through these steps (details in `deploy/README.md`):

1. Built on its branch, with automated tests for its acceptance criteria.
2. Run locally (`pnpm dev:web`) for the owner to check; fixes until approved.
3. Only then: push and open the pull request. PR Check runs on GitHub; fix until
   green. `main` requires the **Build Status** check.
4. Green checks publish `ghcr.io/rubantome/fideko:staging`; the owner tries it
   on the `fideko-staging` container of the home server.
5. Merge on the owner's approval publishes `:latest`; the production container
   offers it through the in-app update button (data volume kept).

## Planned features

| Branch                | Type | Description                                                                                             | Status |
| --------------------- | ---- | ------------------------------------------------------------------------------------------------------- | ------ |
| `interactive-brokers` | Add  | Direct, read-only import from Interactive Brokers (Flex Web Service, token + Query ID), no intermediary | Merged |

Ideas for later: Binance, bank account (same principle: direct, read-only
connection, no intermediary).
