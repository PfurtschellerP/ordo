---
status: accepted
date: 2026-12-17
---

# Record forms translated in the profile

## Context and Problem Statement

ORDO's interface is in German, English, French and Spanish (I18N-1,
[ADR-0096](0096-ui-texts-in-fluent-files.md)). The forms of the patient record are not: they come
from the profile's HL7 FHIR Questionnaire ([ADR-0037](0037-epcr-forms-as-fhir-questionnaire.md)),
which has German texts only. In the English interface the record therefore showed
"Personalien", "Vitalwerte" and "reagiert auf Ansprache". The product owner found this on
2026-12-01 and agreed on 2026-12-17 to translate the forms, first into English, then into
French and Spanish.

About 200 texts are concerned: forms, fields, hints, options, short labels and units. They
are regional data, so they belong in the profile, not in the app's Fluent files (rule 6 of
`AGENTS.md`).

## Considered Options

* FHIR's own translation extension inside the Questionnaire
* One Questionnaire per language, each a full copy
* Fluent files in the profile (`profiles/de/locales/en/epcr.ftl`), one message per `linkId`

## Decision Outcome

Chosen option: "FHIR's own translation extension", because it is the open standard for a
translated FHIR text ([ADR-0022](0022-open-standards-first.md)): the extension `http://hl7.org/fhir/StructureDefinition/translation`
on the text itself (`_text`, `_display`, `_valueString`), with `lang` and `content`. Every
FHIR tool that reads the Questionnaire keeps the translations with the text they belong
to, and a form author edits one file.

* The Questionnaire's `language` names the profile's own language (DE: `de`).
* ORDO reads the translation for a form's and field's text, a hint, an option's `display`,
  a short label (SDC `shortText`) and a unit's `display`. A text without a translation
  into the shown language keeps the profile's own text, one by one.
* The build reads the forms once per language of the app and embeds each catalogue; the
  app takes the one of the language it shows. IDs, codes and stored values are the same in
  every language, so a record reads alike on every device.
* The handover document stays in the profile's language: it goes to a hospital of the
  profile's region ([ADR-0089](0089-handover-document-from-typst-templates.md)).
* A profile's manifest names its languages, its own first (`languages`). The profile tool
  checks them against the translations: every text in each further language, none in a
  language not named.
* The DE profile has its forms in English, French and Spanish, so every language of the
  interface shows them in its own. The translations are ORDO's own and await review by
  medical staff who speak the language.
* The other profile catalogues in TOML (order settings, hospitals, transport priorities,
  triage aids) keep one language for now. Translating them is decided separately.

### Consequences

* Good, because the record reads in the person's language without a change to events or
  the record model.
* Good, because the translations are standard FHIR and travel with the Questionnaire.
* Bad, because the JSON is much longer: FHIR's form of the extension takes about 15 lines
  per text and language, so three languages made the DE file seven times as large (52 KB
  to 366 KB). Editing by hand gets harder; a form editor for FHIR helps.
* Neutral: each language adds a copy of the form catalogue to the app (11 KB, about 3 KB
  compressed).

## More Information

Subset: [spec/profiles/questionnaire-subset.md](../../spec/profiles/questionnaire-subset.md).
Requirement I18N-9; design item "Translated record forms" in chapter 5. FHIR R4:
[translation extension](https://hl7.org/fhir/R4/extension-translation.html),
[`Resource.language`](https://hl7.org/fhir/R4/resource.html#language).
