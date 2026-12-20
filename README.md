# Storage Monitor

[![CI](https://github.com/vaital3000/storage-monitor/actions/workflows/ci.yml/badge.svg)](https://github.com/vaital3000/storage-monitor/actions/workflows/ci.yml)

A macOS disk space analyzer that knows what your developer artifacts are and
can clean them up safely: git worktrees, Docker images and caches, Xcode
DerivedData and simulators.

Most analyzers answer "where is the space". Storage Monitor answers "what can I
free right now, and why", with a preview and a confirmation before anything is
touched. Deletion goes to the Trash by default.

> Status: pre-alpha. The scanner, snapshots with growth deltas, the Explorer and
> deletion from it are done. Cleanup includes Git Worktrees, Docker and Xcode.
> The Overview screen is next on the
> [roadmap](docs/plans/2026-09-17-storage-monitor-design.md#14-roadmap).

## What it does today

- Scans the selected folder (home by default) in parallel: about 20 s for 4 million files on an
  Apple Silicon Mac. Sizes are allocated bytes, hard links are counted once,
  symlinks are never followed and the scan stays on one volume.
- Explorer screen: a treemap and a sortable table with size, share of the
  parent, growth since the previous scan, file count and modification date.
- Drill-down with breadcrumbs and the keyboard: Enter opens a folder, Backspace
  goes up, arrows move between rows.
- Folders that cannot be read (parts of `~/Library` need Full Disk Access) are
  reported with a lock, not silently skipped; a mount point is shown, not
  entered.
- Reveal in Finder from any row.
- Delete from the Explorer: tick rows (click, Space, Shift for a range) and a
  dialog previews the batch before anything is touched — every row with what
  will happen to it, and a reason for every row that is refused. The scan root,
  `~/Library` and the other denylisted paths, anything outside the scanned root
  and a path already covered by another are blocked there, not attempted.
- Two modes. **Move to the Trash** is the default and is recoverable; **Delete
  for good** is permanent and waits for an explicit "I understand that this
  cannot be undone" that a change of mode clears again.
- The tree is patched after a batch instead of rescanned, so the rows go, the
  parents shrink and the free space is re-read in a moment rather than in
  another full scan.
- Activity screen: what the app deleted, newest first — when, path, mode, result
  and size — from an append-only record that nothing prunes.
- Settings lets you add folders with the macOS picker and select one for
  Explorer. Changing folders or exclusions clears the current tree. The next
  scan compares growth with a snapshot of the same folder and exclusions.
- Enter one exclusion per line. A name like `node_modules` or `*.tmp` matches
  at any depth. A path like `Projects/**/build` starts at the selected folder.
  Exclusions hide scan results only. Removing a folder still removes its entire
  contents, including excluded files.
- Home and saved folders define where Cleanup can act. Their ancestors and the
  folders themselves are protected. The default deletion mode sets the first
  action in Explorer and the initial selection in Cleanup. Permanent deletion
  always requires explicit acknowledgement.
- Settings are stored in `settings.json` inside the app data directory.
  The demo module in debug builds uses a configurable inactivity threshold
  (30 days by default). CLI module discovery reads the same threshold.
  CLI scans continue to use their command-line options.
- Cleanup screen: what the cleanup modules found, with a verdict and its
  reasons for every item, filters by verdict and module, a detail panel with the
  facts, and batches through the same dialog — which lists the exact paths and
  commands, and asks for an acknowledgement for anything the Trash cannot undo,
  in either mode. Modules never delete anything themselves: they plan the steps,
  and the app runs them through the same guards as the Explorer
  ([ADR 0008](docs/adr/0008-modules-describe-the-core-acts.md)).
- [Git Worktrees](docs/modules/git-worktrees.md) groups linked checkouts by
  repository and explains which ones can go. The default inactivity threshold
  is 30 days. Enable pull request lookup in Settings to use a signed-in `gh`.
  Local changes, locks and unverified commits are protected.
- [Docker](docs/modules/docker.md) shows images, containers, volumes and
  build cache on the local engine. The VM disk size appears separately when
  available. Docker actions always require confirmation for permanent removal.
- [Xcode](docs/modules/xcode.md) groups DerivedData, simulator devices and
  runtimes, archives, device support and shared caches. Folders default to
  Trash. Simulator removal is permanent and requires acknowledgement.
- A CLI with the same scanner and JSON output for scripts.

## Screenshots

![The Explorer: treemap and table of a home folder with growth since the previous scan](docs/images/explorer.png)

![Xcode cleanup with project build folders, simulator devices and runtimes](docs/images/xcode.png)

![Docker cleanup with a separate host disk measurement and image details](docs/images/docker.png)

![Git Worktrees grouped by repository with pull requests and cleanup options](docs/images/worktrees.png)

![The Cleanup screen: the demo module's items with verdicts, two ticked, and the detail panel of one](docs/images/cleanup.png)

![The Activity screen: what was deleted, newest first, with mode, result and size](docs/images/activity.png)

## CLI

```bash
storage-monitor scan --json --save | head
```

`scan` walks the home folder, or the folder given as an argument, and prints a
report; `--json` makes it machine-readable and `--save` stores a snapshot and
lists the folders that grew since the previous one. `--depth` (default 2) and
`--top` (default 20) bound the reported tree; `--threshold` (default 10 MiB) is
the smallest file kept in the snapshot.

`modules list` names the cleanup modules of the build and whether each can run
here; `modules run <id>` prints what one of them finds, with its verdicts. Both
only look, and both take `--json`.

```bash
storage-monitor modules run git-worktrees --root . --json
storage-monitor modules run docker --json
storage-monitor modules run xcode --json
storage-monitor clean --plan plan.json
```

`clean` previews a [JSON plan](docs/modules/git-worktrees.md#cli) by default.
Running it requires `--yes`. Irreversible steps also require
`--acknowledge-permanent`, including deletion of a local branch in Trash mode.

## Install

Download the latest `.dmg` from
[Releases](https://github.com/vaital3000/storage-monitor/releases), open it and
drag the app to Applications. Requires macOS 13.3 or newer.

The app is not notarized yet. On first launch macOS will refuse to open it:
right-click the app, choose **Open**, and confirm. Alternatively:

```bash
xattr -d com.apple.quarantine "/Applications/Storage Monitor.app"
```

The same release contains `storage-monitor-cli-<version>-macos-universal.tar.gz`
with the command-line tool.

## Development

Prerequisites: Rust (stable), Node 22+, pnpm 10, [`just`](https://github.com/casey/just).

```bash
just setup   # install JS deps and the Playwright browser
just dev     # run the desktop app
just dev-web # run only the UI in a browser with a mocked backend
just ci      # lint, unit tests, frontend build and e2e; CI adds a macOS build smoke
```

Layout, conventions and the module contract are described in
[CLAUDE.md](CLAUDE.md) and [docs/](docs/); writing a cleanup module, in
[docs/modules](docs/modules/README.md). Design decisions live in
[docs/adr](docs/adr).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Issues and pull requests are welcome.

## License

[MIT](LICENSE)
