---
status: accepted
date: 2026-11-29
---

# Tactical signs in the command structure, in one colour

## Context and Problem Statement

The situation map shows each position with its tactical sign (*Führungszeichen*, DV 102,
[ADR-0054](0054-tactical-symbols-generated.md)); the command structure showed only the
kind in words. The product owner asked for the signs there too, in one colour like the
app's icons (2026-11-29). The profile's SVG files are in colour: Führung yellow, a white
body, black lines.

## Considered Options

1. The profile's file as a mask over the text colour: only its lines and black parts show,
   in the colour of the text around it.
2. The coloured file as it is, as an `<img>`.
3. Separate one-colour files in the profile.

## Decision Outcome

Chosen: option 1. One file per sign stays the profile's only source (rule 6, no regional
data in code); the app derives the one-colour form when it loads: coloured and white
fills become empty, black lines and black areas stay. As a CSS mask filled with the text
colour, the sign follows every theme, high contrast included, and sits with the icons
([Icon rules](../architecture/08-concepts.md#icon-rules)). The DV 102 colours are not lost: the map
keeps them, where they tell the organisation.

* The sign stands before the position's title, about the height of two text lines.
* It is decorative there: the kind stays in words beside it, so screen readers hear the
  kind once and nothing is told by the drawing alone.
* A kind without a sign in the profile shows none.

### Consequences

* Good, because the tree reads like a *Führungsübersicht* on paper, and the signs match
  the map's.
* Good, because a new or regenerated sign in the profile shows in both places.
* Bad, because the organisation's colour is not shown in the tree; its word is.

## More Information

[Org chart](../architecture/05-building-block-view.md#org-chart),
[Tactical symbols](../architecture/05-building-block-view.md#tactical-symbols),
[ADR-0106](0106-command-structure-from-left-to-right.md).
