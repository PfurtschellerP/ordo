---
status: accepted
date: 2026-12-01
---

# Plum as the accent of Einsatzleitung

## Context and Problem Statement

[ADR-0108](0108-accent-per-package-in-the-frame.md) gave each package an accent in the
frame, Einsatzleitung blue. Blue is also the colour of actions, the focus ring, links and
the highlighted current workspace in the menu. In the demo of 2026-12-01 the product owner
noticed that *Führung* therefore looks like a highlight, not like a package.

## Considered Options

1. Plum.
2. Graphite.
3. Keep blue for Einsatzleitung; highlight the current workspace in grey instead.

## Decision Outcome

Chosen: option 1, decided by the product owner on 2026-12-01. Graphite is close to the grey
of secondary text and borders and would read as no accent; option 3 leaves the clash with
buttons, links and focus.

* Token `color.plum`: 600 (day), 300 (night), 800 (high contrast), used by
  `color.package.command.*`. The contrast check covers its pairs in every theme.
* Plum is apart from the other accents, also with red–green colour blindness (simulated,
  distance in OKLab): from violet 13.9 by day and 10.5 at night (red-blind 10.2 and 9.2),
  about as far as Sanität's petrol is from blue. The night tone is a little pinker than the
  first proposal, which was too close to violet at night.
* The accent is never alone: the header names the workspace beside its square (ADR-0108).

### Consequences

* Good: the action blue means "you can act here" again, not "Führung".
* Neutral: supersedes only the colour of Einsatzleitung in ADR-0108; the rest stands.
* Bad: none known.
