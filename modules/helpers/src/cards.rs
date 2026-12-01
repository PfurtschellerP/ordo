//! Registration cards (HELP-5, ADR-0072): reads the text of a card's QR code with a format
//! from the profile (`helpers/registration-cards.toml`). The module knows no card; the
//! profile says which field of a card goes where.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// What the register takes from one field of the card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Rule {
    /// Text with `{n}` for field n, counted from 1, e.g. `"{2} {1}"`.
    Template(String),
    /// A date (`DD`, `MM`, `YYYY`) or date and time (also `hh`, `mm`) in field `field`.
    Date {
        /// The field, counted from 1.
        field: usize,
        /// Its pattern, e.g. `DD.MM.YYYY - hh:mm`.
        pattern: String,
    },
}

/// A card format of the profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardFormat {
    /// Stable ID, e.g. `registration-card`.
    pub id: String,
    /// Label shown, e.g. "Meldekarte".
    pub label: String,
    /// Separator between fields, e.g. `;`.
    pub separator: String,
    /// How many fields a card of this format has.
    pub fields: usize,
    /// The helper's name (required).
    pub name: Rule,
    /// Date of birth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth_date: Option<Rule>,
    /// Street and house number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub street: Option<Rule>,
    /// Postcode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub postcode: Option<Rule>,
    /// Town.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub town: Option<Rule>,
    /// Phone number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<Rule>,
    /// Organisation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organisation: Option<Rule>,
    /// Diet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diet: Option<Rule>,
    /// The card's wording of a diet → the register's (`helpers/register.toml`), compared
    /// without case; an empty one means none was given. Other wordings are taken as they are.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub diets: BTreeMap<String, String>,
    /// Start of duty (date and time).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duty_start: Option<Rule>,
    /// End of duty (date and time).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duty_end: Option<Rule>,
}

/// The card formats of the profile.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardCatalogue {
    /// Formats, tried in order.
    #[serde(default)]
    pub card: Vec<CardFormat>,
}

/// What a card gives the helper register. Dates are `YYYY-MM-DD`, dates with time local
/// `YYYY-MM-DDThh:mm`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardFields {
    /// The format that read the card.
    pub card: String,
    /// Name.
    pub name: String,
    /// Date of birth.
    pub birth_date: Option<String>,
    /// Street and house number.
    pub street: Option<String>,
    /// Postcode.
    pub postcode: Option<String>,
    /// Town.
    pub town: Option<String>,
    /// Phone number.
    pub phone: Option<String>,
    /// Organisation.
    pub organisation: Option<String>,
    /// Diet.
    pub diet: Option<String>,
    /// Start of duty, local.
    pub duty_start: Option<String>,
    /// End of duty, local.
    pub duty_end: Option<String>,
}

/// The parts of a template: literal text and field numbers.
enum Part<'a> {
    Text(&'a str),
    Field(usize),
}

fn parts(template: &str) -> Result<Vec<Part<'_>>, String> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push(Part::Text(&rest[..open]));
        let close = rest[open..]
            .find('}')
            .ok_or_else(|| format!("unclosed {{ in {template:?}"))?;
        let n = rest[open + 1..open + close]
            .parse::<usize>()
            .map_err(|_| format!("not a field number in {template:?}"))?;
        out.push(Part::Field(n));
        rest = &rest[open + close + 1..];
    }
    out.push(Part::Text(rest));
    Ok(out)
}

/// The fields a rule reads.
fn fields_of(rule: &Rule) -> Result<Vec<usize>, String> {
    Ok(match rule {
        Rule::Template(t) => parts(t)?
            .into_iter()
            .filter_map(|p| match p {
                Part::Field(n) => Some(n),
                Part::Text(_) => None,
            })
            .collect(),
        Rule::Date { field, .. } => vec![*field],
    })
}

/// The date in `text` after `pattern`: `YYYY-MM-DD`, or with `hh` and `mm` in the pattern
/// `YYYY-MM-DDThh:mm`. `None` if it does not fit.
fn date(text: &str, pattern: &str) -> Option<String> {
    let (t, p) = (text.trim().as_bytes(), pattern.as_bytes());
    if t.len() != p.len() {
        return None;
    }
    let take = |token: &[u8]| -> Option<String> {
        let at = p.windows(token.len()).position(|w| w == token)?;
        let digits = &t[at..at + token.len()];
        digits
            .iter()
            .all(u8::is_ascii_digit)
            .then(|| String::from_utf8_lossy(digits).into_owned())
    };
    // Everything that is not a token must match as it is.
    let tokens: &[&[u8]] = &[b"YYYY", b"DD", b"MM", b"hh", b"mm"];
    let mut covered = vec![false; p.len()];
    for token in tokens {
        if let Some(at) = p.windows(token.len()).position(|w| w == *token) {
            covered[at..at + token.len()].fill(true);
        }
    }
    if (0..p.len()).any(|i| !covered[i] && t[i] != p[i]) {
        return None;
    }
    let (year, month, day) = (take(b"YYYY")?, take(b"MM")?, take(b"DD")?);
    let in_range =
        |v: &str, lo: u32, hi: u32| v.parse::<u32>().is_ok_and(|n| (lo..=hi).contains(&n));
    if !in_range(&month, 1, 12) || !in_range(&day, 1, 31) {
        return None;
    }
    let date = format!("{year}-{month}-{day}");
    match (take(b"hh"), take(b"mm")) {
        (Some(h), Some(m)) if in_range(&h, 0, 23) && in_range(&m, 0, 59) => {
            Some(format!("{date}T{h}:{m}"))
        }
        (None, None) => Some(date),
        _ => None,
    }
}

/// Trims what is left over between empty fields, e.g. ", " at the ends or twice.
fn tidy(text: &str) -> String {
    let mut out = text.split_whitespace().collect::<Vec<_>>().join(" ");
    while out.contains(", ,") {
        out = out.replace(", ,", ",");
    }
    out.trim_matches(|c: char| c == ',' || c.is_whitespace())
        .to_owned()
}

/// Whether a value read from a card can be taken as it is: not longer than the register
/// keeps, no control characters.
fn plausible(value: &str) -> bool {
    value.chars().count() <= crate::TEXT_MAX && !value.chars().any(char::is_control)
}

impl CardFormat {
    /// The value of `rule` on a card with `fields`; `None` if all its fields are empty, a
    /// date does not fit or the value is not [plausible].
    fn value(rule: &Rule, fields: &[&str]) -> Option<String> {
        Self::raw_value(rule, fields).filter(|v| plausible(v))
    }

    fn raw_value(rule: &Rule, fields: &[&str]) -> Option<String> {
        let field = |n: usize| fields.get(n.wrapping_sub(1)).map_or("", |f| f.trim());
        match rule {
            Rule::Template(t) => {
                let parts = parts(t).ok()?;
                let any = parts
                    .iter()
                    .any(|p| matches!(p, Part::Field(n) if !field(*n).is_empty()));
                any.then(|| {
                    tidy(
                        &parts
                            .iter()
                            .map(|p| match p {
                                Part::Text(s) => *s,
                                Part::Field(n) => field(*n),
                            })
                            .collect::<String>(),
                    )
                })
            }
            Rule::Date { field: n, pattern } => date(field(*n), pattern),
        }
    }

    // [impl->dsn~registration-card~2]
    /// Reads a card's text, conservatively: `None` if it is not of this format (another
    /// number of fields, say because a field holds the separator) or gives no name with a
    /// letter in it. A single value that does not fit (a date in another form, too long,
    /// control characters) is left out; the rest is taken.
    pub fn read(&self, text: &str) -> Option<CardFields> {
        let fields: Vec<&str> = text
            .trim_end_matches(['\r', '\n'])
            .split(self.separator.as_str())
            .collect();
        if fields.len() != self.fields {
            return None;
        }
        let get = |rule: &Option<Rule>| rule.as_ref().and_then(|r| Self::value(r, &fields));
        Some(CardFields {
            card: self.id.clone(),
            name: Self::value(&self.name, &fields)
                .filter(|n| n.chars().any(char::is_alphabetic))?,
            birth_date: get(&self.birth_date),
            street: get(&self.street),
            postcode: get(&self.postcode),
            town: get(&self.town),
            phone: get(&self.phone),
            organisation: get(&self.organisation),
            diet: get(&self.diet).and_then(|d| self.diet(d)),
            duty_start: get(&self.duty_start),
            duty_end: get(&self.duty_end),
        })
    }
}

impl CardFormat {
    /// The register's wording of a diet the card gives; `None` for "none given".
    fn diet(&self, card: String) -> Option<String> {
        match self
            .diets
            .iter()
            .find(|(from, _)| from.trim().eq_ignore_ascii_case(card.trim()))
        {
            Some((_, to)) => (!to.trim().is_empty()).then(|| to.trim().to_owned()),
            None => Some(card),
        }
    }
}

impl CardCatalogue {
    /// Reads a card's text with the first format that fits.
    pub fn read(&self, text: &str) -> Option<CardFields> {
        self.card.iter().find_map(|f| f.read(text))
    }

    /// Checks the catalogue: unique IDs, a separator, fields within the card, patterns
    /// with a day, month and year.
    pub fn check(&self) -> Result<(), String> {
        let mut ids = std::collections::BTreeSet::new();
        for f in &self.card {
            if !ids.insert(&f.id) {
                return Err(format!("card {:?} appears twice", f.id));
            }
            if f.separator.is_empty() || f.fields == 0 {
                return Err(format!(
                    "card {:?}: a separator and fields are needed",
                    f.id
                ));
            }
            let rules = [
                Some(&f.name),
                f.birth_date.as_ref(),
                f.street.as_ref(),
                f.postcode.as_ref(),
                f.town.as_ref(),
                f.phone.as_ref(),
                f.organisation.as_ref(),
                f.diet.as_ref(),
                f.duty_start.as_ref(),
                f.duty_end.as_ref(),
            ];
            for rule in rules.into_iter().flatten() {
                let fields = fields_of(rule).map_err(|e| format!("card {:?}: {e}", f.id))?;
                if fields.is_empty() || fields.iter().any(|n| *n == 0 || *n > f.fields) {
                    return Err(format!(
                        "card {:?}: fields are counted from 1 to {}",
                        f.id, f.fields
                    ));
                }
                if let Rule::Date { pattern, .. } = rule
                    && !["DD", "MM", "YYYY"].iter().all(|t| pattern.contains(t))
                {
                    return Err(format!(
                        "card {:?}: a date pattern needs DD, MM and YYYY",
                        f.id
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalogue() -> CardCatalogue {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../profiles/de/helpers/registration-cards.toml"
        ))
        .expect("profile file");
        toml::from_str(&text).expect("valid catalogue")
    }

    // [utest->dsn~registration-card~2]
    #[test]
    fn a_registration_card_gives_what_the_register_keeps() {
        let c = catalogue();
        c.check().expect("valid");
        // The QR code of the sample card (made-up person).
        let card = "Mustermann;Max;01.01.2001;m;12345;Testendorf;deutsch;Musterstraße 1;\
                    +4915112312285;Testverband;Malteser Testgruppe;Testeinsatz;\
                    Einsatzinformationen;01.01.2027 - 18:00;;Ernährung ohne Einschränkung";
        assert_eq!(
            c.read(card),
            Some(CardFields {
                card: "registration-card".into(),
                name: "Max Mustermann".into(),
                birth_date: Some("2001-01-01".into()),
                street: Some("Musterstraße 1".into()),
                postcode: Some("12345".into()),
                town: Some("Testendorf".into()),
                phone: Some("+4915112312285".into()),
                organisation: Some("Malteser Testgruppe, Testverband".into()),
                diet: None,
                duty_start: Some("2027-01-01T18:00".into()),
                duty_end: None,
            })
        );
        // Empty fields leave no separators behind; a date that does not fit is left out.
        let sparse = "Muster;Erika;1.1.2001;w;;;;Hauptstr. 2;;;Wasserwacht;;;;;";
        let read = c.read(sparse).expect("read");
        assert_eq!(read.street.as_deref(), Some("Hauptstr. 2"));
        assert_eq!(read.postcode, None);
        assert_eq!(read.organisation.as_deref(), Some("Wasserwacht"));
        assert_eq!(read.birth_date, None);
        assert_eq!(read.phone, None);
        // Without incident data, as cards often come.
        let plain = "Muster;Erika;01.02.1990;w;12345;Testendorf;deutsch;Hauptstr. 2;\
                     +49170000000;Testverband;Testgruppe;;;;;vegetarische Ernährung";
        let read = c.read(plain).expect("read");
        assert_eq!((read.duty_start, read.duty_end), (None, None));
        assert_eq!(
            read.diet.as_deref(),
            Some("vegetarisch"),
            "the card's wording in the register's"
        );
        let other = plain.replace("vegetarische Ernährung", "Halal");
        assert_eq!(
            c.read(&other).expect("read").diet.as_deref(),
            Some("Halal"),
            "others as given"
        );
        // Conservative: a value that does not fit is left out, the rest is taken.
        let long = plain.replace("Hauptstr. 2", &"x".repeat(crate::TEXT_MAX + 1));
        let read = c.read(&long).expect("read");
        assert_eq!(read.street, None, "too long");
        assert_eq!(read.phone.as_deref(), Some("+49170000000"));
        let control = plain.replace("+49170000000", "+49\u{7}170");
        assert_eq!(
            c.read(&control).expect("read").phone,
            None,
            "control character"
        );
        // Other texts are not cards.
        assert_eq!(c.read("https://example.org"), None);
        assert_eq!(c.read(";;;;;;;;;;;;;;;"), None, "no name");
        assert_eq!(c.read("1;2;;;;;;;;;;;;;;"), None, "a name needs a letter");
        assert_eq!(c.read(&format!("{card};zu viel")), None);
        assert_eq!(
            c.read(&plain.replace("Hauptstr. 2", "Hauptstr. 2; Hinterhaus")),
            None,
            "a separator inside a field shifts the rest: not taken at all"
        );
    }

    #[test]
    fn mistakes_in_the_catalogue_are_found() {
        let mut c = catalogue();
        c.card[0].fields = 10;
        assert!(c.check().is_err(), "a field beyond the card");
        let mut c = catalogue();
        c.card[0].birth_date = Some(Rule::Date {
            field: 3,
            pattern: "MM/YYYY".into(),
        });
        assert!(c.check().is_err(), "a date needs a day");
        let mut c = catalogue();
        c.card.push(c.card[0].clone());
        assert!(c.check().is_err(), "IDs are unique");
        assert_eq!(
            date("31.12.1999 - 23:59", "DD.MM.YYYY - hh:mm").as_deref(),
            Some("1999-12-31T23:59")
        );
        assert_eq!(date("31.13.1999", "DD.MM.YYYY"), None);
        assert_eq!(
            date("31-12-1999", "DD.MM.YYYY"),
            None,
            "the separators must match"
        );
    }
}
