# Docker

Open **Cleanup → Docker** to see images, containers, volumes and build cache
for the active local Docker context. The screen identifies the runtime and
context. Start Docker Desktop, OrbStack or Colima and refresh if the engine is
unavailable. The module skips SSH and TCP contexts.

## Reading the numbers

The engine reports [disk usage](https://docs.docker.com/reference/cli/docker/system/df/)
as rounded values. The app marks estimates with `~` and counts an image once
across tags. Its row shows unique bytes. The details include the full and
shared sizes when available. Shared cache records contribute zero to the
total. Container sizes cover the writable layer. Unknown sizes contribute
zero and are identified in the details.

The host disk is a separate measurement using allocated filesystem blocks.
It can include VM overhead and other workloads. It is never added to engine
usage or offered for cleanup. The module looks for the standard
[Docker Desktop](https://docs.docker.com/desktop/settings-and-maintenance/backup-and-restore/)
and [OrbStack](https://docs.orbstack.dev/faq) disk images and the default
Colima disk. A moved or inaccessible file shows as unavailable. Reclaiming
space inside the VM can take time to affect the host.

## Decisions

| Object      | Safe                                       | Review                                                | Keep                                             |
| ----------- | ------------------------------------------ | ----------------------------------------------------- | ------------------------------------------------ |
| Image       | Verified dangling image without containers | Unused for at least 30 days by estimate               | In use, recent, multiple tags or unverifiable    |
| Container   | Never                                      | Exited at least 7 days ago                            | Running, paused, recent, transitional or unknown |
| Volume      | Never                                      | Verified local volume without links or driver options | Linked, external or unverifiable                 |
| Build cache | Unused record                              | Never                                                 | In use or unknown                                |

Adjust the two age thresholds in **Settings → Docker**. The allowed range is
1 to 3650 days. Docker has no image last-use timestamp. The estimate uses the
latest known tag time, creation time and creation of a referencing container.
The age of an exited container comes from its actual finish time.

## Cleanup

**Docker actions are permanent.** Review the local socket, command and
target before confirming. The app rechecks the context, engine identity and
object immediately before execution. A change to an object's eligibility or
to a prune candidate set can require a refresh and a new preview.

- Individual images and containers use their full ids. Removing a container
  discards its writable layer. Volumes are independent objects.
- Removing a volume destroys its contents. Even an unlinked volume can
  contain a database. The volume name and creation time identify the instance.
- Overview shows unused build cache separately from the individual cleanup
  estimate. Open **Docker build cache** to review those entries. Shared
  entries count towards the number of Safe rows and contribute zero bytes.
  **Prune build cache** runs
  [builder prune](https://docs.docker.com/reference/cli/docker/builder/prune/)
  with `--all` for all unused cache entries.
- **Prune dangling images** removes dangling images across the engine.
- **Prune Docker system** includes stopped containers, unused networks,
  dangling images and unused build cache. It omits `--volumes` and `--all`.
  Recent or unverified stopped containers block this action. See
  [system prune](https://docs.docker.com/reference/cli/docker/system/prune/).

Prune operates across the engine regardless of the visible filters. Each
prune action has its own confirmation and cannot be combined with a batch.
The `--force` flag on prune suppresses Docker's interactive prompt after the
app has obtained confirmation. Individual removal commands never use force.
The final check and the Docker operation are separate calls. Avoid starting
or stopping workloads during cleanup.

## CLI

```sh
storage-monitor modules list
storage-monitor modules run docker --json
storage-monitor clean --plan plan.json
```

Copy an item id and one of its action ids into a JSON array, for example
`[{"item":"<id from discovery>","action":"remove"}]`. For a prune plan use
a single `maintenance` item and its action id (`builderPrune`, `imagePrune`
or `systemPrune`). Regenerate stale plans from current discovery.

The last command prints a preview. Running a Docker plan requires both
`--yes` and `--acknowledge-permanent`. Execution records the command and
result in Activity. The default Trash setting still applies to reversible
filesystem entries in mixed batches.

## Testing

`cargo test -p storage-monitor-module-docker` needs no Docker installation.
Tests replay an anonymized CLI recording and scripted responses through
`TestSystem`. All destructive commands in tests run against the fake system.
`just fixtures-docker` records up to three build cache rows from a local
engine with cache entries. It replaces object ids and drops descriptions,
labels, command lines, paths and stderr.
