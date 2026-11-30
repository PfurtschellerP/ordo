---
status: accepted
date: 2026-11-30
---

# Calmer position cards in the command structure

## Context and Problem Statement

With tactical signs ([ADR-0110](0110-tactical-signs-in-the-command-structure.md)) and
*Unterstellen* the command structure got crowded (product owner, 2026-11-29). A position's
card is about 13 rem wide. Sign, title and "⋯" shared its first row, so the title had
about 6 rem and broke after every syllable (*Ein-satz-ab-schnitt*). *Leitung: nicht
besetzt* took three lines, and an open *Verlauf* grew inside the tree and pushed everything
below it down.

## Considered Options

1. **A**: the sign as the card's head: sign, kind in small type and "⋯" in the first row;
   the name below across the full width; the lead in one line; the *Verlauf* in a dialog.
2. **A and B**: in addition a compact view with one line per position and a preview.
3. Wider cards.

## Decision Outcome

Chosen: option 1, decided by the product owner on 2026-11-30 (concept *Struktur, Hand,
Datum*).

* The head holds the sign, the kind in small type and the "⋯". A long kind
  (*Sanitätseinsatzleitung*) wraps with hyphens and never pushes the "⋯" out of the card
  (the product owner's comment on the concept).
* The name stands in bold across the card's width and breaks only between words.
* The lead is one line: a person icon and the name, or a warning icon and *unbesetzt*;
  the word *Leitung* is read out, not shown.
* Since when the position is led and how many handovers it had is one line; it opens the
  handovers in the structure's dialog, with day marks
  ([ADR-0114](0114-dates-and-times-never-ambiguous.md)). The "⋯" offers *Verlauf* too.

Option 2 was not wanted. Option 3 helps only while the map is closed: beside the map
three levels must fit.

### Consequences

* Good, because names read as words and every card has the same rhythm.
* Good, because opening a history no longer moves the tree.
* Bad, because the history is one step further away (a dialog instead of a disclosure).

## More Information

Design item [Org chart](../architecture/05-building-block-view.md) (`org-chart`).
