# 13. Keep Overview estimates tied to individual cleanup actions

## Context

The scan, disk usage and cleanup modules describe different things. A folder
scan may cover only a small part of a volume. Discovery can inspect locations
outside that folder or use tools such as Git, Docker and Xcode. A module can
report Safe bytes that require a separate maintenance action. The Cleanup
table also caps the number of items it displays.

## Decision

Open on Overview. Read volume usage, scan status and in-memory module
summaries on entry. Start discovery on **Check modules** or **Scan** from
Overview. Keep Explorer scans independent. Opening Cleanup still discovers
idle modules.

Use one predicate in the desktop module manager for the estimates and
`safe_cleanup_requests`. Include only Safe items with an individual action
from a ready discovery. Select the first action and its default options
except force options. Sum the actions' `estimated_free` across the complete
inventory. Exclude standalone commands, maintenance items and informational
rows. A failed discovery may leave old rows in Cleanup for reference.

Report informational Safe items by kind from the same complete, ready
inventory. Overview links Docker build cache to the module and shows its
count and bytes separately. This keeps shared entries with zero attributed
bytes visible. Only Docker offers a prune preview when it can verify the
full scope of the operation.

Pass those requests through the same preview, confirmation, progress,
replanning and logging as a manual selection in Cleanup. The preview
can still block items and a permanent step still needs acknowledgement.

## Consequences

The displayed estimate may differ from both Safe bytes in Cleanup and space
eventually returned to the host. A module with no current estimate shows a
dash. Unavailable modules do not prevent cleaning other ready modules.

Keep the scan start time and comparison with the previous matching snapshot
when the tree is patched. Refresh current counters and volume usage after a
batch. Resolve a grower's path against the live tree via `tree_node_id`
when it is opened, since a patch can change node ids or remove the folder.
A new scan replaces the comparison.
