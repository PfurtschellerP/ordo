---
status: accepted
date: 2026-11-29
---

# Placing a position under another

## Context and Problem Statement

A position's superior is set once, in `command.positionCreated`. A sector created before
the Einsatzleitung, or under the wrong position, could only be closed and created again,
losing its lead's history, its units and its UHS. The product owner asked to change the
superior from the position itself (2026-11-29). Events are immutable (rule 3), so the
change has to be an event of its own.

## Considered Options

1. A new event `command.positionMoved` with the position and its new superior (or none
   for the top).
2. A second `command.positionCreated` for the same position, the latest counting.
3. Close the position and create a new one, moving its units and UHS by events.

## Decision Outcome

Chosen: option 1. It says what happened, keeps the position's ID, so its lead, units, UHS,
map pin and Aufträge stay with it, and it is a change of the module, not a new version of
an existing payload. Option 2 would change the meaning of `positionCreated`, whose first
version counts today; option 3 loses the history.

* The position moves with everything under it.
* A place under the position itself or under one of the positions below it would make a
  loop. Such a move is ignored, checked when it applies in clock order against the tree
  as it is then. So two moves made at the same time on two devices, each fine alone,
  never make a loop: the later one is ignored on every device alike. The app offers only
  the places that are allowed.
* Writing it needs the same right as the other command events (Cedar, module `command`).

### Consequences

* Good, because a wrong place is corrected in two taps, with nothing lost.
* Good, because the rule against loops sits in the shared module, so the server, every
  device and the tests compute the same tree.
* Bad, because a move ignored for a loop is not reported to whoever made it at the same
  time elsewhere; the tree they then see shows it.

## More Information

[CMD-6](../requirements/02-shared.md#cmd-6--place-a-position-under-another),
[Command structure](../architecture/05-building-block-view.md#command-structure),
[ADR-0031](0031-command-structure-from-doctrine.md),
[ADR-0106](0106-command-structure-from-left-to-right.md).
