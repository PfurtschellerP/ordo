---
status: accepted
date: 2026-11-30
---

# The thumb side on phones

## Context and Problem Statement

Since the menu moved to ORDO's mark ([ADR-0113](0113-one-main-menu.md)), the setting
*Bedienung mit linker Hand* only mirrored the bottom bar's order. The product owner found
it useless and asked where else it could help (2026-11-29).

## Considered Options

a. The main button of a dialog on the thumb side.
b. The map's buttons on the thumb side.
c. Menus and previews opening away from the hand.
d. The record's quick actions at the bottom.
e. The rail of views on the hand's side on tablets.
f. Row actions at the start of rows.

## Decision Outcome

Chosen, by the product owner on 2026-11-30 (concept *Struktur, Hand, Datum*):

* **a, in part**: on phones a dialog's buttons, with its main button, line up on the
  hand's side. The ✕ stays at the top, where people expect to close things; only its
  corner follows the hand.
* **b**: on phones the map's zoom sits at the bottom corner on the hand's side; *Zu meinem
  Standort* and the drawing tools line up on that side.
* **d**: the record's "+" already moves to the hand's corner; no further bar.
* Not c, e, f: tablets stay like desktops, and a row keeps its reading order.

The profile page says under the setting what it changes.

### Consequences

* Good, because the buttons tapped most are in the thumb's reach for either hand.
* Good, because it is CSS on `data-hand` only; nothing changes on tablets and desktops.
* Bad, because a dialog's buttons sit on different sides on two people's phones, which
  matters when one shows the other.

## More Information

Design item [The thumb side](../architecture/08-concepts.md#the-thumb-side), requirement
UX-22; [ADR-0049](0049-header-layout-and-handedness.md) introduced the setting.
