---
status: accepted
date: 2026-11-29
---

# One control for choosing one of a few

## Context and Problem Statement

A choice of one among a few appeared in three ways: plain radio buttons (*Erscheinungsbild*,
*Hand*), radio buttons inside chips (*Übermittelt*, the kind of an Auftrag, the filter of
the Einsatzmittel) and selects. A radio button is small to hit and looks like a form, not
like a choice seen at a glance. The product owner asked for one control (2026-11-28) and
accepted the proposal of the concept *Akte, Auswahl, Menü* (2026-11-29, decision 2).
High contrast belongs with the other themes (product owner, 2026-11-29).

## Considered Options

1. One component *Auswahl* in two forms: segments for up to four short options, chips for
   more or longer ones; a select above six options.
2. Native radio buttons everywhere, styled larger.
3. Segments everywhere.

## Decision Outcome

Chosen: option 1, decided by the product owner on 2026-11-29.

* Underneath always native radio buttons in a `fieldset` with its `legend`: one tab stop,
  arrow keys, the group's name read out. No ARIA roles are needed.
* *Segments*: up to four short options in one bar, each at least the touch target high.
* *Chips*: more options or longer words; the whole chip is the target and they wrap.
* The chosen option is filled, bold and has a check mark: never colour alone.
  *Note of 2026-11-29:* no longer bold. The wider bold text made the control jump when
  chosen (product owner's feedback); fill and check mark remain, see
  [Choice control](../architecture/08-concepts.md#choice-control).
* Above six options, or where the list is not known in advance (language, hospital), a
  select stays.
* The appearance has all four themes in one control, the same in the person's menu and on
  the profile page: *Auto · Tag · Nacht · Kontrast*, the full names (*Automatisch*, *Hoher
  Kontrast*) as tooltip and accessible name.
* Triage keeps its own buttons, which are a control of their own (the categories'
  colours and words).
* An on/off setting (Vim keys, sound) stays a checkbox.

### Consequences

* Good, because every choice of one looks and works the same, and the targets are large.
* Good, because the semantics are native, so screen readers and keyboards need nothing
  extra.
* Bad, because four segments with long words do not fit on a phone; the rule then picks
  chips.

## More Information

Concept *Akte, Auswahl, Menü* (2026-11-28); design item
[Choice control](../architecture/08-concepts.md#choice-control); the
[gallery](../architecture/08-concepts.md#component-gallery) shows both forms.
