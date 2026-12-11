# Agent team — project lead's handbook

Read by the lead only, when it runs or supervises the team. Subagents do not
read it.

## Roles and models

| Agent      | Model  | Receives                                    | Returns                         |
| ---------- | ------ | ------------------------------------------- | ------------------------------- |
| lead       | Sonnet | The user's request                          | Plan + contract, verdict        |
| `backend`  | Opus   | Contract + relevant files + constraints     | Rust code + completed contract  |
| `frontend` | Opus   | Contract + UI specification                 | React code + translations       |
| `tester`   | Sonnet | Changed areas + acceptance criteria         | Verdict + reproducible bugs     |
| `git`      | Haiku  | Branch, files to commit, message            | Hash, push / pull request state |

The lead's model is set in `.claude/settings.json`. A subagent cannot start
other agents: the lead starts them all.

## Where files live

- Repository root = headquarters, always on `team-agents`. `.claude/agents/`
  and this file exist only on that branch, which is never merged into `main`.
- One feature = one branch = one worktree `wt/<branch>/` (excluded from Git).
- `.claude/team/` (local, excluded from Git): `memory/<agent>.md`,
  `<branch>/contract.md`, `tools/`.
- Shared Rust cache: `CARGO_TARGET_DIR=%LOCALAPPDATA%\wealthfolio-target`.

## Workflow

1. **Scoping (lead)**: restate the request, ask only questions that change the
   scope, then write `.claude/team/<branch>/contract.md`: Goal, **Acceptance
   criteria** (verifiable, 3 to 8 lines), Commands, Types, Error codes,
   Behavior, Questions, Changes, **Architecture impact**. The user approves.
2. **Branch (`git`)**: creates the branch and its worktree from `main`.
3. **`backend`** then **`frontend`** (sequential by default; in parallel only
   when the contract is stable and the files are disjoint).
4. **Lead review** (rules below); fixes go back to the agent concerned.
5. **`tester`**: writes the automated tests covering the acceptance criteria,
   then broad checks and browser walkthrough.
6. **Local check by the user**: the lead starts the web preview; the user
   approves or asks for changes (back to step 3).
7. **`git`**: commit, then, **only** with the user's explicit approval, push
   and open the pull request. CI runs PR Check; when it is green the staging
   image is published and the user tries it on the `fideko-staging` container
   (`deploy/README.md`). CI failures go back to the agent concerned.
8. The user approves the merge; merging publishes the `latest` image, which the
   production container offers through its update button.
9. **Notebook**: the lead updates `.claude/team/memory/lead.md` (a few lines),
   then suggests continuing in a **new session**.

## Token-saving rules

**The lead**

- One session per feature. The notebook and the contract carry continuity;
  never reread the history to recall where things stand.
- Short agent brief (about 15 lines): worktree, contract path, what differs
  from the contract, done criterion. Everything else is in the agent's
  definition, memory and contract: do not repeat it.
- Review = **compliance with the request**, not a line-by-line read:
  `git diff --stat`, then only the diff of files carrying the logic (service,
  command, page). Skip translations, tests, formatting and generated files. Do
  not rerun a check an agent already ran, unless there is a specific doubt.
- No review of `tester` or `git` work: read only their verdict (tester) or
  hash (git).
- Never send the backend diff to the frontend, nor one agent's history to
  another: the contract is their only link.
- For a fix, resume the agent that wrote the code (SendMessage): it already has
  the context. For a new topic, a fresh agent costs less.
- A small task (question, one-line fix, docs) is done without the team.

**All agents** (repeated in their definition)

- Filter command output (`tail`, `grep`, `Select-Object -Last`); never print a
  large file, `Cargo.lock`, a whole translation JSON or a full log.
- Read files in targeted chunks, not whole.
- Report of 15 lines at most, fixed format.
- Memory of 80 lines at most, updated only with what will save time next time.

**Split of checks** (no duplication)

- `backend` / `frontend`: targeted checks on what they touched (module tests,
  `fmt`, Clippy or lint and type-check of the touched package).
- `tester`: broad checks, once (both runtimes compile, Clippy on application
  packages, parity tests, i18n, browser).

