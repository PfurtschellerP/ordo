---
status: accepted
date: 2026-11-28
---

# The bell as the notification centre

## Context and Problem Statement

Each package answered one question for the bell, "what needs attention now?", with text
and a link, recomputed from the incident's state. That works for conditions (a transport
waits, a follow-up is due) but cannot say how urgent something is, cannot tell about
something that happened once (a patient was taken over, an Auftrag was cancelled, a role
changed), keeps no read state, and only packages, not their parts, could add to it
(concept *Order and calm*, decision 5, 2026-11-27; plan of 2026-11-28, step 7).

## Considered Options

1. One notification model in the shell, fed by packages and the app's parts: conditions
   and messages, each with a severity; read state on the device; urgent notices at the
   page's edge, with sound and vibration where chosen.
2. Keep the bell as it is and add a separate message list.

## Decision Outcome

Chosen: option 1, decided by the product owner on 2026-11-27 (steps 1 to 3 now, push later).

* A notice has a stable ID, a severity (*dringend*, *Achtung*, *Info*), a title, when it
  happened, and where it is dealt with.
* *Conditions* (the registry's `conditions`) last while their cause does: today's bell
  items, now with a severity (a transport with the profile's highest priority is urgent).
* *Messages* (the registry's `messages`, and `attention::notify` for the app's own parts)
  happen once and stay until read: a patient of one's holder taken over by another, an
  Auftrag of one's own or one's unit cancelled, one's roles changed. They are derived from
  the replica, so they also arise offline and after a reload; messages from before the
  device first showed the incident count as read.
* The panel has *Jetzt* and *Neu*. A message is cleared out with its ✕ or "Alle gelesen";
  read, it leaves the panel (feedback of 2026-11-28). The bell counts the conditions and
  the unread messages.
* Severity is a shape (triangle, square, circle), its colour and its word.
* An urgent notice, new on the page, also shows at the page's edge for a few seconds,
  announced to screen readers; under *Dieses Gerät* a person may add a tone and a
  vibration.
* Push notifications in the background come later, in an ADR of their own.

### Consequences

* Good: one place for everything that needs attention; how urgent is visible; nothing
  that happened once is missed.
* Neutral: the read state is per device.
* Bad: none known.

## More Information

* Concept *Order and calm* (2026-11-27), decision 5.
* Requirement UX-19, design item *Notification centre* (chapter 8).
