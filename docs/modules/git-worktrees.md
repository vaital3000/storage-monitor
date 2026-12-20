# Git Worktrees

Open **Cleanup → Git Worktrees** to see linked checkouts grouped by their main
repository. Select a row to inspect the branch, HEAD, last commit, modified and
untracked counts, upstream, ahead and behind counts, default-branch ancestry and
pull request. The main checkout is never a cleanup candidate.

## Discovery

The module searches home and saved folders for Git registrations. This first
pass honors exclusions, skips symlinks, the Trash and `.git` contents, and stays
on the root volume. Git lists linked checkouts separately, including checkouts
outside the search roots. The module resolves duplicate paths and measures each
whole checkout in allocated bytes, including build outputs and ignored files.
The path guards still apply to both the checkout and repository metadata.

Git must support `git worktree list --porcelain -z`. The module reads local Git
data without fetching. Default-branch ancestry uses `origin/HEAD` if available,
then local `main` or `master`. Remote-tracking refs only reflect the last fetch.

**Look up pull requests on GitHub** is off by default. Enabling it sends the
GitHub repository and branch names to github.com using an authenticated `gh`.
The module checks up to 30 PRs per branch, ignores cross-repository matches,
spaces requests by at least 250 ms and caches successful responses in memory
for five minutes. Missing tools, authentication failures and unsupported remotes
leave the PR unknown. A PR link in the detail panel opens in the default browser.

## Reading the verdict

| Verdict | Conditions                                                                                                                                                                           |
| ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Keep    | Locked, modified or untracked files, open PR, unverified checkout, or local commits without evidence of a merge or push. Recent work without a confirmed merge also stays protected. |
| Safe    | A clean checkout covered by a merged PR at the exact HEAD, or already reachable from the default branch. The latter also covers detached HEADs.                                      |
| Review  | A clean, pushed branch with a closed unmerged PR or an old last commit. Set the inactivity threshold in Settings from 1 to 3650 days. The default is 30.                             |

Local changes and open PRs take priority. A positive ahead count needs a merged
PR covering the exact commit. No upstream and no confirmed merge or ancestry
means Keep. Nested Git repositories and unreadable trees also stay protected.

**Prune stale entries** groups missing unlocked checkouts per repository and
lists each path. Check for disconnected drives before pruning. Orphaned folders
with a missing main repository are removable only if the Git marker is the
sole remaining entry. Otherwise the module cannot rule out local changes.

## Removing a checkout

Review the paths and commands before confirming. Git ignores some files, such as
local configuration and build output, when deciding whether the checkout is clean.
Removing the folder includes those files. Cleanup checks the registration, HEAD,
branch, lock, Git status, ancestry and measured size again before acting.

- Trash moves the directory first, then runs `git worktree prune`. When other
  stale entries already exist, pruning is deferred to a separate action.
  Restoring the folder from Trash may require `git worktree repair`.
- Permanent runs `git worktree remove --force`. An empty orphan only needs a
  filesystem deletion. Pruning alone removes metadata and reports zero bytes.
- **Also delete the local branch permanently** adds `git branch -D`. This option
  starts off. It is unavailable for detached HEADs and protected default branches.
  Prune existing stale entries and refresh before requesting branch deletion.
  It requires acknowledgement even in Trash mode.

## CLI

```sh
storage-monitor modules list
storage-monitor modules run git-worktrees --root . --json
storage-monitor clean --plan plan.json
```

Copy an item id and an action id from discovery into `plan.json`. For example,
a plan to remove a checkout and retain the local branch looks like this.

```json
[
  {
    "item": "git-worktrees:/Users/demo/worktrees/topic",
    "action": "remove",
    "options": []
  }
]
```

`--root` changes the starting folder for that discovery only. `clean` rediscovers
requested modules with the saved settings and validates the whole plan. It prints
a JSON preview by default. Any blocked entry prevents execution. Add `--yes` to
run the batch. Trash is the default even if the desktop prefers Permanent.
`--mode permanent` or the `deleteBranch` option requires
`--acknowledge-permanent` for irreversible steps. Execution writes the activity
log. A failed step can leave a partially completed batch, so read the outcome.

## Tests

`cargo test -p storage-monitor-module-git-worktrees` runs offline using temporary
Git repositories, a private Trash and a recorded GitHub response. To update the
public PR #21 recording, sign in with `gh` and run `just fixtures record`.
