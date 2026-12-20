# 11. Pin Docker cleanup to a local engine

## Context

Docker resources belong to an engine. A context switch can make a short
identifier or volume name refer to another object. Prune commands affect
multiple resources, including resources outside the current view. A VM disk
image can include data unrelated to its Docker engine.

## Decision

Resolve the active context and require a local Unix socket before querying
the daemon. Pin commands to that socket and include the context and engine
identifier in each item id. Recheck the engine and current inventory before
execution. Use full object ids and qualify volume names with creation time.

The steps in [ADR 0008](0008-modules-describe-the-core-acts.md) use
`Effect::Destroys` in both modes. Keep the VM file out of plans. The
confirmation dialog for a Docker-only batch offers permanent removal and
requires explicit acknowledgement. The CLI requires its permanent flag too.

Represent bulk commands as standalone maintenance items with zero inventory
bytes. Their action estimates use the eligible objects. A sorted candidate
set contributes to the item id so a later lookup cannot silently expand an
old prune plan. The core blocks a standalone action in a multi-entry request.
The UI exposes those actions separately from the table selection.

## Consequences

The application can operate without Docker. Remote contexts remain out of
scope. Docker statistics are approximate and the engine can change after the
last read. A concurrent change can fail a request or affect what Docker itself
considers eligible. Shared layers, VM compaction and other workloads also
prevent an exact promise of host space recovered.
