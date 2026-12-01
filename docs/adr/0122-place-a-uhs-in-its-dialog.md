---
status: accepted
date: 2026-12-01
---

# Place a UHS in its dialog

## Context and Problem Statement

*Auf der Karte setzen* in a UHS's dialog opened the map editor, ready to place that UHS
([ADR-0065](0065-map-editing-in-preparation.md)). The product owner asked on 2026-12-01
that it work like an Auftrag's pin and a position's place
([ADR-0117](0117-place-a-position-in-a-dialog.md)): leaving the page for the whole map
editor will not scale as more things get a place.

## Considered Options

1. The pin picker in the UHS's dialog, as for positions and Aufträge.
2. Keep the editor and add a way back.

## Decision Outcome

Chosen: option 1, as the product owner asked.

* *Auf der Karte setzen*, or *Auf der Karte versetzen* when placed, in the section *Auf der
  Lagekarte* of the UHS's dialog opens the pin picker there: address search, a tap, or
  *Pin in Kartenmitte setzen*. *Pin speichern* keeps it; *Abbrechen* leaves it as it was.
  Both close the small map and return the focus to the button.
* The editor no longer opens to place one object; its route `…/map:<kind>:<ID>` is gone.
  The editor's own *Symbol setzen* still places every kind.

### Consequences

* Good, because every object with a place in a dialog is placed the same way, without
  leaving the page.
* Bad, because the small map shows only this UHS's pin while placing, not the other
  objects.

## More Information

Amends the sentence on the UHS details in ADR-0065.
