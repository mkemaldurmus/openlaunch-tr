//! 3-tier DTC resolution: brand-specific → corporate family → generic.
//!
//! Tier 1 looks up the code in a brand-scoped table (e.g. `opel`); tier 2
//! walks the brand's corporate-family chain (`opel` → `gm`, `chevrolet`,
//! `oldsmobile`, `saturn`; `vag` → `vw`, `volkswagen`, `audi`, `seat`,
//! `skoda`; `fiat` → `stellantis`, `psa`, `peugeot`, `citroen`; Hyundai/Kia
//! share `hyundai-kia`; Renault/Dacia share `renault`/`dacia`); tier 3
//! checks Automotive-9 manufacturer dictionaries when supplied
//! (`auto9:<Manufacturer>`), then falls back to the generic OBDex title
//! (with optional `tr` localisation) or the builtin EN/TR tables. Every
//! result carries its `tier` and `source` so callers can show where the
//! description came from.

use crate::automotive9::Auto9Db;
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
    /// 1 = brand table, 2 = corporate family chain, 3 = OEM/generic fallback
    /// (Automotive-9 → OBDex → builtin).
    pub tier: u8,
    /// `brand:<scope>`, `family:<scope>`, `auto9:<Manufacturer>`, `obdex`,
    /// `builtin` or `generic`.
    pub source: String,
    pub description: String,
    pub description_tr: String,
}

/// Optional low-priority DTC sources consulted only after brand/family,
/// Automotive-9, OBDex and builtin tables miss a code.
#[derive(Clone, Copy, Default)]
pub struct ExtraDtcFallbacks<'a> {
    /// Bulk DTC index (lucasveneno / Caruspex / Wal33D).
    pub bulk: Option<&'a crate::dtc_bulk::DtcBulkIndex>,
    /// PyPSADiag Diagbox DTC catalog.
    pub pypsadiag: Option<&'a crate::pypsadiag::DtcCatalog>,
    /// BimmerCode BMW/MINI DTC dataset.
    pub bimmercode: Option<&'a crate::bmw_mb_extra::BimmerCodeDataset>,
}

/// Resolve a DTC description through the 3 tiers.
pub fn resolve(
    brand: &str,
    code: &str,
    tables: &DtcTables,
    obdex: Option<&ObdexDb>,
) -> DtcResolution {
    resolve_impl(brand, code, tables, obdex, None, None)
}

/// Like [`resolve`], with Automotive-9 manufacturer dictionaries used as an
/// extra brand-specific fallback after explicit brand/family tables and
/// before generic OBDex/builtin (source `auto9:<Manufacturer>`).
pub fn resolve_with_auto9(
    brand: &str,
    code: &str,
    tables: &DtcTables,
    obdex: Option<&ObdexDb>,
    auto9: Option<&Auto9Db>,
) -> DtcResolution {
    resolve_impl(brand, code, tables, obdex, auto9, None)
}

/// Like [`resolve_with_auto9`], with extra low-priority fallbacks
/// (`pypsadiag` → `bimmercode` → `dtc-bulk`) consulted only when the
/// existing resolver would return `generic`. Existing higher-priority
/// results are never overridden.
pub fn resolve_with_fallbacks(
    brand: &str,
    code: &str,
    tables: &DtcTables,
    obdex: Option<&ObdexDb>,
    auto9: Option<&Auto9Db>,
    extra: &ExtraDtcFallbacks<'_>,
) -> DtcResolution {
    resolve_impl(brand, code, tables, obdex, auto9, Some(extra))
}

fn resolve_impl(
    brand: &str,
    code: &str,
    tables: &DtcTables,
    obdex: Option<&ObdexDb>,
    auto9: Option<&Auto9Db>,
    extra: Option<&ExtraDtcFallbacks<'_>>,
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
    // OEM manufacturer dictionaries (Automotive-9) before generic OBDex/builtin.
    if let Some(db) = auto9 {
        if let Some((manufacturer, description)) = db.lookup_for_brand(&brand_l, &code_u) {
            return DtcResolution {
                code: code_u.clone(),
                tier: 3,
                source: format!("auto9:{manufacturer}"),
                description: description.to_string(),
                description_tr: dtc::describe_tr_enriched(&code_u, obdex),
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
    // Builtin EN/TR tables keep priority over the optional extra fallbacks.
    if dtc::describe(&code_u).is_some() {
        return DtcResolution {
            code: code_u.clone(),
            tier: 3,
            source: "builtin".to_string(),
            description: dtc::describe_or_generic(&code_u).to_string(),
            description_tr: dtc::describe_tr_enriched(&code_u, None),
        };
    }
    // Low-priority extras: pypsadiag → bimmercode → dtc-bulk.
    if let Some(extra) = extra {
        if let Some(catalog) = extra.pypsadiag {
            if let Some(entry) = catalog.lookup(&code_u) {
                return DtcResolution {
                    code: code_u.clone(),
                    tier: 3,
                    source: format!("pypsadiag:{}", entry.module),
                    description: entry.description.clone(),
                    description_tr: dtc::describe_tr_enriched(&code_u, None),
                };
            }
        }
        if let Some(dataset) = extra.bimmercode {
            if let Some(entry) = crate::bmw_mb_extra::lookup_bimmercode(dataset, &code_u) {
                let source = if entry.source.is_empty() {
                    "bimmercode".to_string()
                } else {
                    format!("bimmercode:{}", entry.source)
                };
                return DtcResolution {
                    code: code_u.clone(),
                    tier: 3,
                    source,
                    description: entry.title.en.clone(),
                    description_tr: if !entry.title.en.is_empty() {
                        entry.title.en.clone()
                    } else {
                        dtc::describe_or_generic_tr(&code_u).to_string()
                    },
                };
            }
        }
        if let Some(bulk) = extra.bulk {
            if let Some(entry) = bulk
                .lookup_code(&code_u, Some(&brand_l))
                .or_else(|| bulk.lookup_code(&code_u, None))
            {
                return DtcResolution {
                    code: code_u.clone(),
                    tier: 3,
                    source: format!("dtc-bulk:{}", entry.brand_key()),
                    description: entry.description.clone(),
                    description_tr: dtc::describe_tr_enriched(&code_u, None),
                };
            }
        }
    }
    DtcResolution {
        code: code_u.clone(),
        tier: 3,
        source: "generic".to_string(),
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

    #[test]
    fn auto9_used_after_tables_and_before_generic_fallback() {
        use crate::automotive9::Auto9Db;
        let mut auto9 = Auto9Db::parse_json(
            "Fiat",
            r#"{"P1172":"Fiat long trem fuel trim","P0301":"Fiat misfire"}"#,
        )
        .unwrap();
        auto9.merge(
            &Auto9Db::parse_json("AlfaRomeo", r#"{"P1172":"Alfa long trem fuel trim"}"#)
                .unwrap(),
        );
        auto9.merge(
            &Auto9Db::parse_json(
                "Volkswagen",
                r#"{"00003":"Brake control unit","P0301":"VW misfire"}"#,
            )
            .unwrap(),
        );
        auto9.merge(
            &Auto9Db::parse_json("GM", r#"{"P2453":"GM DPF differential pressure sensor"}"#)
                .unwrap(),
        );

        // Explicit brand/family tables still win over Automotive-9.
        let t = tables();
        let r = resolve_with_auto9("opel", "P1234", &t, None, Some(&auto9));
        assert_eq!(r.tier, 1);
        assert_eq!(r.source, "brand:opel");
        let r = resolve_with_auto9("opel", "P2222", &t, None, Some(&auto9));
        assert_eq!(r.tier, 2);
        assert_eq!(r.source, "family:gm");

        // Fiat mapping order: Fiat first, then AlfaRomeo/Chrysler.
        let r = resolve_with_auto9("fiat", "p1172", &DtcTables::new(), None, Some(&auto9));
        assert_eq!(r.tier, 3);
        assert_eq!(r.source, "auto9:Fiat");
        assert_eq!(r.description, "Fiat long trem fuel trim");

        // VAG maps to the Volkswagen file; Opel maps to GM.
        let r = resolve_with_auto9("vag", "00003", &DtcTables::new(), None, Some(&auto9));
        assert_eq!(r.source, "auto9:Volkswagen");
        assert_eq!(r.description, "Brake control unit");
        let r = resolve_with_auto9("opel", "P2453", &DtcTables::new(), None, Some(&auto9));
        assert_eq!(r.source, "auto9:GM");
        assert_eq!(r.description, "GM DPF differential pressure sensor");

        // description_tr uses builtin translation when available.
        let r = resolve_with_auto9("fiat", "P0301", &DtcTables::new(), None, Some(&auto9));
        assert_eq!(r.source, "auto9:Fiat");
        assert_eq!(r.description, "Fiat misfire");
        assert!(r.description_tr.contains("Silindir"), "{}", r.description_tr);

        // No Auto9 match → generic/builtin fallback unchanged.
        let r = resolve_with_auto9("fiat", "P9999", &DtcTables::new(), None, Some(&auto9));
        assert_eq!(r.source, "generic");
        let r = resolve_with_auto9("renault", "P0301", &t, None, Some(&auto9));
        assert_eq!(r.source, "builtin");
        // Without Auto9 the new function behaves like resolve().
        let r = resolve_with_auto9("vag", "00003", &DtcTables::new(), None, None);
        assert_eq!(r.source, "generic");
    }

    #[test]
    fn extra_fallbacks_are_low_priority_and_source_labeled() {
        // Bulk fixture entry (P1106 honda).
        let entries = crate::dtc_bulk::parse_lucasveneno_json(
            r#"[{"code":"P1106","description":"BARO Circuit Range Performance Malfunction","manufacturer":"honda"}]"#,
        )
        .unwrap();
        let bulk = crate::dtc_bulk::DtcBulkIndex::from_entries(entries);
        let pypsadiag = crate::pypsadiag::DtcCatalog {
            files: Vec::new(),
            entries: vec![crate::pypsadiag::DtcEntry {
                code: "P7777".to_string(),
                description: "PSA park fault".to_string(),
                module: "VCU".to_string(),
            }],
        };
        let bimmer = crate::bmw_mb_extra::parse_bimmercode_json(
            r#"{"codes":[{"code":"P8888","title":{"en":"BMW test fault","ru":"r","ka":"k"},"description":{"en":"d","ru":"r","ka":"k"},"solutions":{"en":[],"ru":[],"ka":[]},"applicableModels":["E90"],"category":"Engine","severity":"Low"}]}"#,
        )
        .unwrap();
        let extra = ExtraDtcFallbacks {
            bulk: Some(&bulk),
            pypsadiag: Some(&pypsadiag),
            bimmercode: Some(&bimmer),
        };
        let empty = DtcTables::new();
        let r = resolve_with_fallbacks("renault", "P7777", &empty, None, None, &extra);
        assert_eq!(r.tier, 3);
        assert_eq!(r.source, "pypsadiag:VCU");
        assert_eq!(r.description, "PSA park fault");
        let r = resolve_with_fallbacks("bmw", "P8888", &empty, None, None, &extra);
        assert_eq!(r.source, "bimmercode");
        assert_eq!(r.description, "BMW test fault");
        let r = resolve_with_fallbacks("honda", "P1106", &empty, None, None, &extra);
        assert_eq!(r.source, "dtc-bulk:honda");
        assert!(r.description.contains("BARO"));
        // Builtin/higher-priority codes are never overridden by extras.
        let r = resolve_with_fallbacks("renault", "P0301", &empty, None, None, &extra);
        assert_eq!(r.source, "builtin");
        let mut tables = DtcTables::new();
        tables.insert("renault", "P7777", "Brand wins", None);
        let r = resolve_with_fallbacks("renault", "P7777", &tables, None, None, &extra);
        assert_eq!(r.tier, 1);
        assert_eq!(r.source, "brand:renault");
        // Unknown everywhere still falls through to generic.
        let r = resolve_with_fallbacks("renault", "P99999", &empty, None, None, &extra);
        assert_eq!(r.source, "generic");
        // Without extras, behaviors identical to existing resolver.
        let r = resolve_with_fallbacks("renault", "P1106", &empty, None, None, &ExtraDtcFallbacks::default());
        assert_eq!(r.source, "generic");
    }
}
