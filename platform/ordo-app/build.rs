//! Embeds the profile catalogues the app needs, checked here so a broken profile fails the
//! build: the ePCR forms, an HL7 FHIR Questionnaire (ADR-0037), handed to the app in ORDO's
//! internal form model, once per language it is translated into (ADR-0124); the transport
//! priority settings; the transport request catalogue; the routes for medical orders; the
//! hospital catalogue; the triage algorithms; the status codes of units; the tactical
//! symbols with their SVG files; the formats of registration cards; the settings of the
//! helper register. And the app's texts from their Fluent files (ADR-0096,
//! `build/fluent.rs`).

use std::path::Path;

#[path = "build/fluent.rs"]
mod fluent;

use ordo_command::StructureCatalogue;
use ordo_helpers::cards::CardCatalogue;
use ordo_helpers::register::RegisterSettings;
use ordo_map::{DrawingCatalogue, SymbolCatalogue};
use ordo_med_patients::TransportPriorityConfig;
use ordo_med_patients::hospitals::HospitalCatalogue;
use ordo_med_patients::orders::OrderCatalogue;
use ordo_med_patients::record::FormCatalogue;
use ordo_med_patients::transport::TransportCatalogue;
use ordo_med_patients::triage::TriageCatalogue;
use ordo_tasks::TemplateCatalogue;
use ordo_units::{StatusCatalogue, UnitCatalogue};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Reads a TOML catalogue of the profile, checks it and writes it as JSON to `OUT_DIR`.
fn embed<T: DeserializeOwned + Serialize>(
    profile: &Path,
    file: &str,
    check: impl Fn(&T) -> Result<(), String>,
) {
    let source = profile.join(file);
    println!("cargo:rerun-if-changed={}", source.display());
    let text = std::fs::read_to_string(&source)
        .unwrap_or_else(|e| panic!("read {}: {e}", source.display()));
    let value: T = toml::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", source.display()));
    check(&value).unwrap_or_else(|e| panic!("{}: {e}", source.display()));
    let out = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join(
        Path::new(file)
            .with_extension("json")
            .file_name()
            .expect("file name"),
    );
    std::fs::write(out, serde_json::to_string(&value).expect("serialise"))
        .unwrap_or_else(|e| panic!("write {file}: {e}"));
}

fn main() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    let languages = fluent::texts(app, Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")));
    let profile = app.join("../../profiles/de");
    let med = profile.join("med");

    let source = med.join("epcr-forms.json");
    println!("cargo:rerun-if-changed={}", source.display());
    let text = std::fs::read_to_string(&source).expect("read the ePCR forms of the profile");
    let catalogue = FormCatalogue::from_questionnaire_json(&text)
        .unwrap_or_else(|e| panic!("ePCR forms in {}: {e}", source.display()));
    let out = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).to_path_buf();
    std::fs::write(
        out.join("epcr-forms.json"),
        serde_json::to_string(&catalogue).expect("serialise"),
    )
    .expect("write the ePCR forms");
    // [impl->dsn~record-form-translations~1]
    // The forms once more for each language of the app the questionnaire translates into
    // (ADR-0124); a language without translations uses the forms as they stand.
    let mut translated = String::from(
        "/// The ePCR forms per language with translations: (language, forms as JSON).\n\
         pub const TRANSLATED_FORMS: &[(&str, &str)] = &[\n",
    );
    let own = serde_json::to_string(&catalogue).expect("serialise");
    for language in &languages {
        let forms = FormCatalogue::from_questionnaire_json_in(&text, Some(language))
            .unwrap_or_else(|e| panic!("ePCR forms in {} ({language}): {e}", source.display()));
        let json = serde_json::to_string(&forms).expect("serialise");
        if json == own {
            continue;
        }
        let file = out.join(format!("epcr-forms.{language}.json"));
        std::fs::write(&file, json).expect("write the translated ePCR forms");
        translated.push_str(&format!(
            "    ({language:?}, include_str!({:?})),\n",
            file.display().to_string()
        ));
    }
    translated.push_str("];\n");
    std::fs::write(out.join("epcr_forms.rs"), translated).expect("write the ePCR forms list");

    embed(
        &med,
        "transport-priority.toml",
        |c: &TransportPriorityConfig| {
            (!c.levels.is_empty())
                .then_some(())
                .ok_or_else(|| "at least one level".to_owned())
        },
    );
    // The transport's steps name unit status codes, which must exist (ADR-0098).
    let statuses: StatusCatalogue = toml::from_str(
        &std::fs::read_to_string(profile.join("units/status-codes.toml"))
            .expect("read the unit status codes"),
    )
    .expect("the unit status codes");
    embed(&med, "transport-requests.toml", |c: &TransportCatalogue| {
        c.check().map_err(|e| e.to_string())?;
        c.check_steps(&statuses).map_err(|e| e.to_string())
    });
    // The order settings must fit the ePCR forms they document into (ORDER-5).
    embed(&med, "orders.toml", |c: &OrderCatalogue| {
        if c.routes.is_empty() {
            return Err("at least one route".to_owned());
        }
        c.check_record(&catalogue)
    });
    embed(&med, "hospitals.toml", |c: &HospitalCatalogue| {
        c.check().map_err(|e| e.to_string())
    });
    embed(&med, "triage-algorithms.toml", TriageCatalogue::check);
    embed(
        &profile.join("units"),
        "catalogue.toml",
        UnitCatalogue::check,
    );
    embed(
        &profile.join("tasks"),
        "templates.toml",
        TemplateCatalogue::check,
    );
    embed(
        &profile.join("command"),
        "structure.toml",
        StructureCatalogue::check,
    );
    embed(
        &profile.join("units"),
        "status-codes.toml",
        StatusCatalogue::check,
    );
    embed(
        &profile.join("map"),
        "drawings.toml",
        DrawingCatalogue::check,
    );
    // [impl->dsn~registration-card~2]
    embed(
        &profile.join("helpers"),
        "registration-cards.toml",
        CardCatalogue::check,
    );
    // [impl->dsn~helper-register~4]
    embed(
        &profile.join("helpers"),
        "register.toml",
        RegisterSettings::check,
    );
    symbols(&profile.join("symbols"));
}

/// The tactical symbols (MAP-3): the catalogue, and every symbol's SVG file as text, so the
/// app has them offline without further requests. A rule without a symbol, or a symbol
/// without its file, fails the build.
fn symbols(dir: &Path) {
    let source = dir.join("symbols.json");
    println!("cargo:rerun-if-changed={}", dir.display());
    let text = std::fs::read_to_string(&source)
        .unwrap_or_else(|e| panic!("read {}: {e}", source.display()));
    let catalogue: SymbolCatalogue =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", source.display()));
    catalogue
        .check()
        .unwrap_or_else(|e| panic!("{}: {e}", source.display()));
    let images: std::collections::BTreeMap<&str, String> = catalogue
        .symbols
        .iter()
        .map(|s| {
            let file = dir.join(format!("{}.svg", s.id));
            println!("cargo:rerun-if-changed={}", file.display());
            let svg = std::fs::read_to_string(&file)
                .unwrap_or_else(|e| panic!("symbol {}: {}: {e}", s.id, file.display()));
            (s.id.as_str(), svg)
        })
        .collect();
    let out = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).to_path_buf();
    std::fs::write(
        out.join("symbols.json"),
        serde_json::to_string(&catalogue).expect("serialise"),
    )
    .expect("write the symbols");
    std::fs::write(
        out.join("symbol-images.json"),
        serde_json::to_string(&images).expect("serialise"),
    )
    .expect("write the symbol images");
}
