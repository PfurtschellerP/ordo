---
status: accepted
date: 2026-11-28
---

# The command structure from left to right

## Context and Problem Statement

The command structure was drawn as a top-down org chart: the positions under one side by
side below it, every position without a superior as a top of its own beside the others.
Two or three tops made the chart wider than its card, which on *Struktur* has half the
page beside the map; each position card carried five icon buttons. The product owner asked
for a better way to show several tops (2026-11-28, concept *Struktur, Mittel, Auftrag*,
decision 2). Several tops occur when a position is not yet placed under the
Einsatzleitung, or when organisations lead side by side.

## Considered Options

1. A tree from left to right: tops one below another, subordinates to the right of their
   position, one below another; units and UHS as chips; all actions behind one "⋯".
2. Each top in a band of its own, the tree inside it top-down as before.
3. The incident as the one top above all positions.

## Decision Outcome

Chosen: option 1, decided by the product owner on 2026-11-28.

* The width depends on the depth (usually three or four levels), which rarely grows; the
  breadth grows during an incident and now adds height, which the page scrolls.
* Several tops need no special case: they stand one below another, apart by a dashed line.
* Narrow (a phone, or the column beside the map), the same lists are an indented tree.
* Units and UHS under a position are small chips with their icon.
* A position's actions (lead, sub-position, UHS, map, closing) are all in its "⋯" menu
  (ADR-0104), so the cards stay small.
* A missing lead is said in words with a warning icon.
* Option 3 was not taken: it is the widest, and it suggests that independent tops belong
  together.

### Consequences

* Good: several tops and a growing structure fit the half page beside the map; phone and
  desktop show the same structure.
* Neutral: every action takes one more tap (the "⋯").
* Bad: none known. Placing a position under another later needs a new command event; it is
  on the roadmap.

## More Information

* Concept *Struktur, Mittel, Auftrag* (2026-11-28), decision 2.
* Design item *Org chart* (chapter 5); supersedes the top-down drawing described there
  before.
* Builds on [ADR-0095](0095-command-and-space-on-one-page.md) and
  [ADR-0104](0104-the-auftrag-card.md).
