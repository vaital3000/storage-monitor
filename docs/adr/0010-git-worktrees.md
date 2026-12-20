# 10. Guard linked checkouts and their Git metadata

## Context

A linked checkout and its Git metadata may live under different roots.
The same directory can acquire a different HEAD, untracked work, or a nested
repository between discovery and confirmation. A branch name can be reused
after a squash merge. A failed lookup gives no evidence that a merge happened.

## Decision

Keep planning pure as described in [ADR 0008](0008-modules-describe-the-core-acts.md).
The module declares its additional metadata directory for the core to check
against [the allowed roots](0009-settings-and-scan-scope.md). Before any steps
run for a ready entry, the module may perform read-only checks and fail that
entry. Git Worktrees rechecks local facts against the discovered checkout.
A missing repository leaves local changes unverifiable. Only a directory
containing the lone Git marker can be removed as an orphan.

GitHub lookup requires an explicit preference. A merged PR proves coverage
only for the same repository and commit. The desktop opens a link by looking
up the held fact on the backend. The frontend supplies an item id and fact key.
There is no new webview permission.

Trash is the default. Git prunes registrations across the entire repository,
so existing missing checkouts require a separate preview. Deleting a branch
is always an explicit irreversible step. CLI plans contain ids and options.
The CLI rediscovers the items and uses the same preview, guards and execution
engine as the desktop.

## Consequences

The last checks add a second walk of the selected checkout. Git ignores some
files and the filesystem can still change after the check. Users should inspect
ignored files before choosing Permanent. A restored folder may need Git repair.
The app can work offline, with local tracking refs as fresh as the last fetch.
