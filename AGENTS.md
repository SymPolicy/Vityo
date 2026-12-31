# Repository Workflow Rules

## Frontend Prototype

The legacy frontend prototype is retired from this repository by owner decision (2026-12-01) and archived outside the repository as an independent project. Do not restore it into the repository tree.

## Branch And Pull Request Flow

- Create every commit on a task-specific temporary branch. Do not commit
  directly on `nightly` or another long-lived branch such as `main`, `stable`,
  `release`, or `ai-dev`.
- If work starts while `nightly` is checked out, create and switch to a
  temporary branch before the first commit. Use a name that identifies the
  actor and task, for example `<actor>/<task>`.
- Push temporary branches to `origin` and merge them into `nightly` through a
  pull request; never push a temporary branch directly to `nightly`.
