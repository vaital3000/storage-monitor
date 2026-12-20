# 12. Separate Xcode folders from simulator objects

## Context

Build folders can be moved to the Trash. CoreSimulator manages devices and
runtimes independently. A simulator can boot, a runtime can acquire a device,
and the set of unavailable devices can change while a preview is open.
Build folders can share hard-linked files across projects.

## Decision

Limit folder discovery to known locations under `~/Library/Developer`. Read
workspace paths for display and check their presence only under home or a
saved root, stopping at symlinks. Use the discovered build folder as the
only cleanup target. A missing workspace cannot authorize deletion.
Refuse redirected paths and exclude incomplete
scans and nested Git repositories from cleanup. Use scanner measurements
and attribute each shared inode to the first folder in path order. Keep the
original per-folder metadata in its revision so another project's share does
not affect revalidation.

During the same scan, identify test results, archives and dSYMs outside
known debug simulator products. They may outlive their build. Keep these
folders in Review regardless of age and name the affected artifacts in
the confirmation. Include node kind and parent in the revision so a
changed artifact layout requires another review.

Plan folder deletion as `Step::Delete`. Recheck the directory identity,
scan metadata and device support version ordering immediately before
running it. The standard path guards, mode choice and logging still apply.

Use the selected Xcode tools through `System`. Treat devices and runtimes
as objects with UUIDs. Never delete their reported filesystem paths. Require
a readable device list for runtime decisions. Recheck eligibility and plan
simctl actions with `Effect::Destroys`. Give the unavailable-device command a
standalone maintenance item keyed by the sorted target set. Its estimate
belongs to the action so the inventory counts the devices only once.

## Consequences

Folder discovery remains useful when the selected developer tools lack
simctl. Users can combine individual folders and devices in one batch.
Only reversible entries can go to the Trash. Simulator operations require
explicit acknowledgement. The final read is separate from the operation,
so concurrent builds and simulator changes can still affect the outcome.
