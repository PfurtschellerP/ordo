---
status: accepted
date: 2026-11-29
---

# One main menu on every device

## Context and Problem Statement

On wide screens ORDO's mark in the header is the menu button and the views are in the
rail. On phones the mark in the header was only a picture; the menu was the last place of
the bottom bar ("Menü", a grid icon) and the views filled the rest. So the same thing had
two looks and two places, and the phone's bar held one view less. The product owner asked
for one concept (2026-11-28) and chose option A of the concept *Akte, Auswahl, Menü*
(2026-11-29, decision 3).

## Considered Options

1. ORDO's mark is the menu on every device, at the top left, opening the same panel; the
   bottom bar holds only views.
2. The phone keeps the menu in the bottom bar, drawn as ORDO's mark; the header's mark on
   phones stays a picture.

## Decision Outcome

Chosen: option 1, decided by the product owner on 2026-11-29.

* The mark with a small "▾" opens the menu everywhere, in the same place and with the same
  panel, which names the incident.
* The views are the same items in the rail and the bottom bar: icon over name, the chosen
  one in the package's accent (ADR-0108). The bar holds up to five views.
* The menu is at the top on phones too, out of the thumb's easy reach. A workspace is
  chosen far less often than a view, and the header's mark is where current platforms put
  the app's menu.
* Left-handed use (ADR-0049) mirrors the bottom bar's order; the menu does not move.
* A workspace with a single view shows no bar on phones, as it shows no rail on wide
  screens (ADR-0103).

### Consequences

* Good, because the menu looks and sits the same on every device, and the phone shows one
  view more.
* Bad, because one-handed use reaches the menu less easily on large phones.

## More Information

Concept *Akte, Auswahl, Menü* (2026-11-28); requirements UX-11 and UX-12; design items
[Header layout](../architecture/05-building-block-view.md#header-layout) and
[Compact navigation](../architecture/05-building-block-view.md#compact-navigation);
refines [ADR-0049](0049-header-layout-and-handedness.md) and
[ADR-0102](0102-building-blocks-screen-space-and-calm-pages.md).
