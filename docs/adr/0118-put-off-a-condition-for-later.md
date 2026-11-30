---
status: accepted
date: 2026-11-30
---

# Put off a condition for later

## Context and Problem Statement

Under *Jetzt*, the bell shows conditions: what needs attention now, such as a waiting
transport or a due follow-up ([ADR-0107](0107-notification-centre.md)). They leave by
themselves once dealt with, and could not be hidden. A person who knows about one but
cannot act yet sees it counted on every page. The product owner asked for snoozing
(2026-11-30).

## Considered Options

1. *Später*: put one condition off for ten minutes on this device.
2. Hide a condition until its cause changes.
3. Let the person choose how long.

## Decision Outcome

Chosen: option 1.

* Each condition under *Jetzt* has *Später* (a clock with its word). It leaves *Jetzt*,
  the bell's count and the page's edge for ten minutes, on this device only.
* A line under *Jetzt* says how many are put off and until when, with *Wieder zeigen*.
* When the time is up and the cause is still there, it comes back, urgent ones too.
* Nothing is sent: the incident command and other devices still see it.

Option 2 can hide an urgent matter for good, which is unsafe at an incident. Option 3 adds
a choice in a moment of stress; ten minutes is the same rhythm as *In 10 Minuten
nachfragen* on an Auftrag.

### Consequences

* Good, because a known matter stops counting for a while, but cannot be forgotten.
* Neutral: snoozing is kept per device; another device of the same person still shows it.
* Bad, because an urgent condition can be out of sight for ten minutes; it is still on its
  page, and on the devices of everyone else concerned.

## More Information

Design item [Notification centre](../architecture/08-concepts.md#notification-centre),
requirement UX-19.
