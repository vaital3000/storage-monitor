# Storage Monitor

[![CI](https://github.com/vaital3000/storage-monitor/actions/workflows/ci.yml/badge.svg)](https://github.com/vaital3000/storage-monitor/actions/workflows/ci.yml)

Find what grew on your Mac and preview what you can remove. Storage Monitor
combines a disk usage map with cleanup tools for Git worktrees, Docker and
Xcode. Each suggestion explains why it was flagged.

![Overview showing disk usage, the last scan, cleanup estimates by module and the five folders that grew most](docs/images/overview.png)

[Download for macOS](https://github.com/vaital3000/storage-monitor/releases) ·
[Try the demo](#development) · [CLI](#cli) · [Roadmap](docs/plans/2026-09-17-storage-monitor-design.md#14-roadmap)

## Install

Requires macOS 13.3 or later. Open the `.dmg` from
[Releases](https://github.com/vaital3000/storage-monitor/releases) and drag
Storage Monitor to Applications. The app is currently unnotarized. The
universal CLI is available separately in the same release as
`storage-monitor-cli-<version>-macos-universal.tar.gz`.

This guide describes `main`. Some features may be newer than the latest
release. The screenshots use demo data. The Demo module ships in debug
builds only.

## Find what grew

1. **Open Overview.** Disk usage shows the volume containing your selected
   folder. Free space includes blocks reserved by the system. The amount
   available to your account can be smaller. No scan or tool runs on launch.
2. **Choose Scan.** The app scans your home folder by default. To change it,
   pick a folder in **Settings**. A scan from Overview also checks cleanup
   modules in their own locations. Use **Check modules** to skip the folder
   scan, or start a scan from **Explorer** to scan the folder alone.
3. **Compare scans.** After a second completed scan of the same folder with
   the same exclusions, **Top growers** shows up to five folders ranked by
   bytes gained. Click a folder to open it in Explorer. Cancelling leaves
   partial results available for browsing and saves no snapshot.
4. **Inspect a folder.** The treemap and sortable table show allocated space
   and changes since the previous scan. Use the arrow keys to move, Enter to
   open a folder, Backspace to go up and Space to select a row. You can also
   reveal a path in Finder.

![Explorer with a treemap, folder sizes and changes since the previous scan](docs/images/explorer.png)

Scans stay on one volume, skip symlink targets and count hard-linked data
once. Read errors appear in the scan summary and on affected folders.
A scan can cover only part of the volume, so its total may be smaller than
the disk usage above it.

## Preview a cleanup

**Reclaimable now** estimates what individual **Safe** actions can free.
Open a module to inspect the reasons and see **Review** and **Keep** items.
An unavailable module contributes no estimate.

**Docker build cache** appears separately with its Safe entry count and
estimated size. Open that row to review the layers in Docker. **Prune build
cache**, when available, removes all unused entries across the engine and
requires its own confirmation.

| Module                                         | What to check                                                          | Before confirming                                                                                                                                          |
| ---------------------------------------------- | ---------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Git Worktrees](docs/modules/git-worktrees.md) | Linked checkouts, local changes and merge status                       | Branch deletion is a separate, permanent option. GitHub PR lookup is off by default. Enabling it sends repository and branch names to GitHub through `gh`. |
| [Docker](docs/modules/docker.md)               | Images, containers, volumes and build cache in the local context       | Docker operations are permanent. Prune commands affect the whole engine and have their own previews.                                                       |
| [Xcode](docs/modules/xcode.md)                 | DerivedData, archives, caches, device support, simulators and runtimes | Close Xcode and Simulator first. Deleting a simulator permanently removes its apps and data.                                                               |

**Clean safe items…** opens a preview of eligible individual actions
across checked modules. It skips Review, Keep, force options and bulk
maintenance commands. To choose a smaller set, tick rows in **Cleanup**.
Review the paths, commands and any blocked entries before confirming.

- **Trash is the default** for files and folders. Irreversible steps
  require explicit acknowledgement even when Trash is selected.
- **Exclusions filter the scan.** Deleting a folder still removes its
  excluded contents. In Settings, enter one pattern per line. A name like
  `node_modules` matches at any depth. A path like `Projects/**/build`
  starts at the selected folder. Home and saved folders set the boundaries
  for path cleanup and are themselves protected.
- **Check Activity** for results. The tree updates after cleanup. Top
  growers keeps the original scan comparison until you rescan. Emptying
  the Trash or reclaiming space inside a Docker VM can affect when you see
  more free space on the Mac.

<details>
<summary>See Cleanup, Git Worktrees, Docker and Xcode</summary>

![Selected items and verdict details in Cleanup](docs/images/cleanup.png)

![Git worktrees grouped by repository with pull requests and cleanup options](docs/images/worktrees.png)

![Local Docker inventory and a separate measurement of the VM disk](docs/images/docker.png)

In Xcode, click a DerivedData project to see its original workspace, the exact
folder to remove and any test results, archives or debug symbols worth saving.

![Xcode build folders, workspace paths and cleanup guidance](docs/images/xcode.png)

</details>

<details>
<summary>See Overview in dark mode, Settings and Activity</summary>

![Overview in dark mode](docs/images/overview-dark.png)

![Settings for folders, scan exclusions, deletion and cleanup modules](docs/images/settings.png)

![Activity showing recent operations and their results](docs/images/activity.png)

</details>

## CLI

```bash
storage-monitor scan --json --save
storage-monitor modules list --json
storage-monitor modules run git-worktrees --root . --json
storage-monitor modules run docker --json
storage-monitor modules run xcode --json
storage-monitor clean --plan plan.json
```

`scan [ROOT]` defaults to home. Use `--save` to store a snapshot and
compare growth, `--depth` and `--top` to limit the report (defaults 2 and
20), and `--threshold` to set the minimum file size in the snapshot
(default 10 MiB).

`modules run` inspects items. `clean` previews a
[JSON plan](docs/modules/git-worktrees.md#cli) by default. Execution requires
`--yes` and every irreversible step also requires `--acknowledge-permanent`.

## Local data

The desktop and CLI share `~/Library/Application Support/storage-monitor/`.
Set `STORAGE_MONITOR_DATA_DIR` to use another directory. It contains
`settings.json`, the ten most recent snapshots across all roots in
`snapshots/` and an append-only `actions.jsonl`. The log includes paths
and executed commands and has no automatic retention limit.

## Development

Use Rust stable, Node 22+, pnpm 10 and [just](https://github.com/casey/just).

```bash
just setup    # Install dependencies and the Playwright browser
just dev-web  # Explore the demo in a browser using a simulated filesystem
just dev      # Run the Tauri app against your Mac
just ci       # Run lint, unit tests, the frontend build and browser tests
```

See the [repository guide](CLAUDE.md), [architecture decisions](docs/adr/),
[module authoring guide](docs/modules/README.md) and
[contributing guidelines](CONTRIBUTING.md).

## License

[MIT](LICENSE)
