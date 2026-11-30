---
status: accepted
date: 2026-11-30
---

# Dates and times that are never ambiguous

## Context and Problem Statement

Most of ORDO showed only the time of day (*16:43*): the patient record, Aufträge, the
notification centre. In an incident from 22:00 to 02:00, an entry at 00:15 and one at
23:50 read as if 00:15 came first. That is wrong in a legal document such as the record,
and confusing everywhere else. The product owner asked for a way to show date and time
that saves space (2026-11-29).

## Considered Options

1. Day marks in lists in time order; a time on its own with day and time.
2. Day and time on every time.
3. The date-time group (*DTG*, *300015*) known from radio messages.
4. Relative days (*gestern 23:50*).

## Decision Outcome

Chosen: option 1, decided by the product owner on 2026-11-29 and 2026-11-30 (concept
*Struktur, Hand, Datum*).

* A list in time order gets a thin mark with weekday and date (*So 30.11.*) before its
  first entry and wherever the day changes; a list entirely of today has none.
* A time that stands on its own, on overview pages, cards or previews, always shows day
  and time (*29.11. 22:47*), even today (product owner: where there is no list, both make
  sense). The year only shows when it is not this year.
* A chart in time order, the patient's way, has no room for marks: its times carry the
  day where a mark would stand (product owner, 2026-11-30: the *Übergabe* tab still
  showed times only).
* The full date and time is always in the `<time datetime>` element and its tooltip; the
  PDF of the record shows it in full.

Option 2 adds six characters to every line and widens the time column on phones. Option 3
is rarely known to medics and helpers, and screen readers read out a number. Option 4
changes its meaning as time passes and cannot be printed.

### Consequences

* Good, because no time can be read on the wrong day, and lists stay as narrow as before.
* Good, because a single time reads the same today and tomorrow.
* Bad, because a single time is wider than before (*seit 29.11. 10:12*).

## More Information

Design item [Moments in time](../architecture/08-concepts.md#moments-in-time),
requirement UX-21.
