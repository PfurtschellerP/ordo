---
status: accepted; the colour of Einsatzleitung superseded by ADR-0120
date: 2026-11-28
---

# An accent per package, in the frame only

## Context and Problem Statement

*Order and calm* (decision 4, 2026-11-27) asked for one accent colour per package, decided
only after a mock-up of two pages. On a crew's shared tablet that changes between the UHS
and the command, it should be clear at a glance which package is open. In content, colour
already means status and triage (red, yellow, green, never alone).

## Considered Options

1. No accent (as before).
2. The accent in the frame only: the line under the header, the package's word in the path
   with a small square, the chosen view in the sidebar and the bottom bar, the squares in
   the menu.
3. As 2, and the icons of the section heads.

## Decision Outcome

Chosen: option 2, decided by the product owner on 2026-11-28 after the mock-up *Akzente je
Paket*.

* Sanität petrol, Einsatzleitung blue, Administration violet, as design tokens
  (`color.package.*`) in every theme, each pair checked by the contrast check. Red, yellow
  and green stay for triage and status.
* A workspace names its accent; it follows the launcher's group (the crew's workspace is
  Sanität), not the module that implements it.
* Content stays neutral; icons stay one-colour line icons in the text colour.
* In forced colours the frame uses the system colours.

### Consequences

* Good: which package is open shows at a glance; content colours keep their meaning.
* Neutral: a new package (fire service, police) adds its accent token with its contrast
  pairs.
* Bad: none known.

## More Information

* Mock-up *Akzente je Paket* (2026-11-28); concept *Order and calm*, decision 4.
* Design item *Package accent* (chapter 8.6).
