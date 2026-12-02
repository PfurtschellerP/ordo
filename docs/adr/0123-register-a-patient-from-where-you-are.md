---
status: accepted
date: 2026-12-02
---

# Register a patient from where you are

## Context and Problem Statement

Registering a patient took five taps from the patient list to an open record, seven when
*Meine UHS* was set to all, and two more to get back to the form for the next one. The form
stood on its own tab *Registrieren* beside the list, out of sight while a record was open.
The product owner found this too many on 2026-12-01 and chose from a concept on
2026-12-02. PAT-1 asks for a registration of at most 10 seconds.

## Considered Options

* Where registering starts: "+ Patient" at the head of the patient list and its place plan,
  in the bar above an open record, and on a free place; or the tab as before.
* What is asked: number and category, with where the patient goes shown as one line with
  *ändern*; or every choice visible, as before.
* How it ends: two buttons, *Registrieren und Akte öffnen* and *Registrieren, nächster
  Patient*; or one button that always opens the record.

## Decision Outcome

Chosen: the first of each, as the product owner decided.

* "+ Patient" stands at the head of *Patienten* (above the place plan, UHS-14) and beside
  *Alle Patienten* above an open record. It opens the registration in the edit dialog
  ([ADR-0102](0102-building-blocks-screen-space-and-calm-pages.md)), with the number field
  focused. The tab *Registrieren* is gone; the command palette's *Patient registrieren*
  opens the dialog.
* *Belegen* on a free place offers *Neuer Patient* first, then the patients without a
  place. With nobody waiting it opens the dialog at once. The dialog then has that place
  and its category set.
* Where the patient goes is filled in: the working UHS (UHS-9), else the holder this
  device registered with last, else the only one the person may write. It stands as one
  line, "Bei UHS Eingang · Platz 3", with *ändern* for the choices. The place is proposed
  as before, from the category.
* *Registrieren und Akte öffnen* is the main button and comes first, so Enter takes it.
  The record opens with the profile's first form open for input (DE: *Personalien*). Its
  *Abbrechen* skips it. *Registrieren, nächster Patient* keeps the dialog open and empty,
  for many patients in a row.
* Unchanged: no category is preselected, and a card registered before opens its record
  instead (PAT-12).

### Consequences

* Good, because one patient takes three taps to an open record, two from a free place, and
  none to get back to the form.
* Good, because the place plan, where staff look anyway, is where they register.
* Bad, because a choice of UHS or place other than the one proposed is one tap further
  away (*ändern*).
* Open: whether *Personalien* or the first assessment should come first after
  registering; to revisit with feedback from UHS staff.

## More Information

Concept with the tap counts: product owner's review of 2026-12-01 and 2026-12-02. Scanning
the card's barcode is left for later; it depends on the cards in use.
