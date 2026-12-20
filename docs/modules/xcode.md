# Xcode

Open **Cleanup → Xcode** to inspect local build folders and the simulator
inventory of the selected Xcode installation. Select a row to see its path
or simulator identifier and the reason for its verdict. Close Xcode and
Simulator before cleaning. Build data and shared caches may need rebuilding.

## How items are classified

| Item                | Safe                                                     | Review                                                          | Keep                                       |
| ------------------- | -------------------------------------------------------- | --------------------------------------------------------------- | ------------------------------------------ |
| DerivedData project | Unchanged for at least 14 days with no flagged artifacts | Recent or unknown age, test results, archives or dSYMs to check | Incomplete measurement or Git checkout     |
| Shared cache        | Never                                                    | Recognized cache folder                                         | Incomplete measurement or Git checkout     |
| Simulator device    | Unavailable and shut down                                | Available, shut down and idle for at least 60 days              | Active, transitional, recent or unverified |
| Simulator runtime   | Never                                                    | Ready, deletable, unused for at least 60 days and no devices    | In use, recent, protected or unverified    |
| Archive             | Never                                                    | At least 90 days old                                            | Recent or age unknown                      |
| Device support      | Never                                                    | A newer version exists on the same platform                     | Newest version or version unknown          |

Change the three age thresholds in **Settings → Xcode**. Each accepts 1 to
3650 days. Folder age uses the directory modification time. Device activity
uses the more recent of `lastBootedAt` and `lastUsedAt` when both exist.
A simulator marked Safe can still contain apps and data you care about.

## Deciding whether to remove DerivedData

Click the project name to compare **Workspace** with **Cleanup target**. Xcode
records the original workspace or project path in `info.plist`. For common
`.worktrees` and `.codex/worktrees` layouts the row includes the checkout folder
so you can distinguish builds with the same workspace name. The folder name
can differ from the branch name.

**Not found** means the recorded path was missing at discovery. The project
may have moved. **Not checked** covers locations outside home and saved
folders, redirected paths and access errors. **Unknown** means Xcode left no
usable path. The row then shows the build folder's name and a short identifier.
Workspace status alone never makes a folder Safe.

- **Recent build** — wait for the build to finish. If you no longer need its
  outputs, you can remove the folder. Xcode can rebuild caches and indexes.
- **Check tests** — save any `.xcresult` bundles you need from earlier runs.
- **Check dSYMs** — keep a matching copy for crash reports from that build.
  The check excludes known debug simulator products. It cannot verify backups
  or uploads to a crash reporting service.
- **Check archives** — back up any `.xcarchive` bundles you need.

Select **Reveal in Finder** beside the cleanup target to inspect the folder.
For multiple warnings, the detail panel and confirmation list all affected
artifact types. These folders stay in Review even after the age threshold.

## Folders

The search starts at `~/Library/Developer`. The module recognizes these locations.

- `Xcode/DerivedData` project folders, named from `WorkspacePath` in the
  project's `info.plist` or a recognizable directory name. The workspace
  itself is never a cleanup target.
- `ModuleCache.noindex`, `CompilationCache.noindex` and `SDKStatCaches.noindex`
  directly under DerivedData.
- `Xcode/Archives` and its dated subfolders. Only individual `.xcarchive`
  bundles are eligible. Check your backup of release symbols first.
- Version folders under iOS, watchOS, tvOS, visionOS, xrOS and iPadOS
  DeviceSupport directories in `Xcode`. Version comparison is numeric.
- `Xcode/UserData/Previews/Simulator Devices`, `Xcode/UserData/Previews/Caches`
  and `CoreSimulator/Caches`. Review preview data before clearing it.

Folders use the standard cleanup guards and default to Trash. A saved scan
root stays protected. Redirected directories are skipped. The scanner
counts allocated blocks and assigns hard links to one folder. A final scan
checks for changes before execution. Refresh if an item changes. The actual
space recovered can differ, especially while other links or Trash entries remain.

## Simulators

The module checks `xcode-select -p` before starting `xcrun`. If the tools
are unavailable, folder discovery can still work. Check the selected
Xcode installation if simulator items are missing. Use
[Components in Xcode](https://developer.apple.com/documentation/xcode/downloading-and-installing-additional-xcode-components)
to manage installed platforms and runtimes.

The module reads `xcrun simctl list devices -j` and
`xcrun simctl runtime list -j`. Device sizes use `dataPathSize` and runtime
sizes use `sizeBytes`. A missing size contributes zero and is marked unknown.

**Simulator and runtime removal is permanent.** The preview shows the exact
command. The module reads the inventory again immediately before execution.

- An individual simulator uses `xcrun simctl delete <udid>`. This removes its
  installed apps and their data.
- A runtime uses `xcrun simctl runtime delete <identifier>`. Any associated
  device, including an unavailable one, protects that runtime.
- **Delete unavailable simulators** runs `xcrun simctl delete unavailable`
  across all unavailable devices regardless of filters. It requires its own
  confirmation. A changed set of devices invalidates the plan.

## CLI

```sh
storage-monitor modules run xcode --json
storage-monitor clean --plan plan.json
```

Copy an item id and its action into a JSON array, for example
`[{"item":"<id from discovery>","action":"delete"}]`. For the standalone
`maintenance` item, use `deleteUnavailable` as its only action in a separate
plan. The second command previews the plan. Execution requires `--yes`.
Irreversible actions also require `--acknowledge-permanent` in either mode.
The actions and commands appear in Activity.

## Tests

`cargo test -p storage-monitor-module-xcode` runs offline with temporary
folders and scripted tools. On a Mac with a selected Xcode installation
and an installed simulator, `just fixtures-xcode` refreshes the sample.
The recorder substitutes synthetic UUIDs and a generic device name and
omits local simulator paths.
