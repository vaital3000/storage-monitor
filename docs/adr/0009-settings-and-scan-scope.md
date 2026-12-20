# 9. Saved folders and scan scope

## Context

Explorer works with one tree at a time. Modules may discover items across
several folders. A saved folder therefore changes both what the scanner can
visit and where Cleanup may act. A new filter can also change the measured
size of a directory whose actual contents have stayed the same.

## Decision

Home is always available. New roots come from the macOS directory picker.
The backend remembers the canonical paths the user selected and rejects additions
from an arbitrary IPC string. A missing drive can remain saved. A path that now
resolves elsewhere cannot grant access to that new location.

Each scan starts from home or a saved root. Explorer is restricted to that root.
Cleanup uses home and the saved roots together. Every root and every ancestor is
protected, including a folder nested inside another root. The home denylist
and shield apply throughout. A selected external drive opens only the selected
subtree under `/Volumes`. The guards still check the paths at execution.

Exclusion globs apply to file and directory names at every depth, or to paths
relative to the scan root when the pattern contains a slash. A patch retains
that base. Exclusions affect measurement only. The confirmation dialog warns
that removing a folder removes its excluded contents too.

The JSON sidecar in [ADR 0004](0004-snapshot-format.md) gains an optional
`exclusions` array. A missing field means no filters. Deltas compare only
identical roots and lists of patterns. The binary format stays unchanged.

The desktop loads `settings.json` from the app data directory. Saving validates
the whole edit and replaces the file atomically with a private file. A damaged
file yields a warning and safe defaults until the user saves. A missing file
requires no write. A saved preference for Permanent leaves the acknowledgement
in [ADR 0003](0003-trash-first-dual-deletion.md) in place.

## Consequences

Changing the scan scope requires a fresh scan. A running scan keeps its scope,
and a running batch prevents a save. Affected module discoveries are discarded,
including late completions. A new discovery sees the new settings in `Context`.
CLI module discovery reads the same file. CLI scans keep their explicit options.
The PR lookup switch belongs with the Git worktrees module in phase 3.
