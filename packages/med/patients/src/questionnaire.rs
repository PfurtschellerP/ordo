//! Reads ePCR forms from an HL7 FHIR R4 `Questionnaire` (ADR-0037).
//!
//! ORDO supports a documented subset (`spec/profiles/questionnaire-subset.md`):
//!
//! * Top-level items are `group`s, one per form. A repeating group is a *series* form
//!   (timed entries); a non-repeating group is a *snapshot* form.
//! * Questions are direct children of a group. Their `linkId` is `<group>.<field>`, so it
//!   is unique in the whole questionnaire, as FHIR requires.
//! * Question types: `string`, `text`, `decimal`, `integer`, `choice` (with
//!   `answerOption`; `repeats` for several answers), `open-choice` with `repeats` (one
//!   more answer as free text), `date`, `time`, and `reference`
//!   limited to `Practitioner` (a person of the crew, answered as text).
//! * Extensions: `questionnaire-unit`, `minValue`, `maxValue`, SDC `shortText` for a short
//!   label, a `display` child with `questionnaire-itemControl` for a hint, and ORDO's
//!   `record-overview` marks (ADR-0088): `tile` and `quick` on a group, `header` on a
//!   question.
//! * Translations: FHIR's `translation` extension on a text (`_text`, `_display`,
//!   `_valueString`); the forms are read in one language, each text in its translation
//!   into it or else as it stands (ADR-0124).
//! * Codes: `item.code` (e.g. LOINC) and `item.definition` (FHIR element).
//! * Sums: a read-only `decimal` item with the SDC `calculatedExpression`, restricted to
//!   a sum of questions of the same group. Anything else is rejected: ORDO calculates
//!   nothing but sums of documented values (EPCR-9).
//!
//! Everything outside the subset that changes meaning (e.g. `enableWhen`) is rejected with
//! a message, so form authors know it is not supported yet.

use serde::Deserialize;

use crate::record::{
    CatalogueError, Choice, Field, FieldType, Form, FormCatalogue, FormKind, Overview, Sum,
};

const UNIT: &str = "http://hl7.org/fhir/StructureDefinition/questionnaire-unit";
const MIN: &str = "http://hl7.org/fhir/StructureDefinition/minValue";
const MAX: &str = "http://hl7.org/fhir/StructureDefinition/maxValue";
const CALCULATED: &str =
    "http://hl7.org/fhir/uv/sdc/StructureDefinition/sdc-questionnaire-calculatedExpression";
const SHORT_TEXT: &str =
    "http://hl7.org/fhir/uv/sdc/StructureDefinition/sdc-questionnaire-shortText";
/// ORDO's marks for the record overview (ADR-0088).
const OVERVIEW: &str = "urn:ordo:fhir:StructureDefinition:record-overview";
const LOINC: &str = "http://loinc.org";
const REFERENCE_RESOURCE: &str =
    "http://hl7.org/fhir/StructureDefinition/questionnaire-referenceResource";
const TRANSLATION: &str = "http://hl7.org/fhir/StructureDefinition/translation";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Questionnaire {
    resource_type: String,
    #[serde(default)]
    item: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    link_id: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(rename = "_text", default)]
    text_element: Element,
    #[serde(rename = "type")]
    item_type: String,
    #[serde(default)]
    repeats: bool,
    #[serde(default)]
    read_only: bool,
    #[serde(default)]
    code: Vec<Coding>,
    #[serde(default)]
    definition: Option<String>,
    #[serde(default)]
    answer_option: Vec<AnswerOption>,
    #[serde(default)]
    extension: Vec<Extension>,
    #[serde(default)]
    item: Vec<Item>,
    #[serde(default)]
    enable_when: Vec<serde_json::Value>,
    #[serde(default)]
    answer_value_set: Option<String>,
}

#[derive(Deserialize)]
struct Coding {
    #[serde(default)]
    system: Option<String>,
    code: String,
    #[serde(default)]
    display: Option<String>,
    #[serde(rename = "_display", default)]
    display_element: Element,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnswerOption {
    value_coding: Coding,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Extension {
    url: String,
    #[serde(default)]
    value_decimal: Option<f64>,
    #[serde(default)]
    value_integer: Option<i64>,
    #[serde(default)]
    value_coding: Option<Coding>,
    #[serde(default)]
    value_expression: Option<Expression>,
    #[serde(default)]
    value_code: Option<String>,
    #[serde(default)]
    value_string: Option<String>,
    #[serde(rename = "_valueString", default)]
    value_string_element: Element,
    /// Parts of a complex extension, e.g. `lang` and `content` of a translation.
    #[serde(default)]
    extension: Vec<Extension>,
}

/// The extensions of a primitive value (FHIR JSON `_<name>`), here its translations.
#[derive(Deserialize, Default)]
struct Element {
    #[serde(default)]
    extension: Vec<Extension>,
}

// [impl->dsn~record-form-translations~2]
/// The text in `language`: its translation into it (by the primary language subtag, so
/// `en-GB` serves `en`), else the text as it stands. A translation without `lang` or
/// `content` is rejected.
fn translated(
    link_id: &str,
    text: Option<&String>,
    element: &Element,
    language: Option<&str>,
) -> Result<Option<String>, CatalogueError> {
    let primary = |tag: &str| {
        tag.split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let mut found = None;
    for translation in element.extension.iter().filter(|e| e.url == TRANSLATION) {
        let part = |name: &str| translation.extension.iter().find(|e| e.url == name);
        let (Some(lang), Some(content)) = (
            part("lang").and_then(|e| e.value_code.as_deref()),
            part("content").and_then(|e| e.value_string.as_deref()),
        ) else {
            return Err(unsupported(link_id, "a translation needs lang and content"));
        };
        if found.is_none()
            && language.is_some_and(|l| primary(l) == primary(lang))
            && !content.trim().is_empty()
        {
            found = Some(content.to_owned());
        }
    }
    Ok(found.or_else(|| text.cloned()))
}

#[derive(Deserialize)]
struct Expression {
    language: String,
    expression: String,
}

fn unsupported(link_id: &str, what: &str) -> CatalogueError {
    CatalogueError::Unsupported(format!("{link_id}: {what}"))
}

impl Item {
    fn extension(&self, url: &str) -> Option<&Extension> {
        self.extension.iter().find(|e| e.url == url)
    }

    fn number(&self, url: &str) -> Option<f64> {
        self.extension(url)
            .and_then(|e| e.value_decimal.or(e.value_integer.map(|i| i as f64)))
    }

    fn short(&self, language: Option<&str>) -> Result<Option<String>, CatalogueError> {
        let Some(e) = self.extension(SHORT_TEXT) else {
            return Ok(None);
        };
        Ok(translated(
            &self.link_id,
            e.value_string.as_ref(),
            &e.value_string_element,
            language,
        )?
        .filter(|s| !s.trim().is_empty()))
    }

    // [impl->dsn~record-overview~4]
    /// The overview marks of the item, each one of `allowed`.
    fn marks(&self, allowed: &[&str]) -> Result<Vec<String>, CatalogueError> {
        self.extension
            .iter()
            .filter(|e| e.url == OVERVIEW)
            .map(|e| match e.value_code.as_deref() {
                Some(code) if allowed.contains(&code) => Ok(code.to_owned()),
                other => Err(unsupported(
                    &self.link_id,
                    &format!(
                        "record-overview {} is not one of {}",
                        other.unwrap_or("without valueCode"),
                        allowed.join(", ")
                    ),
                )),
            })
            .collect()
    }

    fn label(&self, language: Option<&str>) -> Result<String, CatalogueError> {
        Ok(translated(
            &self.link_id,
            self.text.as_ref(),
            &self.text_element,
            language,
        )?
        .unwrap_or_else(|| self.link_id.clone()))
    }
}

/// The field ID of a question: its `linkId` without the `<group>.` prefix.
fn field_id(group: &str, link_id: &str) -> Result<String, CatalogueError> {
    link_id
        .strip_prefix(group)
        .and_then(|rest| rest.strip_prefix('.'))
        .map(str::to_owned)
        .ok_or_else(|| unsupported(link_id, &format!("linkId must start with \"{group}.\"")))
}

/// Reads a sum: `%resource.repeat(item).where(linkId='g.a').answer.value + …`.
fn sum(group: &str, item: &Item, language: Option<&str>) -> Result<Sum, CatalogueError> {
    let expression = item
        .extension(CALCULATED)
        .and_then(|e| e.value_expression.as_ref())
        .ok_or_else(|| {
            unsupported(
                &item.link_id,
                "read-only items must be sums (calculatedExpression)",
            )
        })?;
    if expression.language != "text/fhirpath" {
        return Err(unsupported(&item.link_id, "expressions must be FHIRPath"));
    }
    let of = expression
        .expression
        .split(" + ")
        .map(|part| {
            part.trim()
                .strip_prefix("%resource.repeat(item).where(linkId='")
                .and_then(|rest| rest.strip_suffix("').answer.value"))
                // A plain linkId, nothing else (no further operators or functions).
                .filter(|id| {
                    id.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.'
                    })
                })
                .ok_or_else(|| {
                    unsupported(
                        &item.link_id,
                        "only sums of answers of the same group are allowed (EPCR-9)",
                    )
                })
                .and_then(|link_id| field_id(group, link_id))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Sum {
        id: field_id(group, &item.link_id)?,
        label: item.label(language)?,
        of,
        code: code(item),
        short: item.short(language)?,
    })
}

/// The code of an item: LOINC as `loinc:<code>`, a FHIR element as `fhir:<path>`.
fn code(item: &Item) -> Option<String> {
    if let Some(coding) = item.code.first() {
        return Some(match coding.system.as_deref() {
            Some(LOINC) => format!("loinc:{}", coding.code),
            Some(system) => format!("{system}|{}", coding.code),
            None => coding.code.clone(),
        });
    }
    item.definition
        .as_deref()
        .and_then(|d| d.split_once('#'))
        .map(|(_, path)| format!("fhir:{path}"))
}

fn field(group: &str, item: &Item, language: Option<&str>) -> Result<Field, CatalogueError> {
    let link_id = &item.link_id;
    if !item.enable_when.is_empty() {
        return Err(unsupported(link_id, "enableWhen is not supported yet"));
    }
    if item.answer_value_set.is_some() {
        return Err(unsupported(
            link_id,
            "answerValueSet is not supported yet; use answerOption",
        ));
    }
    let field_type = match (item.item_type.as_str(), item.repeats) {
        ("string", false) => FieldType::Text,
        ("text", false) => FieldType::Longtext,
        ("decimal" | "integer", false) => FieldType::Number,
        ("choice", false) => FieldType::Choice,
        ("choice" | "open-choice", true) => FieldType::Choices,
        ("open-choice", false) => {
            return Err(unsupported(
                link_id,
                "open-choice is supported only with repeats: true",
            ));
        }
        ("date", false) => FieldType::Date,
        ("time", false) => FieldType::Time,
        // [impl->dsn~person-suggestions~1]
        ("reference", false) => {
            let practitioner = item
                .extension(REFERENCE_RESOURCE)
                .and_then(|e| e.value_code.as_deref())
                == Some("Practitioner");
            if !practitioner {
                return Err(unsupported(
                    link_id,
                    "reference questions must be limited to Practitioner (questionnaire-referenceResource)",
                ));
            }
            FieldType::Person
        }
        (other, true) => {
            return Err(unsupported(
                link_id,
                &format!("repeating {other} questions are not supported"),
            ));
        }
        (other, false) => {
            return Err(unsupported(
                link_id,
                &format!("question type {other} is not supported"),
            ));
        }
    };
    let mut hint = None;
    for child in &item.item {
        match child.item_type.as_str() {
            "display" => {
                hint = translated(
                    &child.link_id,
                    child.text.as_ref(),
                    &child.text_element,
                    language,
                )?;
            }
            _ => {
                return Err(unsupported(
                    &child.link_id,
                    "questions cannot be nested in questions",
                ));
            }
        }
    }
    let unit = match item.extension(UNIT).and_then(|e| e.value_coding.as_ref()) {
        Some(c) => Some(
            translated(link_id, c.display.as_ref(), &c.display_element, language)?
                .unwrap_or_else(|| c.code.clone()),
        ),
        None => None,
    };
    let options = item
        .answer_option
        .iter()
        .map(|o| {
            let c = &o.value_coding;
            Ok(Choice {
                id: c.code.clone(),
                label: translated(link_id, c.display.as_ref(), &c.display_element, language)?
                    .unwrap_or_else(|| c.code.clone()),
            })
        })
        .collect::<Result<Vec<_>, CatalogueError>>()?;
    Ok(Field {
        id: field_id(group, link_id)?,
        label: item.label(language)?,
        field_type,
        unit,
        min: item.number(MIN),
        max: item.number(MAX),
        options,
        // [impl->dsn~open-choice~1]
        open: item.item_type == "open-choice",
        code: code(item),
        hint,
        short: item.short(language)?,
        header: !item.marks(&["header"])?.is_empty(),
    })
}

impl FormCatalogue {
    /// Reads the forms from a FHIR R4 `Questionnaire` in JSON and checks them, with the
    /// texts as they stand (the profile's own language).
    pub fn from_questionnaire_json(json: &str) -> Result<Self, CatalogueError> {
        Self::from_questionnaire_json_in(json, None)
    }

    // [impl->dsn~record-form-translations~2]
    /// Reads the forms like [`Self::from_questionnaire_json`], each text in its translation
    /// into `language` where the questionnaire has one (ADR-0124).
    pub fn from_questionnaire_json_in(
        json: &str,
        language: Option<&str>,
    ) -> Result<Self, CatalogueError> {
        let questionnaire: Questionnaire = serde_json::from_str(json).map_err(|e| {
            CatalogueError::Unsupported(format!("not a readable Questionnaire: {e}"))
        })?;
        if questionnaire.resource_type != "Questionnaire" {
            return Err(CatalogueError::Unsupported(format!(
                "resourceType is {}, expected Questionnaire",
                questionnaire.resource_type
            )));
        }
        let mut forms = Vec::new();
        for group in &questionnaire.item {
            if group.item_type != "group" {
                return Err(unsupported(
                    &group.link_id,
                    "top-level items must be groups (one per form)",
                ));
            }
            let mut form = Form {
                id: group.link_id.clone(),
                label: group.label(language)?,
                kind: if group.repeats {
                    FormKind::Series
                } else {
                    FormKind::Snapshot
                },
                fields: Vec::new(),
                sums: Vec::new(),
                overview: group
                    .marks(&["tile", "quick"])?
                    .iter()
                    .map(|m| {
                        if m == "tile" {
                            Overview::Tile
                        } else {
                            Overview::Quick
                        }
                    })
                    .collect(),
            };
            for item in &group.item {
                match (item.item_type.as_str(), item.read_only) {
                    ("group", _) => {
                        return Err(unsupported(
                            &item.link_id,
                            "nested groups are not supported yet",
                        ));
                    }
                    ("display", _) => {}
                    (_, true) => form.sums.push(sum(&group.link_id, item, language)?),
                    (_, false) => form.fields.push(field(&group.link_id, item, language)?),
                }
            }
            forms.push(form);
        }
        let catalogue = Self { format: 1, forms };
        catalogue.check()?;
        Ok(catalogue)
    }
}
