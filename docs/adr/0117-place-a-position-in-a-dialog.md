---
status: accepted
date: 2026-11-30
---

# Place a position in a dialog

## Context and Problem Statement

On *Vorbereitung – Struktur*, *Auf der Karte setzen* on a position switched to the map
editor beside the tree, with its place panel ready
([ADR-0095](0095-command-and-space-on-one-page.md)). On a phone that meant another tab,
and there was no clear way to finish: the editor stayed in its placing mode. The product
owner found it confusing and asked for the same way as an Auftrag's pin, *Pin setzen*
([ADR-0104](0104-the-auftrag-card.md)) (2026-11-30).

## Considered Options

1. The structure's dialog with the small map of the Auftrag's pin.
2. Keep the editor and add a *Fertig* button to its place panel.

## Decision Outcome

Chosen: option 1, as the product owner asked.

* *Auf der Karte setzen*, or *Auf der Karte verschieben* when placed, behind the
  position's "⋯" opens the structure's dialog with the pin picker: address search, a tap,
  or *Pin in Kartenmitte setzen*. *Pin speichern* keeps it and closes the dialog; ✕ and
  Escape leave everything as it was.
* It works wherever the structure is shown, not only beside the editor.
* The editor no longer takes asks to place a position; positions can still be placed
  with its own *Symbol setzen* tool. Lists may still ask it to show an object.

Option 2 keeps two ways to place things on one page and still needs the map's tab on a
phone.

### Consequences

* Good, because placing a position and an Auftrag's pin work the same way, with one
  button that ends it.
* Good, because the focus never leaves the tree.
* Bad, because the small map shows only this position's pin, not the other objects.

## More Information

Design item [Struktur](../architecture/05-building-block-view.md#struktur-command-structure-and-space),
requirement CMD-5. Amends ADR-0095.
