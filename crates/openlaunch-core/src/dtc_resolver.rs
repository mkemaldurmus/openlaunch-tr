//! 3-tier DTC resolution: brand-specific → corporate family → generic.
//!
//! Tier 1 looks up the code in a brand-scoped table (e.g. `opel`); tier 2
//! walks the brand's corporate-family chain (`opel` → `gm`, `chevrolet`,
//! `oldsmobile`, `saturn`; `vag` → `vw`, `volkswagen`, `audi`, `seat`,
//! `skoda`; `fiat` → `stellantis`, `psa`, `peugeot`, `citroen`; Hyundai/Kia
//! share `hyundai-kia`; Renault/Dacia share `renault`/`dacia`); tier 3
//! falls back to the generic OBDex title (with optional `tr` localisation)
//! or the builtin EN/TR tables. Every result carries its `tier` and
//! `source` so callers can show where the description came from.

use crate::dtc;
use crate::json::{self, Json};
use crate::obdex::ObdexDb;
use crate::transport::{Error, Result};
use std::collections::BTreeMap;

fn norm_scope(scope: &str) -> String {
    scope.trim().to_ascii_lowercase()
}

fn norm_code(code: &str) -> String {
    code.trim().to_ascii_uppercase()
}

/// Corporate family id for a brand pack id (case-insensitive). Unknown
/// brands map to `"generic"`.
pub fn corporate_family(brand: &str) -> &'static str {
    match brand.trim().to_ascii_lowercase().as_str() {
        "opel" => "gm",
        "fiat" => "stellantis",
        "vag" => "vag",
        "hyundai" | "kia" => "hyundai-kia",
        "renault" | "dacia" => "renault",
        "ford" => "ford",
        "toyota" => "toyota",
        "bmw" => "bmw",
        "mercedes" => "mercedes",
        _ => "generic",
    }
}

/// Tier-2 lookup chain for a brand: corporate-family pools and sibling
/// marques in priority order. The brand's own key is tried first (tier 1)
/// and is not repeated here.
pub fn family_chain(brand: &str) -> Vec<&'static str> {
    match brand.trim().to_ascii_lowercase().as_str() {
        "opel" => vec!["gm", "chevrolet", "oldsmobile", "saturn"],
        "fiat" => vec!["stellantis", "psa", "peugeot", "citroen"],
        "vag" => vec!["vw", "volkswagen", "audi", "seat", "skoda"],
        "hyundai" => vec!["hyundai-kia", "kia"],
        "kia" => vec!["hyundai-kia", "hyundai"],
        "renault" => vec!["dacia"],
        "dacia" => vec!["renault"],
        _ => Vec::new(),
    }
}

/// One brand/family table row: English description + optional Turkish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcText {
    pub description: String,
    pub description_tr: Option<String>,
}

/// Brand/family-scoped DTC description tables (scope → code → row).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DtcTables {
    tables: BTreeMap<String, BTreeMap<String, DtcText>>,
}

impl DtcTables {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    /// Total number of (scope, code) rows.
    pub fn len(&self) -> usize {
        self.tables.values().map(|map| map.len()).sum()
    }

    /// Insert one row; scope is case-insensitive lowercased, code upper.
    pub fn insert(
        &mut self,
        scope: &str,
        code: &str,
        description: &str,
        description_tr: Option<&str>,
    ) {
        self.tables
            .entry(norm_scope(scope))
            .or_default()
            .insert(
                norm_code(code),
                DtcText {
                    description: description.to_string(),
                    description_tr: description_tr.map(|s| s.to_string()),
                },
            );
    }

    pub fn lookup(&self, scope: &str, code: &str) -> Option<&DtcText> {
        self.tables.get(&norm_scope(scope))?.get(&norm_code(code))
    }

    /// Parse `{"tables": {scope: {code: "EN" | {"description"|"en": "...",
    /// "description_tr"|"tr": "..."}}}}`.
    pub fn parse_json(input: &str) -> Result<Self> {
        let root = json::parse(input)?;
        let tables = root
            .get("tables")
            .and_then(Json::as_object)
            .ok_or_else(|| Error::Protocol("DTC table JSON needs a 'tables' object".into()))?;
        let mut out = DtcTables::new();
        for (scope, codes) in tables {
            let codes = codes.as_object().ok_or_else(|| {
                Error::Protocol(format!("DTC table scope '{scope}' must be an object"))
            })?;
            for (code, value) in codes {
                match value {
                    Json::String(desc) => out.insert(scope, code, desc, None),
                    Json::Object(fields) => {
                        let get = |key: &str| {
                            fields
                                .iter()
                                .find(|(k, _)| k == key)
                                .and_then(|(_, v)| v.as_str())
                        };
                        let desc = get("description").or_else(|| get("en")).ok_or_else(|| {
                            Error::Protocol(format!(
                                "DTC table row {scope}/{code} needs 'description' (or 'en')"
                            ))
                        })?;
                        let tr = get("description_tr").or_else(|| get("tr"));
                        out.insert(scope, code, desc, tr);
                    }
                    _ => {
                        return Err(Error::Protocol(format!(
                            "DTC table row {scope}/{code} must be a string or object"
                        )))
                    }
                }
            }
        }
        Ok(out)
    }
}

/// Result of a 3-tier DTC lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcResolution {
    pub code: String,
    /// 1 = brand table, 2 = corporate family chain, 3 = generic.
    pub tier: u8,
    /// `brand:<scope>`, `family:<scope>`, `obdex`, `builtin` or `generic`.
    pub source: String,
    pub description: String,
    pub description_tr: String,
}

/// Resolve a DTC description through the 3 tiers.
pub fn resolve(
    brand: &str,
    code: &str,
    tables: &DtcTables,
    obdex: Option<&ObdexDb>,
) -> DtcResolution {
    let code_u = norm_code(code);
    let brand_l = norm_scope(brand);
    if let Some(row) = tables.lookup(&brand_l, &code_u) {
        return DtcResolution {
            code: code_u.clone(),
            tier: 1,
            source: format!("brand:{brand_l}"),
            description: row.description.clone(),
            description_tr: row
                .description_tr
                .clone()
                .unwrap_or_else(|| dtc::describe_tr_enriched(&code_u, obdex)),
        };
    }
    for scope in family_chain(&brand_l) {
        if let Some(row) = tables.lookup(scope, &code_u) {
            return DtcResolution {
                code: code_u.clone(),
                tier: 2,
                source: format!("family:{scope}"),
                description: row.description.clone(),
                description_tr: row
                    .description_tr
                    .clone()
                    .unwrap_or_else(|| dtc::describe_tr_enriched(&code_u, obdex)),
            };
        }
    }
    // Tier 3: generic OBDex title (preferring its `tr` title) or builtin.
    if let Some(entry) = obdex.and_then(|db| db.lookup(&code_u)) {
        let description = if entry.title_en.is_empty() {
            dtc::describe_or_generic(&code_u).to_string()
        } else {
            entry.title_en.clone()
        };
        let description_tr = if let Some(tr) = dtc::describe_tr(&code_u) {
            tr.to_string()
        } else if !entry.title_tr.is_empty() {
            entry.title_tr.clone()
        } else if !entry.title_en.is_empty() {
            entry.title_en.clone()
        } else {
            dtc::describe_or_generic_tr(&code_u).to_string()
        };
        return DtcResolution {
            code: code_u,
            tier: 3,
            source: "obdex".to_string(),
            description,
            description_tr,
        };
    }
    let source = if dtc::describe(&code_u).is_some() {
        "builtin"
    } else {
        "generic"
    };
    DtcResolution {
        code: code_u.clone(),
        tier: 3,
        source: source.to_string(),
        description: dtc::describe_or_generic(&code_u).to_string(),
        description_tr: dtc::describe_tr_enriched(&code_u, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obdex::ObdexDb;

    fn tables() -> DtcTables {
        let mut t = DtcTables::new();
        t.insert(
            "opel",
            "P1234",
            "Opel brand description",
            Some("Opel TR açıklama"),
        );
        t.insert("gm", "P2222", "GM family description", Some("GM TR açıklama"));
        t.insert("chevrolet", "P2222", "Chevrolet fallback", None);
        t.insert("chevrolet", "P3333", "Chevrolet only", None);
        t.insert("chevrolet", "P0301", "Chevy misfire", None);
        t
    }

    #[test]
    fn corporate_family_chains_for_brand_packs() {
        assert_eq!(corporate_family("opel"), "gm");
        assert_eq!(corporate_family("Opel"), "gm");
        assert_eq!(
            family_chain("opel"),
            vec!["gm", "chevrolet", "oldsmobile", "saturn"]
        );
        assert_eq!(corporate_family("fiat"), "stellantis");
        let fiat = family_chain("fiat");
        assert_eq!(fiat[0], "stellantis");
        assert!(fiat.contains(&"psa") && fiat.contains(&"peugeot"));
        assert_eq!(corporate_family("vag"), "vag");
        assert_eq!(
            family_chain("vag"),
            vec!["vw", "volkswagen", "audi", "seat", "skoda"]
        );
        assert_eq!(corporate_family("hyundai"), "hyundai-kia");
        assert_eq!(family_chain("hyundai"), vec!["hyundai-kia", "kia"]);
        assert_eq!(family_chain("kia"), vec!["hyundai-kia", "hyundai"]);
        assert_eq!(family_chain("renault"), vec!["dacia"]);
        assert!(family_chain("ford").is_empty());
        assert!(family_chain("toyota").is_empty());
        assert_eq!(corporate_family("unknown-brand"), "generic");
    }

    #[test]
    fn resolver_prefers_brand_then_family_then_builtin() {
        let t = tables();
        // Tier 1: exact brand table wins (case-insensitive inputs).
        let r = resolve("Opel", "p1234", &t, None);
        assert_eq!(r.tier, 1);
        assert_eq!(r.source, "brand:opel");
        assert_eq!(r.code, "P1234");
        assert_eq!(r.description, "Opel brand description");
        assert_eq!(r.description_tr, "Opel TR açıklama");

        // Tier 2: family chain order (gm before chevrolet).
        let r = resolve("opel", "P2222", &t, None);
        assert_eq!(r.tier, 2);
        assert_eq!(r.source, "family:gm");
        assert_eq!(r.description, "GM family description");
        assert_eq!(r.description_tr, "GM TR açıklama");

        // ... then the next family member when the first has no row.
        let r = resolve("opel", "P3333", &t, None);
        assert_eq!(r.tier, 2);
        assert_eq!(r.source, "family:chevrolet");
        assert_eq!(r.description, "Chevrolet only");
        // No TR in the row and no builtin translation → generic TR text.
        assert!(r.description_tr.contains("Güç"), "{}", r.description_tr);

        // Tier 3: generic fallback when neither brand nor family has it.
        let r = resolve("opel", "P0301", &t, None);
        assert_eq!(r.tier, 2); // chevrolet row added above
        assert_eq!(r.source, "family:chevrolet");
        assert_eq!(r.description, "Chevy misfire");
        assert!(r.description_tr.contains("Silindir"));
        let r = resolve("renault", "P0301", &t, None);
        assert_eq!(r.tier, 3);
        assert_eq!(r.source, "builtin");
        assert!(r.description.contains("Cylinder 1"));
        assert!(r.description_tr.contains("Silindir"));
    }

    #[test]
    fn obdex_tr_title_preferred_then_english_then_generic() {
        let db = ObdexDb::parse_yaml(
            "- code: P4444\n  title:\n    en: Generic four EN\n    de: Deutsch vier\n    tr: Genel dort TR\n  description:\n    en: desc\n    tr: aciklama\n- code: P5555\n  title:\n    en: Generic five EN\n",
        )
        .unwrap();
        assert_eq!(db.lookup("P4444").unwrap().title_tr, "Genel dort TR");
        assert_eq!(db.lookup("P4444").unwrap().title_de, "Deutsch vier");
        let r = resolve("opel", "P4444", &DtcTables::new(), Some(&db));
        assert_eq!(r.tier, 3);
        assert_eq!(r.source, "obdex");
        assert_eq!(r.description, "Generic four EN");
        assert_eq!(r.description_tr, "Genel dort TR");

        // No tr title → English title is used as the TR fallback.
        let r = resolve("opel", "P5555", &DtcTables::new(), Some(&db));
        assert_eq!(r.description, "Generic five EN");
        assert_eq!(r.description_tr, "Generic five EN");

        // Builtin TR translations win for the codes we already cover.
        let r = resolve("renault", "P0301", &DtcTables::new(), Some(&db));
        assert_eq!(r.source, "builtin");
        assert!(r.description_tr.contains("Silindir"));

        // Unknown everywhere → generic text.
        let r = resolve("renault", "P9999", &DtcTables::new(), None);
        assert_eq!(r.tier, 3);
        assert_eq!(r.source, "generic");
        assert!(r.description.contains("Powertrain"));
        assert!(r.description_tr.contains("Güç"));
    }

    #[test]
    fn dtc_tables_parse_json_string_and_object_forms() {
        let t = DtcTables::parse_json(
            r#"{"tables":{
                "opel":{
                  "P1001":"Brand EN string",
                  "P1002":{"description":"Object EN","description_tr":"Nesne TR"},
                  "P1003":{"en":"Alias EN","tr":"Takma TR"}
                },
                "gm":{"P2001":"GM EN"}
            }}"#,
        )
        .unwrap();
        assert_eq!(t.len(), 4);
        assert_eq!(
            t.lookup("opel", "p1001").unwrap().description,
            "Brand EN string"
        );
        assert_eq!(
            t.lookup("opel", "P1002")
                .unwrap()
                .description_tr
                .as_deref(),
            Some("Nesne TR")
        );
        let alias = t.lookup("opel", "P1003").unwrap();
        assert_eq!(alias.description, "Alias EN");
        assert_eq!(alias.description_tr.as_deref(), Some("Takma TR"));
        assert!(t.lookup("opel", "P9999").is_none());
        assert!(t.lookup("gm", "P2001").is_some());

        assert!(DtcTables::parse_json("not json").is_err());
        assert!(DtcTables::parse_json(r#"{"tables":{"opel":{"P1":123}}}"#).is_err());
        assert!(DtcTables::parse_json(r#"{"tables":[]}"#).is_err());
        assert!(DtcTables::parse_json(r#"{"other":{}}"#).is_err());
        assert_eq!(DtcTables::parse_json(r#"{"tables":{}}"#).unwrap().len(), 0);
    }
}
