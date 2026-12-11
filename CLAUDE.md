# CLAUDE.md

The project's technical rules (architecture, commands, validation, code review)
live in `AGENTS.md` and apply in full:

@AGENTS.md

## Project context

- Fideko is the user's personal continuation of Wealthfolio, hosted at
  `RubanTome/fideko` (remote `origin`, public, no longer a GitHub fork).
- The original project (`afadil/wealthfolio`) is upstream. **Never open a pull
  request or issue on it, and never push anything to it.**
- Goal: adapt the app to the user's needs by adding, removing and changing
  features.
- **Everything in the repository and on GitHub is in English**: code, comments,
  commits, pull requests, documentation, branch names. The user chats in
  French; answer in French.

## Git workflow

- `main` is the integration branch: everything is merged there.
- **Never develop directly on `main`.** Each feature gets its own branch from an
  up-to-date `main`, with a short English name describing it (e.g. `chart`).
  Only exception: a commit touching nothing but `CLAUDE.md` may go on `main`.
- Commit messages follow Conventional Commits, like the existing history
  (`feat(scope): ...`, `fix(scope): ...`).
- Pull requests target **only `main` of `RubanTome/fideko`**; always pass the
  repository and base explicitly:

  ```sh
  gh pr create --repo RubanTome/fideko --base main --head <branch>
  ```

- Never merge a pull request without the user's explicit approval.

## Agent team

- The main session is the **project lead**. At the start of each session it
  reads `.claude/team/memory/lead.md` (state, decisions, next step); it reads
  `.claude/team.md` (workflow, token-saving rules) only when it runs or
  supervises the team.
- The repository root **always** stays on the `team-agents` branch: never
  switch branches there. Each feature lives in `wt/<branch>/`.
- Subagents (`.claude/agents/`) need neither file: their own definition, their
  memory and the contract are enough.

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
