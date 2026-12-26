# Contributing to Fideko

Fideko is a personal continuation of
[Wealthfolio](https://github.com/wealthfolio/wealthfolio). Bugs and ideas that
concern the original app belong there.

## Workflow

`main` always holds the latest working version: it is what production runs.
Nothing is developed on it directly.

1. **Branch** from an up-to-date `main`, one per change, named `type/short-name`
   in English: `feat/savings-chart`, `fix/login-loop`, `chore/update-deps`.
2. **Commit** with [Conventional Commits](https://www.conventionalcommits.org):
   `feat(goals): add a savings chart`.
3. **Open a pull request** to `main`. Its title follows the same format. The
   checks must be green, and they publish a `staging` image to try.
4. **Squash and merge**. The title becomes the single commit on `main`. The
   branch is **kept**, as a trace of the detailed work.
5. **The release is automatic**: version, git tag, GitHub release and Docker
   image. Nothing to edit by hand.

| Type                                                                                 | Use                               | Version bump      |
| ------------------------------------------------------------------------------------ | --------------------------------- | ----------------- |
| `feat`                                                                               | new feature                       | `1.2.3` → `1.3.0` |
| `fix`, `perf`, `refactor`, `style`, `build`, `chore`, `docs`, `test`, `ci`, `revert` | everything else                   | `1.2.3` → `1.2.4` |
| any type with `!`, e.g. `feat!:`                                                     | breaks existing data or behaviour | `1.2.3` → `2.0.0` |

Changes that leave the app as it is (docs, workflows, tests in `e2e/`) make no
release. Details and deployment: [deploy/README.md](deploy/README.md).

## Development setup

See the [README](README.md#getting-started). The
[frontend tooling guide](docs/frontend-tooling.md) covers the pinned Node and
pnpm versions and editor extensions. Before opening a pull request:

```bash
pnpm check
pnpm test:scripts
pnpm --filter frontend exec vitest run
```

[docs/ci-checks.md](docs/ci-checks.md) describes the checks that CI runs.
`pnpm hooks:install` runs them before each `git push`.

## License

Fideko is licensed under [AGPL-3.0](LICENSE), like Wealthfolio, a trademark of
Teymz Inc. (see [TRADEMARKS.md](TRADEMARKS.md)). Contributions are under the
same license.
