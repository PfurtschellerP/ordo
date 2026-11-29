---
status: accepted
date: 2026-11-29
---

# The patient record as a file

## Context and Problem Statement

Since 2026-11-28 the record's sections (*Übersicht · Verlauf · Doku · Übergabe*) are a
segmented switch, so they no longer read as a further row of page tabs
([ADR-0103](0103-one-name-per-view-and-navigation-rules.md)). The product owner found that
it looks like a setting, not like the record a medic knows: the paper record
(*Einsatzprotokoll*) in a folder with index tabs (concept *Akte, Auswahl, Menü*,
2026-11-28, decision 1).

## Considered Options

1. Index tabs on the top edge of one sheet, the chosen tab joined to it, the same on phone
   and desktop.
2. Register tabs at the sheet's side on wide screens, falling back to option 1 on phones.

## Decision Outcome

Chosen: option 1, decided by the product owner on 2026-11-29. It replaces the segmented
switch for the record's sections, the rule of ADR-0103 for an item's own sections.

* The record is one sheet with the patient's head on it; the sections are index tabs on
  its top edge, the chosen one joined to the sheet.
* The chosen tab is told by more than colour: it is joined to the sheet, has a thick top
  edge and bold text (WCAG 1.4.1).
* Two faint sheets behind make the file. They are decorative and stay so.
* On narrow screens the tabs shrink first; short labels are used only where the full
  ones still do not fit. The full name stays the accessible name.
* The semantics stay WAI-ARIA tabs: one tab stop, arrow keys, Home and End.
* The light skeuomorphism is limited to the tabs and the sheets; everything else stays
  flat.

### Consequences

* Good, because the record reads as "this patient's file", and the sections are clearly
  parts of it, not page tabs or settings.
* Good, because the same file on every device.
* Bad, because the sheet's frame takes a little space on phones.

## More Information

Concept *Akte, Auswahl, Menü* (2026-11-28); design item
[Record overview](../architecture/05-building-block-view.md#record-overview); partly
supersedes [ADR-0103](0103-one-name-per-view-and-navigation-rules.md) (an item's own
sections).
