//! OBDex generic DTC database importer (CC0 1.0 data).
//!
//! Parses the upstream `*_enriched.yaml` family files
//! (<https://github.com/foerbsnavi/OBDex>, CC0-1.0 data per its
//! `LICENSE-DATA`) into per-code entries with English title/description,
//! affected components, likely causes, symptoms, repair difficulty and
//! related codes — the "fault guide" layer on top of the built-in
//! ~107-code table in [`crate::dtc`]. Only the fields this crate needs
//! are extracted; the targeted line parser tolerates unknown sections.
//!
//! Data stays local-only under `data/obdex/` (not redistributed here),
//! like the ddt4all/OBDb extracts.

use crate::transport::{Error, Result};
use std::collections::BTreeMap;

/// One likely-cause entry (`common_causes` item).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObdexCause {
    pub id: String,
    pub likelihood: String,
    pub label_en: String,
}

/// One enriched DTC entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObdexEntry {
    pub code: String,
    pub category: String,
    pub title_en: String,
    pub title_de: String,
    pub title_tr: String,
    pub description_en: String,
    pub description_tr: String,
    pub affected_components: Vec<String>,
    pub causes: Vec<ObdexCause>,
    pub symptoms: Vec<String>,
    pub difficulty: Option<String>,
    pub mil: Option<bool>,
    pub emissions_relevant: Option<bool>,
    pub related_codes: Vec<String>,
}

/// Parsed OBDex database, keyed by uppercase DTC code.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObdexDb {
    entries: BTreeMap<String, ObdexEntry>,
}

impl ObdexDb {
    pub fn new() -> Self {
        ObdexDb::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Lookup by code (case-insensitive).
    pub fn lookup(&self, code: &str) -> Option<&ObdexEntry> {
        self.entries.get(&code.trim().to_ascii_uppercase())
    }

    /// All entries in code order.
    pub fn entries(&self) -> impl Iterator<Item = &ObdexEntry> {
        self.entries.values()
    }

    /// Parse one `*_enriched.yaml` document into a fresh database.
    pub fn parse_yaml(input: &str) -> Result<Self> {
        let mut db = ObdexDb::new();
        db.parse_yaml_into(input)?;
        Ok(db)
    }

    /// Merge one YAML document into this database.
    pub fn parse_yaml_into(&mut self, input: &str) -> Result<()> {
        #[derive(Clone, Copy, PartialEq)]
        enum Section {
            None,
            Title,
            Description,
            Components,
            Causes,
            Symptoms,
            Repair,
            Flags,
            Related,
            Skip,
        }
        let mut section = Section::None;
        let mut in_label = false;
        let mut current: Option<String> = None;
        for raw in input.lines() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let indent = raw.len() - raw.trim_start().len();
            if indent == 0 && trimmed.starts_with("- code:") {
                let code = parse_scalar(trimmed["- code:".len()..].trim()).to_ascii_uppercase();
                current = Some(code.clone());
                self.entries.insert(code.clone(), ObdexEntry {
                    code,
                    ..ObdexEntry::default()
                });
                section = Section::None;
                in_label = false;
                continue;
            }
            let Some(code) = &current else { continue };
            let Some(entry) = self.entries.get_mut(code) else {
                continue;
            };
            let split_key = |s: &str| -> String {
                s.split(':').next().unwrap_or("").trim().to_string()
            };
            match indent {
                2 => {
                    let key = split_key(trimmed);
                    let value = trimmed[key.len() + 1..].trim();
                    match key.as_str() {
                        "category" => entry.category = parse_scalar(value),
                        "title" => section = Section::Title,
                        "description" => section = Section::Description,
                        "affected_components" => section = Section::Components,
                        "common_causes" => section = Section::Causes,
                        "symptoms" => section = Section::Symptoms,
                        "repair" => section = Section::Repair,
                        "flags" => section = Section::Flags,
                        "related_codes" => {
                            section = Section::Related;
                            if value.starts_with('[') {
                                entry.related_codes = parse_flow_list(value);
                            }
                        }
                        _ => section = Section::Skip,
                    }
                    in_label = false;
                }
                4 => {
                    let key = split_key(
                        trimmed.strip_prefix("- ").unwrap_or(trimmed),
                    );
                    let value = trimmed
                        .split_once(':')
                        .map(|(_, v)| v)
                        .unwrap_or("")
                        .trim();
                    match section {
                        Section::Title => match key.as_str() {
                            "en" => entry.title_en = parse_scalar(value),
                            "de" => entry.title_de = parse_scalar(value),
                            "tr" => entry.title_tr = parse_scalar(value),
                            _ => {}
                        },
                        Section::Description => match key.as_str() {
                            "en" => entry.description_en = parse_scalar(value),
                            "tr" => entry.description_tr = parse_scalar(value),
                            _ => {}
                        },
                        Section::Components => {
                            if let Some(item) = trimmed.strip_prefix("- ") {
                                entry.affected_components.push(parse_scalar(item));
                            }
                        }
                        Section::Causes => {
                            if trimmed.starts_with("- id:") {
                                entry.causes.push(ObdexCause {
                                    id: parse_scalar(value),
                                    ..ObdexCause::default()
                                });
                                in_label = false;
                            } else if key == "likelihood" {
                                if let Some(c) = entry.causes.last_mut() {
                                    c.likelihood = parse_scalar(value);
                                }
                            } else if key == "label" {
                                in_label = true;
                            }
                        }
                        Section::Symptoms => {
                            if trimmed.starts_with("- en:") {
                                entry.symptoms.push(parse_scalar(value));
                            }
                        }
                        Section::Repair => {
                            if key == "difficulty" {
                                entry.difficulty = Some(parse_scalar(value));
                            }
                        }
                        Section::Flags => match key.as_str() {
                            "mil" => entry.mil = parse_bool(value),
                            "emissions_relevant" => {
                                entry.emissions_relevant = parse_bool(value)
                            }
                            _ => {}
                        },
                        Section::Related => {
                            if let Some(item) = trimmed.strip_prefix("- ") {
                                entry.related_codes.push(parse_scalar(item));
                            }
                        }
                        _ => {}
                    }
                }
                6 => {
                    if section == Section::Causes {
                        let key = split_key(trimmed);
                        let value = trimmed
                            .split_once(':')
                            .map(|(_, v)| v)
                            .unwrap_or("")
                            .trim();
                        if key == "label" {
                            in_label = true;
                        } else if key == "likelihood" {
                            if let Some(c) = entry.causes.last_mut() {
                                c.likelihood = parse_scalar(value);
                            }
                        }
                    }
                }
                8 => {
                    if section == Section::Causes && in_label {
                        let key = split_key(trimmed);
                        let value = trimmed
                            .split_once(':')
                            .map(|(_, v)| v)
                            .unwrap_or("")
                            .trim();
                        if key == "en" {
                            if let Some(c) = entry.causes.last_mut() {
                                c.label_en = parse_scalar(value);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Load and merge every `*_enriched.yaml` file in `dir` (sorted).
    pub fn from_dir(dir: &str) -> Result<Self> {
        let mut paths: Vec<std::path::PathBuf> = Vec::new();
        for entry in
            std::fs::read_dir(dir).map_err(|e| Error::Io(format!("read obdex dir {dir}: {e}")))?
        {
            let entry =
                entry.map_err(|e| Error::Io(format!("read obdex dir {dir}: {e}")))?;
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if path.is_file() && name.ends_with("_enriched.yaml") {
                paths.push(path);
            }
        }
        paths.sort();
        let mut db = ObdexDb::new();
        for path in paths {
            let input = std::fs::read_to_string(&path)
                .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
            db.parse_yaml_into(&input)
                .map_err(|e| Error::Protocol(format!("parse {}: {e}", path.display())))?;
        }
        Ok(db)
    }
}

fn parse_scalar(raw: &str) -> String {
    let s = raw.trim();
    if s.starts_with('"') {
        let mut out = String::new();
        let mut chars = s[1..].chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => out.push('\\'),
                },
                other => out.push(other),
            }
        }
        return out;
    }
    if s.starts_with('\'') {
        let inner = s.strip_prefix('\'').unwrap_or(s);
        let inner = inner.strip_suffix('\'').unwrap_or(inner);
        return inner.replace("''", "'");
    }
    s.to_string()
}

fn parse_flow_list(value: &str) -> Vec<String> {
    let inner = value.trim().trim_start_matches('[').trim_end_matches(']');
    if inner.trim().is_empty() {
        return Vec::new();
    }
    inner
        .split(',')
        .map(|item| parse_scalar(item))
        .filter(|item| !item.is_empty())
        .collect()
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trimmed fixture mirroring the real enriched-YAML shape.
    const FIXTURE: &str = r#"# Consolidated enriched DTC entries for P0xxx family
# 2 codes, sorted ascending by code identifier.

- code: P0001
  category: powertrain
  title:
    en: Fuel Volume Regulator A Control Circuit/Open
    de: Kraftstoffmengenregler A Steuerkreis/Unterbrechung
  description:
    en: The fuel volume regulator is a solenoid valve on the inlet side of the high-pressure pump.
    de: Der Kraftstoffmengenregler ist ein Magnetventil.
  affected_components:
    - fuel_volume_regulator
    - high_pressure_fuel_pump
  common_causes:
    - id: fvr_connector_loose_corroded
      likelihood: high
      label:
        en: Connector at the regulator loose, corroded or unplugged
        de: Stecker am Regler locker
    - id: fvr_coil_open
      likelihood: medium
      label:
        en: Solenoid coil of the regulator open
        de: Magnetspule unterbrochen
  symptoms:
    - en: Check engine light on
      de: Motorkontrollleuchte an
    - en: Loss of power or limp mode
      de: Leistungsverlust
  repair:
    difficulty: medium
    diy_possible: true
    estimated_cost_eur: [80, 2500]
    estimated_hours: [0.5, 3]
  flags:
    mil: true
    emissions_relevant: true
    drive_cycle_required: true
    limp_mode_possible: true
  references:
    - sae:J2012
  related_codes: [P0002, P0003, P0087]
  sources:
    - https://example.com/source
  reviewed: '2026-10-09'

- code: P0301
  category: powertrain
  title:
    en: "Cylinder 1 Misfire Detected"
  description:
    en: "The PCM detected a misfire on cylinder 1: crankshaft speed \"fluctuation\" exceeded threshold."
  symptoms:
    - en: Check engine light flashing
  flags:
    mil: true
"#;

    #[test]
    fn parses_enriched_yaml_entries() {
        let db = ObdexDb::parse_yaml(FIXTURE).unwrap();
        assert_eq!(db.len(), 2);
        let e = db.lookup("p0001").expect("case-insensitive lookup");
        assert_eq!(e.code, "P0001");
        assert_eq!(e.category, "powertrain");
        assert_eq!(e.title_en, "Fuel Volume Regulator A Control Circuit/Open");
        assert!(e.description_en.contains("solenoid valve"));
        assert_eq!(
            e.affected_components,
            vec![
                "fuel_volume_regulator".to_string(),
                "high_pressure_fuel_pump".to_string()
            ]
        );
        assert_eq!(e.causes.len(), 2);
        assert_eq!(e.causes[0].id, "fvr_connector_loose_corroded");
        assert_eq!(e.causes[0].likelihood, "high");
        assert_eq!(
            e.causes[0].label_en,
            "Connector at the regulator loose, corroded or unplugged"
        );
        assert_eq!(e.causes[1].label_en, "Solenoid coil of the regulator open");
        assert_eq!(
            e.symptoms,
            vec![
                "Check engine light on".to_string(),
                "Loss of power or limp mode".to_string()
            ]
        );
        assert_eq!(e.difficulty.as_deref(), Some("medium"));
        assert_eq!(e.mil, Some(true));
        assert_eq!(e.emissions_relevant, Some(true));
        assert_eq!(e.related_codes, vec!["P0002", "P0003", "P0087"]);

        let quoted = db.lookup("P0301").unwrap();
        assert_eq!(quoted.title_en, "Cylinder 1 Misfire Detected");
        assert!(quoted.description_en.contains("\"fluctuation\""));
        assert!(quoted.causes.is_empty());
        assert!(db.lookup("P9999").is_none());
    }

    #[test]
    fn merges_multiple_documents_and_loads_from_dir() {
        let mut db = ObdexDb::parse_yaml(FIXTURE).unwrap();
        db.parse_yaml_into(
            "- code: U0100\n  category: network\n  title:\n    en: Lost Communication with ECM/PCM A\n",
        )
        .unwrap();
        assert_eq!(db.len(), 3);
        assert!(db.lookup("U0100").is_some());

        let dir =
            std::env::temp_dir().join(format!("openlaunch-obdex-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("P0xxx_enriched.yaml"), FIXTURE).unwrap();
        std::fs::write(dir.join("notes.txt"), "ignore me").unwrap();
        let loaded = ObdexDb::from_dir(dir.to_str().unwrap()).unwrap();
        assert_eq!(loaded.len(), 2);
        assert!(loaded.lookup("P0001").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
