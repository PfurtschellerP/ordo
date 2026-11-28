---
status: accepted
date: 2026-11-28
---

# The UHS among the Einsatzmittel, in one list

## Context and Problem Statement

On 2026-11-17 the product owner decided that a UHS is an Einsatzmittel. *Vorbereitung –
Einsatzmittel* still showed two cards: *Einsatzmittel* with "+ Einsatzmittel" and *UHS und
Personal* with "+ UHS", in two card shapes. The shared page also called the Med package's
UHS section by name, against rule 7 (dependencies point downwards) and ADR-0011 (the shell
names no package outside the registry, [ADR-0010](0010-layered-modular-platform.md)). On 2026-11-28 the product owner asked to combine
the two (concept *Struktur, Mittel, Auftrag*, decision 3).

## Considered Options

1. One card, one list of every kind, a filter by kind, one "+" that asks the kind first; a
   package declares its kinds in the registry.
2. Two cards in the same shape.
3. Make a UHS a unit of the module `units` (`units.added`).

## Decision Outcome

Chosen: option 1, decided by the product owner on 2026-11-28.

* The registry gets `ResourceKind`: a package's kind of Einsatzmittel with its word, its
  count, its items (with their dialogs) and the form that adds one. The Med package
  declares the UHS; fire or police packages can add their own kinds later the same way.
* The list shows the units first, then each kind, every item in one shape: icon and name
  with ✎ at the right, what it is, its state.
* Chips filter by kind; the head counts all. The one "+" asks the kind (a vehicle or team
  chosen), then shows its form.
* Option 3 is not taken: a UHS keeps its own data (places, staff, details) and its one
  place in the data (ADR-0069).
* This replaces the tab *UHS* proposed in *Order and calm*.

### Consequences

* Good: one place and one way for every Einsatzmittel; the shared module no longer names
  the Med package.
* Neutral: the "+" needs one more choice for a UHS.
* Bad: none known.

## More Information

* Concept *Struktur, Mittel, Auftrag* (2026-11-28), decision 3.
* Design items *Kinds of Einsatzmittel* and *UHS among the resources* (chapter 5).
* Builds on [ADR-0069](0069-uhs-counts-as-a-unit.md), [ADR-0086](0086-the-incident-command-sets-up-the-uhs.md)
  and [ADR-0011](0011-workspaces-as-data.md).
