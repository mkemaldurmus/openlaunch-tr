//! Volkswagen Group (VAG) OEM depth module (WP4 brand #2).
//!
//! Descriptive model-family catalog for VW, Audi, Seat, Cupra, Skoda and
//! Porsche (PLAN §10.3 priority #2) plus a deterministic scanner for the
//! local-only VAG source corpus under `data/vag/` (VCDS `.lbl` label files,
//! opendbc `.dbc` databases, Caruspex CSV exports and other provenance
//! files). The catalog is metadata only: it contains no CAN IDs, DIDs, DTCs
//! or routines. No data is embedded; everything is read at runtime from the
//! local directory passed to [`scan_vag_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 `Volkswagen` dictionary
//! through [`vag_dtc_lookup`] (`Auto9Db::lookup_named`), matching the `vag`
//! brand chain in `automotive9::brand_manufacturers`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::{self, Json};
use crate::lbl::LblFile;
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / new EV / SFD-era families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VagTier {
    A,
    B,
}

impl VagTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            VagTier::A => "A",
            VagTier::B => "B",
        }
    }
}

/// One Volkswagen Group model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VagModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: VagTier,
}

/// Volkswagen Group model families for the Turkey-market priority list.
///
/// Brands use the canonical ids `volkswagen`, `audi`, `seat`, `cupra`,
/// `skoda`, `porsche`; ids are unique lowercase-kebab. Tier A covers the
/// PLAN §10.3 target families, Tier B covers niche/new EV/SFD-era families.
/// Entries are grouped by brand in first-appearance order (used by
/// [`vag_report_json`]).
pub static VAG_MODELS: &[VagModel] = &[
    // Volkswagen
    VagModel {
        id: "volkswagen-polo",
        brand: "volkswagen",
        model: "Polo",
        years: "2001–2025",
        platform: "PQ25 / MQB-A0",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-golf",
        brand: "volkswagen",
        model: "Golf IV–VIII",
        years: "1997–2025",
        platform: "PQ34 / PQ35 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-passat",
        brand: "volkswagen",
        model: "Passat B5–B9",
        years: "1996–2025",
        platform: "PL45 / PQ46 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-jetta",
        brand: "volkswagen",
        model: "Jetta",
        years: "2005–2018",
        platform: "PQ35",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-tiguan",
        brand: "volkswagen",
        model: "Tiguan",
        years: "2007–2025",
        platform: "PQ35 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-t-roc-taigo",
        brand: "volkswagen",
        model: "T-Roc / Taigo",
        years: "2017–2025",
        platform: "MQB / MQB-A0",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-caddy-transporter",
        brand: "volkswagen",
        model: "Caddy / Transporter T5–T7",
        years: "2003–2025",
        platform: "PQ35 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-id3-id5",
        brand: "volkswagen",
        model: "ID.3 / ID.4 / ID.5",
        years: "2020–2025",
        platform: "MEB",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-id7",
        brand: "volkswagen",
        model: "ID.7",
        years: "2023–2025+",
        platform: "MEB",
        tier: VagTier::B,
    },
    // Audi
    VagModel {
        id: "audi-a3",
        brand: "audi",
        model: "A3 8P / 8V / 8Y",
        years: "2003–2025",
        platform: "PQ35 / MQB / MQB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-a4",
        brand: "audi",
        model: "A4 B6–B9",
        years: "2000–2025",
        platform: "PL46 / MLB / MLB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-a6",
        brand: "audi",
        model: "A6 C6–C8",
        years: "2004–2025",
        platform: "C6 / MLB / MLB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-q2",
        brand: "audi",
        model: "Q2",
        years: "2016–2025",
        platform: "MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-q3",
        brand: "audi",
        model: "Q3",
        years: "2011–2025",
        platform: "PQ35 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-q5",
        brand: "audi",
        model: "Q5",
        years: "2008–2025",
        platform: "MLB / MLB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-q7",
        brand: "audi",
        model: "Q7",
        years: "2006–2025",
        platform: "PL71 / MLB / MLB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-q4-e-tron",
        brand: "audi",
        model: "Q4 e-tron",
        years: "2021–2025+",
        platform: "MEB",
        tier: VagTier::B,
    },
    VagModel {
        id: "audi-q8-e-tron",
        brand: "audi",
        model: "Q8 e-tron",
        years: "2019–2025+",
        platform: "MLB evo",
        tier: VagTier::B,
    },
    // Skoda
    VagModel {
        id: "skoda-fabia",
        brand: "skoda",
        model: "Fabia",
        years: "2000–2025",
        platform: "PQ24 / PQ25 / MQB-A0",
        tier: VagTier::A,
    },
    VagModel {
        id: "skoda-octavia",
        brand: "skoda",
        model: "Octavia",
        years: "2000–2025",
        platform: "PQ35 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "skoda-superb",
        brand: "skoda",
        model: "Superb",
        years: "2001–2025",
        platform: "PQ46 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "skoda-kodiaq",
        brand: "skoda",
        model: "Kodiaq",
        years: "2016–2025",
        platform: "MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "skoda-kamiq",
        brand: "skoda",
        model: "Kamiq",
        years: "2019–2025",
        platform: "MQB-A0",
        tier: VagTier::A,
    },
    VagModel {
        id: "skoda-enyaq",
        brand: "skoda",
        model: "Enyaq",
        years: "2021–2025+",
        platform: "MEB",
        tier: VagTier::B,
    },
    // Seat
    VagModel {
        id: "seat-ibiza",
        brand: "seat",
        model: "Ibiza",
        years: "2002–2025",
        platform: "PQ25 / MQB-A0",
        tier: VagTier::A,
    },
    VagModel {
        id: "seat-leon",
        brand: "seat",
        model: "Leon",
        years: "2005–2025",
        platform: "PQ35 / MQB / MQB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "seat-ateca",
        brand: "seat",
        model: "Ateca",
        years: "2016–2025",
        platform: "MQB",
        tier: VagTier::A,
    },
    // Cupra
    VagModel {
        id: "cupra-formentor",
        brand: "cupra",
        model: "Formentor",
        years: "2020–2025",
        platform: "MQB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "cupra-born",
        brand: "cupra",
        model: "Born",
        years: "2021–2025+",
        platform: "MEB",
        tier: VagTier::B,
    },
    VagModel {
        id: "cupra-tavascan",
        brand: "cupra",
        model: "Tavascan",
        years: "2024–2025+",
        platform: "MEB",
        tier: VagTier::B,
    },
    // Porsche
    VagModel {
        id: "porsche-911",
        brand: "porsche",
        model: "911",
        years: "2005–2025",
        platform: "997 / 991 / 992",
        tier: VagTier::A,
    },
    VagModel {
        id: "porsche-cayenne",
        brand: "porsche",
        model: "Cayenne",
        years: "2003–2025",
        platform: "PL71 / MLB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "porsche-macan",
        brand: "porsche",
        model: "Macan",
        years: "2014–2025",
        platform: "MLB",
        tier: VagTier::A,
    },
    VagModel {
        id: "porsche-panamera",
        brand: "porsche",
        model: "Panamera",
        years: "2009–2025",
        platform: "MSB",
        tier: VagTier::A,
    },
    VagModel {
        id: "porsche-taycan",
        brand: "porsche",
        model: "Taycan",
        years: "2019–2025+",
        platform: "J1",
        tier: VagTier::B,
    },
    VagModel {
        id: "porsche-macan-ev",
        brand: "porsche",
        model: "Macan EV",
        years: "2024–2025+",
        platform: "PPE",
        tier: VagTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) model families.
pub fn tier_a_models() -> Vec<&'static VagModel> {
    VAG_MODELS
        .iter()
        .filter(|model| model.tier == VagTier::A)
        .collect()
}

/// Tier B (niche / new EV / SFD-era) model families.
pub fn tier_b_models() -> Vec<&'static VagModel> {
    VAG_MODELS
        .iter()
        .filter(|model| model.tier == VagTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static VagModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    VAG_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static VagModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    VAG_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Aggregated counts for a local VAG source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct VagSources {
    pub root: String,
    /// Number of `.lbl` files discovered (case-insensitive extension).
    pub label_files: usize,
    /// `.lbl` files parsed successfully with [`crate::lbl::LblFile::parse`].
    pub labels_parsed: usize,
    /// Total label blocks across successfully parsed `.lbl` files.
    pub label_blocks: usize,
    /// Number of `.dbc` files discovered (case-insensitive extension).
    pub dbc_files: usize,
    /// Total messages across successfully parsed `.dbc` files.
    pub dbc_messages: usize,
    /// Total signals across successfully parsed `.dbc` files.
    pub dbc_signals: usize,
    /// Non-label/non-DBC files located under a directory named `caruspex`.
    pub caruspex_files: usize,
    /// `default.json` signalsets under an `obdb` component (one per repo).
    pub obdb_repos: usize,
    /// Total commands across successfully parsed OBDb signalsets.
    pub obdb_commands: usize,
    /// Total signals across successfully parsed OBDb signalsets.
    pub obdb_signals: usize,
    /// All remaining files (licenses, READMEs, JSON/CSV notes, ODX, …).
    pub other_files: usize,
}

impl VagSources {
    /// Deterministic JSON object with the same fields as this struct.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("root".to_string(), Json::String(self.root.clone())),
            ("label_files".to_string(), Json::Number(self.label_files as f64)),
            ("labels_parsed".to_string(), Json::Number(self.labels_parsed as f64)),
            ("label_blocks".to_string(), Json::Number(self.label_blocks as f64)),
            ("dbc_files".to_string(), Json::Number(self.dbc_files as f64)),
            ("dbc_messages".to_string(), Json::Number(self.dbc_messages as f64)),
            ("dbc_signals".to_string(), Json::Number(self.dbc_signals as f64)),
            ("caruspex_files".to_string(), Json::Number(self.caruspex_files as f64)),
            ("obdb_repos".to_string(), Json::Number(self.obdb_repos as f64)),
            ("obdb_commands".to_string(), Json::Number(self.obdb_commands as f64)),
            ("obdb_signals".to_string(), Json::Number(self.obdb_signals as f64)),
            ("other_files".to_string(), Json::Number(self.other_files as f64)),
        ])
    }
}

/// Recursively scan `dir` and aggregate VAG source counts.
///
/// * `*.lbl` (case-insensitive) → [`crate::lbl::LblFile::parse`]: file count,
///   successful parse count and total label blocks; malformed or unreadable
///   files are skipped without failing the scan. Label files are decoded as
///   UTF-8, falling back to lossy UTF-8 for legacy ANSI/Windows-1252 bytes
///   (e.g. `°C` degree signs in real VCDS `.lbl` files); block structure is
///   ASCII, so block counts are unaffected.
/// * `*.dbc` (case-insensitive) → [`crate::dbc::DbcDatabase::parse`]: file
///   count and message/signal totals for successfully parsed files.
/// * Any other file directly or indirectly under a directory component named
///   `caruspex` → `caruspex_files`; remaining files → `other_files`.
///
/// A missing or non-directory `dir` returns [`Error::Io`]. Traversal order is
/// sorted so results are deterministic.
pub fn scan_vag_dir(dir: &str) -> Result<VagSources> {
    let root = Path::new(dir);
    let mut out = VagSources {
        root: dir.to_string(),
        label_files: 0,
        labels_parsed: 0,
        label_blocks: 0,
        dbc_files: 0,
        dbc_messages: 0,
        dbc_signals: 0,
        caruspex_files: 0,
        obdb_repos: 0,
        obdb_commands: 0,
        obdb_signals: 0,
        other_files: 0,
    };
    scan_dir_recursive(root, &mut out)?;
    Ok(out)
}

fn scan_dir_recursive(dir: &Path, out: &mut VagSources) -> Result<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let file_type = meta.file_type();
        if file_type.is_dir() {
            scan_dir_recursive(&path, out)?;
        } else if file_type.is_file() {
            scan_file(&path, out);
        } else if file_type.is_symlink() {
            // Follow symlinked files only (never symlinked directories, to
            // avoid cycles in local data trees).
            if let Ok(target) = std::fs::metadata(&path) {
                if target.is_file() {
                    scan_file(&path, out);
                }
            }
        }
    }
    Ok(())
}

fn read_text_lossy(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(err) => Some(String::from_utf8_lossy(err.as_bytes()).into_owned()),
    }
}

fn scan_file(path: &Path, out: &mut VagSources) {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());
    match extension.as_deref() {
        Some("lbl") => {
            out.label_files += 1;
            let Some(text) = read_text_lossy(path) else {
                return;
            };
            if let Ok(label) = LblFile::parse(&text) {
                out.labels_parsed += 1;
                out.label_blocks += label.blocks.len();
            }
        }
        Some("dbc") => {
            out.dbc_files += 1;
            let Some(text) = read_text_lossy(path) else {
                return;
            };
            if let Ok(db) = DbcDatabase::parse(&text) {
                out.dbc_messages += db.messages.len();
                out.dbc_signals += db
                    .messages
                    .iter()
                    .map(|message| message.signals.len())
                    .sum::<usize>();
            }
        }
        _ => {
            let is_default_json = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("default.json"));
            if is_default_json && under_component(path, "obdb") {
                out.obdb_repos += 1;
                let Some(text) = read_text_lossy(path) else {
                    return;
                };
                if let Ok(file) = ObdbFile::parse(&text) {
                    out.obdb_commands += file.commands.len();
                    out.obdb_signals += file
                        .commands
                        .iter()
                        .map(|command| command.signals.len())
                        .sum::<usize>();
                }
            } else if under_caruspex(path) {
                out.caruspex_files += 1;
            } else {
                out.other_files += 1;
            }
        }
    }
}

fn under_component(path: &Path, wanted: &str) -> bool {
    path.parent().is_some_and(|parent| {
        parent.components().any(|component| {
            component
                .as_os_str()
                .to_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(wanted))
        })
    })
}

fn under_caruspex(path: &Path) -> bool {
    path.parent().is_some_and(|parent| {
        parent.components().any(|component| {
            component
                .as_os_str()
                .to_str()
                .is_some_and(|name| name.eq_ignore_ascii_case("caruspex"))
        })
    })
}

fn find_dir_named(root: &Path, name: &str) -> Result<PathBuf> {
    fn walk(dir: &Path, name: &str) -> Option<PathBuf> {
        if dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            return Some(dir.to_path_buf());
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return None;
        };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                if let Some(found) = walk(&path, name) {
                    return Some(found);
                }
            }
        }
        None
    }
    if !root.is_dir() {
        return Err(Error::Io(format!("stat {}: not a directory", root.display())));
    }
    walk(root, name).ok_or_else(|| {
        Error::Protocol(format!("directory '{name}' not found under {}", root.display()))
    })
}

fn find_file_named(root: &Path, filename: &str) -> Result<PathBuf> {
    fn walk(dir: &Path, filename: &str) -> Option<PathBuf> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return None;
        };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in &paths {
            if path.is_file()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(filename))
            {
                return Some(path.clone());
            }
        }
        for path in paths {
            if path.is_dir() {
                if let Some(found) = walk(&path, filename) {
                    return Some(found);
                }
            }
        }
        None
    }
    if !root.is_dir() {
        return Err(Error::Io(format!("stat {}: not a directory", root.display())));
    }
    walk(root, filename)
        .ok_or_else(|| Error::Protocol(format!("file '{filename}' not found under {}", root.display())))
}

fn read_lossy(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

/// One VAG OBDb model signalset entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagObdbRepo {
    pub repo: String,
    pub commands: usize,
    pub signals: usize,
}

impl VagObdbRepo {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("repo".into(), Json::String(self.repo.clone())),
            ("commands".into(), Json::Number(self.commands as f64)),
            ("signals".into(), Json::Number(self.signals as f64)),
        ])
    }
}

/// Index all VAG OBDb model repos under `root` (finds the `obdb` directory
/// recursively; each immediate subdirectory is one model repo and its sorted
/// first `default.json` signalset is parsed with [`ObdbFile::parse`]).
pub fn load_vag_obdb_index(root: &str) -> Result<Vec<VagObdbRepo>> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let obdb_dir = find_dir_named(base, "obdb")?;
    let mut repo_dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(&obdb_dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", obdb_dir.display())))?
    {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", obdb_dir.display())))?;
        let path = entry.path();
        if path.is_dir() {
            repo_dirs.push((entry.file_name().to_string_lossy().into_owned(), path));
        }
    }
    repo_dirs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    for (repo, dir) in repo_dirs {
        let Ok(default_json) = find_file_named(&dir, "default.json") else {
            continue;
        };
        let text = read_lossy(&default_json)?;
        let (commands, signals) = match ObdbFile::parse(&text) {
            Ok(file) => (
                file.commands.len(),
                file.commands
                    .iter()
                    .map(|command| command.signals.len())
                    .sum::<usize>(),
            ),
            Err(_) => (0, 0),
        };
        out.push(VagObdbRepo {
            repo,
            commands,
            signals,
        });
    }
    Ok(out)
}

/// One Ross-Tech wiki fault-code entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagFaultCode {
    pub code: String,
    pub title: String,
    pub summary: String,
}

/// One Ross-Tech wiki procedure/coding page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagProcedure {
    pub title: String,
    pub summary: String,
}

/// Ross-Tech wiki extract (`fault_codes_full.json` + `procedures_and_coding.json`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RossTechDataset {
    pub fault_codes: Vec<VagFaultCode>,
    pub procedures: Vec<VagProcedure>,
}

fn snippet(text: &str, max_chars: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= max_chars {
        clean
    } else {
        let mut out: String = clean.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

impl RossTechDataset {
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            (
                "fault_codes".into(),
                Json::Number(self.fault_codes.len() as f64),
            ),
            ("procedures".into(), Json::Number(self.procedures.len() as f64)),
        ])
    }

    /// Case-insensitive substring search (empty query matches everything;
    /// `limit == 0` means no limit). Entries keep file order.
    pub fn search_fault_codes(&self, query: &str, limit: usize) -> Vec<&VagFaultCode> {
        let q = query.trim().to_ascii_lowercase();
        self.fault_codes
            .iter()
            .filter(|item| {
                q.is_empty()
                    || item.code.to_ascii_lowercase().contains(&q)
                    || item.title.to_ascii_lowercase().contains(&q)
                    || item.summary.to_ascii_lowercase().contains(&q)
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }

    pub fn search_procedures(&self, query: &str, limit: usize) -> Vec<&VagProcedure> {
        let q = query.trim().to_ascii_lowercase();
        self.procedures
            .iter()
            .filter(|item| {
                q.is_empty()
                    || item.title.to_ascii_lowercase().contains(&q)
                    || item.summary.to_ascii_lowercase().contains(&q)
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }
}

/// Parse `fault_codes_full.json` (`{"count":N,"codes":[{"title","summary"}]}`).
pub fn parse_ross_tech_fault_codes(text: &str) -> Result<Vec<VagFaultCode>> {
    let root = json::parse(text)?;
    let items = root
        .get("codes")
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol("ross-tech fault codes: missing codes array".into()))?;
    let mut out = Vec::new();
    for item in items {
        if item.as_object().is_none() {
            continue;
        }
        let title = item.get("title").and_then(Json::as_str).unwrap_or("").trim();
        if title.is_empty() {
            continue;
        }
        let code = title
            .split(" - ")
            .next()
            .unwrap_or(title)
            .trim()
            .to_string();
        out.push(VagFaultCode {
            code,
            title: title.to_string(),
            summary: item.get("summary").and_then(Json::as_str).unwrap_or("").to_string(),
        });
    }
    Ok(out)
}

/// Parse `procedures_and_coding.json` (`{"count":N,"pages":[{"title","summary"}]}`).
pub fn parse_ross_tech_procedures(text: &str) -> Result<Vec<VagProcedure>> {
    let root = json::parse(text)?;
    let items = root
        .get("pages")
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol("ross-tech procedures: missing pages array".into()))?;
    let mut out = Vec::new();
    for item in items {
        if item.as_object().is_none() {
            continue;
        }
        let title = item.get("title").and_then(Json::as_str).unwrap_or("").trim();
        if title.is_empty() {
            continue;
        }
        out.push(VagProcedure {
            title: title.to_string(),
            summary: item.get("summary").and_then(Json::as_str).unwrap_or("").to_string(),
        });
    }
    Ok(out)
}

/// Locate and parse the Ross-Tech wiki extracts under `root`.
pub fn load_ross_tech(root: &str) -> Result<RossTechDataset> {
    let base = Path::new(root);
    let fc_path = find_file_named(base, "fault_codes_full.json")?;
    let proc_path = find_file_named(base, "procedures_and_coding.json")?;
    let fault_codes = parse_ross_tech_fault_codes(&read_lossy(&fc_path)?)?;
    let procedures = parse_ross_tech_procedures(&read_lossy(&proc_path)?)?;
    Ok(RossTechDataset {
        fault_codes,
        procedures,
    })
}

/// One community coding/service page entry (CarScanner, Mr-Fix, …).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagCommunityPost {
    pub file: String,
    pub source: String,
    pub kind: String,
    pub slug: String,
    pub title: String,
    pub url: String,
    pub text: String,
}

impl VagCommunityPost {
    pub fn snippet_json(&self, max_chars: usize) -> Json {
        Json::Object(vec![
            ("file".into(), Json::String(self.file.clone())),
            ("source".into(), Json::String(self.source.clone())),
            ("kind".into(), Json::String(self.kind.clone())),
            ("slug".into(), Json::String(self.slug.clone())),
            ("title".into(), Json::String(self.title.clone())),
            ("url".into(), Json::String(self.url.clone())),
            (
                "snippet".into(),
                Json::String(snippet(&self.text, max_chars)),
            ),
        ])
    }
}

/// Parsed community coding posts/pages from `data/vag/community_coding/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagCommunityCoding {
    pub files: usize,
    pub guides: usize,
    pub posts: usize,
    pub entries: Vec<VagCommunityPost>,
}

impl VagCommunityCoding {
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("files".into(), Json::Number(self.files as f64)),
            ("guides".into(), Json::Number(self.guides as f64)),
            ("posts".into(), Json::Number(self.posts as f64)),
            ("entries".into(), Json::Number(self.entries.len() as f64)),
        ])
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<&VagCommunityPost> {
        let q = query.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .filter(|item| {
                q.is_empty()
                    || item.title.to_ascii_lowercase().contains(&q)
                    || item.slug.to_ascii_lowercase().contains(&q)
                    || item.url.to_ascii_lowercase().contains(&q)
                    || item.text.to_ascii_lowercase().contains(&q)
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }
}

/// Load all JSON files under the `community_coding` directory found under
/// `root` (`carscanner_coding_guides.json`, `carscanner_pages.json`,
/// `carscanner_posts.json`, `mrfix_vag_posts.json`). Objects with `pages` or
/// `posts` arrays are flattened into [`VagCommunityPost`] entries; pages from
/// `*_coding_guides.json` count as `guides`, all other entries as `posts`.
pub fn load_community_coding(root: &str) -> Result<VagCommunityCoding> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let dir = find_dir_named(base, "community_coding")?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort();
    let mut out = VagCommunityCoding {
        files: files.len(),
        guides: 0,
        posts: 0,
        entries: Vec::new(),
    };
    for path in files {
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let root_value = json::parse(&read_lossy(&path)?)?;
        let source = root_value
            .get("source")
            .and_then(Json::as_str)
            .unwrap_or(&file_name)
            .to_string();
        for (array_key, kind) in [("pages", "page"), ("posts", "post")] {
            let Some(items) = root_value.get(array_key).and_then(Json::as_array) else {
                continue;
            };
            let is_guide_file = file_name.to_ascii_lowercase().contains("coding_guides");
            for item in items {
                if item.as_object().is_none() {
                    continue;
                }
                let text = item.get("text").and_then(Json::as_str).unwrap_or("").to_string();
                let title = item
                    .get("title")
                    .and_then(Json::as_str)
                    .map(str::to_string)
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| snippet(&text, 60));
                let post = VagCommunityPost {
                    file: file_name.clone(),
                    source: source.clone(),
                    kind: kind.to_string(),
                    slug: item.get("slug").and_then(Json::as_str).unwrap_or("").to_string(),
                    title,
                    url: item.get("url").and_then(Json::as_str).unwrap_or("").to_string(),
                    text,
                };
                if is_guide_file {
                    out.guides += 1;
                } else {
                    out.posts += 1;
                }
                out.entries.push(post);
            }
        }
    }
    Ok(out)
}

/// One row of `vw-flash/data/box_codes.csv` (Simos ECU box-code table).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagBoxCode {
    pub box_code: String,
    pub box_version: String,
    pub engine_name: String,
    pub cboot_version: String,
    pub asw_version: String,
    pub cal_version: String,
    pub ecm3_address_start: u64,
    pub ecm3_address_end: u64,
}

/// One row of `vw-flash/data/dtcs.csv` (VAG internal code ↔ P-code).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagFlashDtc {
    pub code: String,
    pub pcode: String,
    pub name: String,
    pub symbol: String,
}

/// One row of `vw-flash/logs/csv/parameters_22.csv` (UDS `0x22` parameter
/// table; `address` is `None` for the `0xffff` sentinel/invalid values).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagParam22 {
    pub name: String,
    pub unit: String,
    pub equation: String,
    pub format: String,
    pub address_raw: String,
    pub address: Option<u32>,
    pub length: Option<u8>,
    pub signed: bool,
}

/// Summary of one MCD flash ODX fixture (`legacy.odx`/`modern.odx`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagFlashOdx {
    pub file: String,
    pub flash_id: String,
    pub ecu_mems: usize,
    pub datablocks: usize,
    pub flashdatas: usize,
}

/// Aggregated VW Flash corpus (box codes, DTCs, `0x22` parameters, flash ODX).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagFlashDataset {
    pub box_codes: Vec<VagBoxCode>,
    pub dtcs: Vec<VagFlashDtc>,
    pub params22: Vec<VagParam22>,
    pub params3e_files: usize,
    pub odx: Vec<VagFlashOdx>,
}

impl VagFlashDataset {
    pub fn valid_param_addresses(&self) -> usize {
        self.params22.iter().filter(|p| p.address.is_some()).count()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("box_codes".into(), Json::Number(self.box_codes.len() as f64)),
            ("dtcs".into(), Json::Number(self.dtcs.len() as f64)),
            ("params22".into(), Json::Number(self.params22.len() as f64)),
            (
                "params22_valid_addresses".into(),
                Json::Number(self.valid_param_addresses() as f64),
            ),
            (
                "params3e_files".into(),
                Json::Number(self.params3e_files as f64),
            ),
            ("odx_files".into(), Json::Number(self.odx.len() as f64)),
        ])
    }
}

fn csv_rows(text: &str) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        rows.push(crate::equation::split_csv_line(trimmed)?);
    }
    Ok(rows)
}

fn csv_header_indices(header: &[String]) -> std::collections::BTreeMap<String, usize> {
    let mut map = std::collections::BTreeMap::new();
    for (idx, name) in header.iter().enumerate() {
        let key: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        map.entry(key).or_insert(idx);
    }
    map
}

fn parse_u64_auto(raw: &str) -> Option<u64> {
    let text = raw.trim();
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else {
        text.parse::<u64>().ok()
    }
}

/// Parse `vw-flash/data/box_codes.csv`.
pub fn parse_vw_flash_box_codes(text: &str) -> Result<Vec<VagBoxCode>> {
    let rows = csv_rows(text)?;
    let Some(header) = rows.first() else {
        return Ok(Vec::new());
    };
    let idx = csv_header_indices(header);
    let need = |key: &str| idx.get(key).copied();
    let (Some(i_box), Some(i_ver), Some(i_engine), Some(i_cboot), Some(i_asw), Some(i_cal), Some(i_start), Some(i_end)) = (
        need("boxcode"),
        need("boxversion"),
        need("enginename"),
        need("cbootversion"),
        need("aswversion"),
        need("calversion"),
        need("ecm3addressstart"),
        need("ecm3addressend"),
    ) else {
        return Err(Error::Protocol("vw-flash box_codes.csv: missing required header columns".into()));
    };
    let mut out = Vec::new();
    for row in rows.iter().skip(1) {
        let get = |i: usize| row.get(i).map(String::as_str).unwrap_or("").trim();
        if get(i_box).is_empty() {
            continue;
        }
        out.push(VagBoxCode {
            box_code: get(i_box).to_string(),
            box_version: get(i_ver).to_string(),
            engine_name: get(i_engine).to_string(),
            cboot_version: get(i_cboot).to_string(),
            asw_version: get(i_asw).to_string(),
            cal_version: get(i_cal).to_string(),
            ecm3_address_start: parse_u64_auto(get(i_start)).unwrap_or(0),
            ecm3_address_end: parse_u64_auto(get(i_end)).unwrap_or(0),
        });
    }
    Ok(out)
}

/// Parse `vw-flash/data/dtcs.csv`.
pub fn parse_vw_flash_dtcs(text: &str) -> Result<Vec<VagFlashDtc>> {
    let rows = csv_rows(text)?;
    let Some(header) = rows.first() else {
        return Ok(Vec::new());
    };
    let idx = csv_header_indices(header);
    let (Some(i_code), Some(i_pcode), Some(i_name)) =
        (idx.get("code").copied(), idx.get("pcode").copied(), idx.get("name").copied())
    else {
        return Err(Error::Protocol("vw-flash dtcs.csv: missing code/pcode/name columns".into()));
    };
    let i_symbol = idx.get("symbol").copied();
    let mut out = Vec::new();
    for row in rows.iter().skip(1) {
        let get = |i: usize| row.get(i).map(String::as_str).unwrap_or("").trim();
        if get(i_code).is_empty() && get(i_pcode).is_empty() {
            continue;
        }
        out.push(VagFlashDtc {
            code: get(i_code).to_string(),
            pcode: get(i_pcode).to_string(),
            name: get(i_name).to_string(),
            symbol: i_symbol.map(get).unwrap_or("").to_string(),
        });
    }
    Ok(out)
}

/// Parse `vw-flash/logs/csv/parameters_22.csv`.
pub fn parse_vw_flash_parameters_22(text: &str) -> Result<Vec<VagParam22>> {
    let rows = csv_rows(text)?;
    let Some(header) = rows.first() else {
        return Ok(Vec::new());
    };
    let idx = csv_header_indices(header);
    let (Some(i_name), Some(i_addr), Some(i_len)) = (
        idx.get("name").copied(),
        idx.get("address").copied(),
        idx.get("length").copied(),
    ) else {
        return Err(Error::Protocol("vw-flash parameters_22.csv: missing name/address/length columns".into()));
    };
    let i_unit = idx.get("unit").copied();
    let i_eq = idx.get("equation").copied();
    let i_fmt = idx.get("format").copied();
    let i_signed = idx.get("signed").copied();
    let mut out = Vec::new();
    for row in rows.iter().skip(1) {
        let get = |i: Option<usize>| i.and_then(|i| row.get(i)).map(String::as_str).unwrap_or("").trim();
        let name = get(Some(i_name));
        if name.is_empty() {
            continue;
        }
        let address_raw = get(Some(i_addr)).to_string();
        let address = parse_u64_auto(&address_raw)
            .filter(|value| *value <= u32::MAX as u64)
            .map(|value| value as u32)
            .filter(|value| *value != 0xFFFF);
        let length = parse_u64_auto(get(Some(i_len)))
            .filter(|value| *value <= u8::MAX as u64)
            .map(|value| value as u8);
        out.push(VagParam22 {
            name: name.to_string(),
            unit: get(i_unit).to_string(),
            equation: get(i_eq).to_string(),
            format: get(i_fmt).to_string(),
            address_raw,
            address,
            length,
            signed: get(i_signed).eq_ignore_ascii_case("true"),
        });
    }
    Ok(out)
}

/// Parse one MCD flash ODX (`legacy.odx`/`modern.odx`): requires a `FLASH`
/// element and extracts short name plus ECU-MEM/DATABLOCK/FLASHDATA counts.
pub fn parse_vag_flash_odx(file: &str, text: &str) -> Result<VagFlashOdx> {
    let root = crate::xml::parse(text)?;
    let flash = root
        .find_descendant("FLASH")
        .ok_or_else(|| Error::Protocol("flash odx: missing FLASH element".into()))?;
    let short_name = flash
        .child("SHORT-NAME")
        .map(|el| el.text_trimmed().to_string())
        .filter(|name| !name.is_empty())
        .or_else(|| flash.attr("ID").map(str::to_string))
        .unwrap_or_default();
    Ok(VagFlashOdx {
        file: file.to_string(),
        flash_id: short_name,
        ecu_mems: flash.find_all("ECU-MEM").len(),
        datablocks: flash.find_all("DATABLOCK").len(),
        flashdatas: flash.find_all("FLASHDATA").len(),
    })
}

/// Load the VW Flash + MCD ODX corpus under `root` (finds `box_codes.csv`,
/// `dtcs.csv`, `parameters_22.csv` under a `vw-flash` component and `*.odx`
/// under an `mcd-diag-rs` component). Missing root is `Error::Io`; if no
/// `box_codes.csv` or `dtcs.csv` is found, `Error::Protocol`.
pub fn load_vag_flash(root: &str) -> Result<VagFlashDataset> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let mut files = Vec::new();
    collect_all_files(base, &mut files)?;
    files.sort();
    let mut box_codes = Vec::new();
    let mut dtcs = Vec::new();
    let mut params22 = Vec::new();
    let mut params3e_files = 0usize;
    let mut odx = Vec::new();
    for path in &files {
        let rel = path
            .strip_prefix(base)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if under_component(path, "vw-flash") {
            if name.eq_ignore_ascii_case("box_codes.csv") {
                box_codes = parse_vw_flash_box_codes(&read_lossy(path)?)?;
            } else if name.eq_ignore_ascii_case("dtcs.csv") {
                dtcs = parse_vw_flash_dtcs(&read_lossy(path)?)?;
            } else if name.eq_ignore_ascii_case("parameters_22.csv") {
                params22 = parse_vw_flash_parameters_22(&read_lossy(path)?)?;
            } else if name.to_ascii_lowercase().starts_with("parameters_3e_")
                && name.to_ascii_lowercase().ends_with(".csv")
            {
                params3e_files += 1;
            }
        }
        if under_component(path, "mcd-diag-rs")
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("odx"))
        {
            odx.push(parse_vag_flash_odx(&rel, &read_lossy(path)?)?);
        }
    }
    if box_codes.is_empty() && dtcs.is_empty() {
        return Err(Error::Protocol(format!(
            "no vw-flash box_codes.csv/dtcs.csv found under {root}"
        )));
    }
    Ok(VagFlashDataset {
        box_codes,
        dtcs,
        params22,
        params3e_files,
        odx,
    })
}

fn collect_all_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            collect_all_files(&path, out)?;
        } else if meta.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// Deterministic JSON report for the VAG catalog (and optionally scan
/// counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order), `models`
/// (`[{id, brand, model, years, platform, tier}]`, catalog order) and
/// `sources` when `sources` is `Some` (see [`VagSources::to_json`]).
pub fn vag_report_json(sources: Option<&VagSources>) -> Json {
    let total = VAG_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in VAG_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = VAG_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = VAG_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == VagTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = VAG_MODELS
        .iter()
        .map(|model| {
            Json::Object(vec![
                ("id".to_string(), Json::String(model.id.to_string())),
                ("brand".to_string(), Json::String(model.brand.to_string())),
                ("model".to_string(), Json::String(model.model.to_string())),
                ("years".to_string(), Json::String(model.years.to_string())),
                (
                    "platform".to_string(),
                    Json::String(model.platform.to_string()),
                ),
                (
                    "tier".to_string(),
                    Json::String(model.tier.as_str().to_string()),
                ),
            ])
        })
        .collect();

    let mut fields: Vec<(String, Json)> = vec![
        ("models_total".to_string(), Json::Number(total as f64)),
        ("tier_a_total".to_string(), Json::Number(tier_a as f64)),
        ("tier_b_total".to_string(), Json::Number(tier_b as f64)),
        ("brands".to_string(), Json::Array(brands)),
        ("models".to_string(), Json::Array(models)),
    ];
    if let Some(sources) = sources {
        fields.push(("sources".to_string(), sources.to_json()));
    }
    Json::Object(fields)
}

/// Look up a manufacturer-specific Volkswagen DTC through the `vag` brand
/// chain (`automotive9::brand_manufacturers("vag")` → `Volkswagen`).
///
/// Returns `(manufacturer, description)` pairs in `Auto9Db` order; empty
/// when the code is unknown or only present for other manufacturers.
pub fn vag_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for manufacturer in crate::automotive9::brand_manufacturers("vag") {
        if let Some((name, description)) = auto9.lookup_named(manufacturer, code) {
            out.push((name.to_string(), description.to_string()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    struct TempTree(PathBuf);

    impl TempTree {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join(format!(
                "openlaunch-oem-vag-{tag}-{}-{nanos}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempTree(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn str_path(&self) -> String {
            self.0.to_string_lossy().to_string()
        }

        fn write(&self, rel: &str, data: &[u8]) {
            let path = self.0.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&path, data).unwrap();
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const LBL_A: &str = "; VCDS Label File\n001,0,General\n001,1,Engine Speed,(G28),Range: 0...6800 RPM\n001,2,Coolant Temperature,(G62)\n002,0,Idle\n002,1,Idle Speed\nA001,0,Adaptation\nA001,1,Channel 1 value\nREDIRECT,fixture-002.LBL,ZZ\n";
    const LBL_B: &str = "003,0,Second File\n003,1,Value\n";
    const DBC_FIXTURE: &str = r#"
VERSION ""

NS_ :
    CM_
    BA_

BS_:

BU_: ECM ECU

BO_ 256 EngineData: 8 ECM
 SG_ EngineSpeed : 7|16@1+ (0.25,0) [0|16383.75] "rpm" ECM
 SG_ EngineTemp m0 : 23|8@1- (1,-40) [-40|215] "degC" ECM
 SG_ Throttle : 24|8@0+ (0.1,0) [0|25.5] "%" ECU

BO_ 257 BodyData: 4 ECU
 SG_ DoorOpen : 0|1@0+ (1,0) [0|1] "" ECU

CM_ SG_ 256 EngineSpeed "Engine speed";
"#;

    #[test]
    fn catalog_has_unique_tiers_and_all_brands() {
        assert!(VAG_MODELS.len() >= 25, "expected at least 25 model families");
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(!a.is_empty());
        assert!(!b.is_empty());
        assert_eq!(a.len(), VAG_MODELS.iter().filter(|m| m.tier == VagTier::A).count());
        assert_eq!(b.len(), VAG_MODELS.iter().filter(|m| m.tier == VagTier::B).count());
        assert_eq!(a.len() + b.len(), VAG_MODELS.len());
        // Target families are all Tier A; the brand gate requires them.
        assert!(a.len() >= 25);

        let allowed_brands = ["volkswagen", "audi", "seat", "cupra", "skoda", "porsche"];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in VAG_MODELS {
            assert!(ids.insert(model.id), "duplicate id {}", model.id);
            assert!(
                allowed_brands.contains(&model.brand),
                "unexpected brand {} for {}",
                model.brand,
                model.id
            );
            brands.insert(model.brand);
            assert!(!model.model.trim().is_empty());
            assert!(!model.platform.trim().is_empty());
            assert!(
                model
                    .id
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-'),
                "id is not lowercase-kebab: {}",
                model.id
            );
            assert!(!model.id.starts_with('-') && !model.id.ends_with('-'));
            assert!(!model.id.contains("--"));
            let start_year: u32 = model
                .years
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or_else(|_| panic!("years should start with a year: {}", model.years));
            assert!(
                (1996..=2025).contains(&start_year),
                "year start {} out of range for {}",
                start_year,
                model.id
            );
            assert!(model.years.contains('–'), "years should be a range: {}", model.years);
            assert_eq!(model_by_id(model.id), Some(model));
            assert_eq!(model_by_id(&model.id.to_ascii_uppercase()), Some(model));
            assert_eq!(model_by_id(&format!("  {}  ", model.id)), Some(model));
            assert!(models_by_brand(model.brand).iter().any(|m| m.id == model.id));
            assert!(models_by_brand(&model.brand.to_ascii_uppercase())
                .iter()
                .any(|m| m.id == model.id));
        }
        assert_eq!(brands.len(), 6);
        for brand in allowed_brands {
            assert!(!models_by_brand(brand).is_empty(), "no models for {brand}");
        }
        assert!(models_by_brand("bmw").is_empty());
        assert!(models_by_brand("").is_empty());
        assert!(model_by_id("no-such-model").is_none());
        assert!(model_by_id("").is_none());

        for id in [
            "volkswagen-polo",
            "volkswagen-golf",
            "volkswagen-passat",
            "volkswagen-jetta",
            "volkswagen-tiguan",
            "volkswagen-t-roc-taigo",
            "volkswagen-caddy-transporter",
            "volkswagen-id3-id5",
            "audi-a3",
            "audi-a4",
            "audi-a6",
            "audi-q2",
            "audi-q3",
            "audi-q5",
            "audi-q7",
            "skoda-fabia",
            "skoda-octavia",
            "skoda-superb",
            "skoda-kodiaq",
            "skoda-kamiq",
            "seat-ibiza",
            "seat-leon",
            "seat-ateca",
            "cupra-formentor",
            "porsche-911",
            "porsche-cayenne",
            "porsche-macan",
            "porsche-panamera",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, VagTier::A, "{id} should be Tier A");
        }
        for id in [
            "volkswagen-id7",
            "audi-q4-e-tron",
            "audi-q8-e-tron",
            "skoda-enyaq",
            "cupra-born",
            "cupra-tavascan",
            "porsche-taycan",
            "porsche-macan-ev",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, VagTier::B, "{id} should be Tier B");
        }
        assert_eq!(VagTier::A.as_str(), "A");
        assert_eq!(VagTier::B.as_str(), "B");
    }

    #[test]
    fn scan_vag_dir_aggregates_lbl_dbc_caruspex_and_other_files() {
        let tree = TempTree::new("scan");
        // Label files: valid UTF-8, uppercase extension, legacy Windows-1252
        // (° = 0xB0) and a malformed file rejected by LblFile::parse.
        tree.write("labels/fixture-001.lbl", LBL_A.as_bytes());
        tree.write("labels/nested/fixture-002.LBL", LBL_B.as_bytes());
        tree.write(
            "labels/latin1.lbl",
            b"004,0,Coolant\n004,1,Coolant Temp \xb0C\n",
        );
        tree.write("labels/bad.lbl", b"001,x,oops\n");
        // DBC files: one valid + one malformed.
        tree.write("dbc/vw_fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("dbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/vag.csv", b"brand,model\n");
        tree.write("caruspex/nested/porsche.csv", b"brand,model\n");
        // OBDb signalset under an `obdb` component.
        tree.write(
            "obdb/Fixture-Repo/signalsets/v3/default.json",
            br#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        );
        // Miscellaneous files.
        tree.write("README.md", b"notes");
        tree.write("opendbc/LICENSE", b"MIT");

        let root = tree.str_path();
        let sources = scan_vag_dir(&root).unwrap();
        assert_eq!(
            sources,
            VagSources {
                root: root.clone(),
                label_files: 4,
                labels_parsed: 3,
                label_blocks: 5,
                dbc_files: 2,
                dbc_messages: 2,
                dbc_signals: 4,
                caruspex_files: 2,
                obdb_repos: 1,
                obdb_commands: 1,
                obdb_signals: 1,
                other_files: 2,
            }
        );

        let json_value = sources.to_json();
        let object = json_value.as_object().expect("to_json returns an object");
        assert_eq!(object.len(), 12);
        assert_eq!(json_value.get("root").and_then(Json::as_str), Some(root.as_str()));
        assert_eq!(json_value.get("label_files").and_then(Json::as_u32), Some(4));
        assert_eq!(json_value.get("labels_parsed").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("label_blocks").and_then(Json::as_u32), Some(5));
        assert_eq!(json_value.get("dbc_files").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("dbc_messages").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("dbc_signals").and_then(Json::as_u32), Some(4));
        assert_eq!(json_value.get("caruspex_files").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("obdb_repos").and_then(Json::as_u32), Some(1));
        assert_eq!(json_value.get("obdb_commands").and_then(Json::as_u32), Some(1));
        assert_eq!(json_value.get("obdb_signals").and_then(Json::as_u32), Some(1));
        assert_eq!(json_value.get("other_files").and_then(Json::as_u32), Some(2));

        // Empty directory is a valid all-zero scan.
        let empty = TempTree::new("empty");
        let empty_sources = scan_vag_dir(&empty.str_path()).unwrap();
        assert_eq!(empty_sources.root, empty.str_path());
        assert_eq!(empty_sources.label_files, 0);
        assert_eq!(empty_sources.labels_parsed, 0);
        assert_eq!(empty_sources.label_blocks, 0);
        assert_eq!(empty_sources.dbc_files, 0);
        assert_eq!(empty_sources.dbc_messages, 0);
        assert_eq!(empty_sources.dbc_signals, 0);
        assert_eq!(empty_sources.caruspex_files, 0);
        assert_eq!(empty_sources.other_files, 0);

        // Missing path and regular-file path are Io errors.
        let missing = tree.path().join("does-not-exist");
        match scan_vag_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_vag_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn vag_report_json_is_deterministic_and_carries_sources() {
        let report = vag_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(VAG_MODELS.len() as u32)
        );
        assert_eq!(
            report.get("tier_a_total").and_then(Json::as_u32),
            Some(tier_a_models().len() as u32)
        );
        assert_eq!(
            report.get("tier_b_total").and_then(Json::as_u32),
            Some(tier_b_models().len() as u32)
        );

        let brands = report.get("brands").unwrap().as_array().unwrap();
        assert_eq!(brands.len(), 6);
        let mut sum_models = 0usize;
        let mut sum_a = 0usize;
        let mut sum_b = 0usize;
        for entry in brands {
            let brand = entry.get("brand").and_then(Json::as_str).unwrap();
            let models = entry.get("models").and_then(Json::as_u32).unwrap() as usize;
            let a = entry.get("tier_a").and_then(Json::as_u32).unwrap() as usize;
            let b = entry.get("tier_b").and_then(Json::as_u32).unwrap() as usize;
            assert_eq!(models, models_by_brand(brand).len());
            assert_eq!(a, models_by_brand(brand).iter().filter(|m| m.tier == VagTier::A).count());
            assert_eq!(b, models_by_brand(brand).iter().filter(|m| m.tier == VagTier::B).count());
            assert_eq!(a + b, models);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, VAG_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        assert_eq!(
            brands[0].get("brand").and_then(Json::as_str),
            Some("volkswagen")
        );

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), VAG_MODELS.len());
        for (entry, model) in models.iter().zip(VAG_MODELS) {
            assert_eq!(entry.get("id").and_then(Json::as_str), Some(model.id));
            assert_eq!(entry.get("brand").and_then(Json::as_str), Some(model.brand));
            assert_eq!(entry.get("model").and_then(Json::as_str), Some(model.model));
            assert_eq!(entry.get("years").and_then(Json::as_str), Some(model.years));
            assert_eq!(entry.get("platform").and_then(Json::as_str), Some(model.platform));
            assert_eq!(entry.get("tier").and_then(Json::as_str), Some(model.tier.as_str()));
            assert_eq!(entry.as_object().unwrap().len(), 6);
        }
        // No invented identifiers: catalog strings only describe metadata.
        let text = json::stringify(&report);
        assert_eq!(text, json::stringify(&vag_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", VAG_MODELS.len())));

        let sources = VagSources {
            root: "data/vag".to_string(),
            label_files: 5,
            labels_parsed: 4,
            label_blocks: 9,
            dbc_files: 2,
            dbc_messages: 7,
            dbc_signals: 21,
            caruspex_files: 3,
            obdb_repos: 0,
            obdb_commands: 0,
            obdb_signals: 0,
            other_files: 1,
        };
        let with_sources = vag_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&vag_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(VAG_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/vag\",\"label_files\":5,\"labels_parsed\":4,\"label_blocks\":9,\"dbc_files\":2,\"dbc_messages\":7,\"dbc_signals\":21,\"caruspex_files\":3,\"obdb_repos\":0,\"obdb_commands\":0,\"obdb_signals\":0,\"other_files\":1}"
        ));
    }

    #[test]
    fn vag_dtc_lookup_uses_volkswagen_dictionary() {
        let db = Auto9Db::parse_json(
            "Volkswagen",
            r#"{"P0301":"VW misfire","00003":"Brake control unit"}"#,
        )
        .unwrap();
        assert_eq!(
            vag_dtc_lookup(&db, "P0301"),
            vec![("Volkswagen".to_string(), "VW misfire".to_string())]
        );
        assert_eq!(
            vag_dtc_lookup(&db, " p0301 "),
            vec![("Volkswagen".to_string(), "VW misfire".to_string())]
        );
        assert_eq!(
            vag_dtc_lookup(&db, "00003"),
            vec![("Volkswagen".to_string(), "Brake control unit".to_string())]
        );
        assert!(vag_dtc_lookup(&db, "P9999").is_empty());
        // Entries owned by another manufacturer are not returned for `vag`.
        let other = Auto9Db::parse_json("BMW", r#"{"P0301":"BMW misfire"}"#).unwrap();
        assert!(vag_dtc_lookup(&other, "P0301").is_empty());
        let empty = Auto9Db::parse_json("Volkswagen", "{}").unwrap();
        assert!(vag_dtc_lookup(&empty, "P0301").is_empty());
    }

    #[test]
    fn real_data_smoke_vag_and_auto9() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(vag_dir) = ["data/vag", "../../data/vag"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_vag_dir(vag_dir).expect("scan data/vag");
        println!(
            "oem_vag smoke: root={} label_files={} labels_parsed={} label_blocks={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} other_files={}",
            sources.root,
            sources.label_files,
            sources.labels_parsed,
            sources.label_blocks,
            sources.dbc_files,
            sources.dbc_messages,
            sources.dbc_signals,
            sources.caruspex_files,
            sources.other_files
        );
        assert!(sources.label_files > 0);
        assert!(sources.labels_parsed > 0);
        assert!(sources.dbc_files > 0);

        let mut entries: Vec<PathBuf> = std::fs::read_dir(vag_dir)
            .expect("read data/vag")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_vag_dir(&path) {
                println!(
                    "oem_vag source: {} label_files={} labels_parsed={} label_blocks={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} other_files={}",
                    entry.file_name().unwrap_or_default().to_string_lossy(),
                    counts.label_files,
                    counts.labels_parsed,
                    counts.label_blocks,
                    counts.dbc_files,
                    counts.dbc_messages,
                    counts.dbc_signals,
                    counts.caruspex_files,
                    counts.other_files
                );
            }
        }

        for (dir, part_number) in [
            (format!("{vag_dir}/vag-blocks/Labels"), "03G 906 018 DT"),
            (format!("{vag_dir}/gnits-vag-labels"), "070 906 016 DE"),
            (format!("{vag_dir}/vagdroid/labels"), "038 906 016 H"),
        ] {
            match crate::lbl::resolve_in_dir(&dir, part_number, None) {
                Ok(resolved) => println!(
                    "oem_vag sample: pn={} file={} blocks={} chain={} redirected={} title={:?}",
                    part_number,
                    resolved.file,
                    resolved.label.blocks.len(),
                    resolved.chain.len(),
                    resolved.redirected,
                    resolved.label.block(1).and_then(|block| block.title())
                ),
                Err(err) => println!("oem_vag sample: pn={} error={err:?}", part_number),
            }
        }

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        let vw_count = auto9.manufacturer_codes("Volkswagen");
        println!(
            "oem_vag auto9: dir={} total={} manufacturers={} Volkswagen={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            vw_count
        );
        assert_eq!(vw_count, Some(9137), "Automotive-9 Volkswagen dictionary count");
        assert_eq!(
            vag_dtc_lookup(&auto9, "P0301"),
            vec![(
                "Volkswagen".to_string(),
                "Cylinder 1 Misfire Detected".to_string()
            )]
        );
        assert!(vag_dtc_lookup(&auto9, "P99999").is_empty());
    }

    #[test]
    fn ross_tech_community_flash_and_obdb_parsers() {
        let faults = parse_ross_tech_fault_codes(
            r#"{"count":2,"codes":[
              {"title":"00003 - Control Module","summary":"Control Module faulty"},
              {"title":"16706 - Engine Speed Sensor","summary":"G28 implausible"}]}"#,
        )
        .unwrap();
        assert_eq!(faults.len(), 2);
        assert_eq!(faults[0].code, "00003");
        assert_eq!(faults[0].title, "00003 - Control Module");
        assert_eq!(faults[1].code, "16706");
        let procs = parse_ross_tech_procedures(
            r#"{"count":1,"pages":[{"title":"1.2L CR TDI (CFWA)","summary":"Security Access and coding"}]}"#,
        )
        .unwrap();
        assert_eq!(procs.len(), 1);
        let ross = RossTechDataset {
            fault_codes: faults,
            procedures: procs,
        };
        assert_eq!(ross.search_fault_codes("g28", 0).len(), 1);
        assert_eq!(ross.search_fault_codes("", 1).len(), 1);
        assert_eq!(ross.search_procedures("cfwa", 0).len(), 1);
        assert!(ross.search_procedures("nomatch", 0).is_empty());
        assert_eq!(ross.summary_json().get("fault_codes").and_then(Json::as_u32), Some(2));
        assert!(parse_ross_tech_fault_codes("{}").is_err());
        assert!(parse_ross_tech_procedures("[]").is_err());

        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-vag-local-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let comm = tmp.join("community_coding");
        std::fs::create_dir_all(&comm).unwrap();
        std::fs::write(
            comm.join("carscanner_coding_guides.json"),
            r#"{"source":"https://carscanner.info","pages":[{"url":"u1","text":"MQB guide text"},{"url":"u2","text":"PQ26 guide text"}]}"#,
        )
        .unwrap();
        std::fs::write(
            comm.join("mrfix_vag_posts.json"),
            r#"{"source":"https://mr-fix.info","posts":[{"slug":"s1","title":"VAG coding","url":"u3","text":"hello world"}]}"#,
        )
        .unwrap();
        let community = load_community_coding(&tmp.to_string_lossy()).unwrap();
        assert_eq!(community.files, 2);
        assert_eq!(community.guides, 2);
        assert_eq!(community.posts, 1);
        assert_eq!(community.entries.len(), 3);
        assert_eq!(community.search("hello", 0).len(), 1);
        assert_eq!(community.search("", 1).len(), 1);
        assert_eq!(community.summary_json().get("guides").and_then(Json::as_u32), Some(2));

        let box_codes = parse_vw_flash_box_codes(
            "box_code,box_version,engine_name,cboot_version,asw_version,cal_version,ecm3_address_start,ecm3_address_end,allowed_boxcodes\n\
             03F906070A,9688,SIMOS10.10,SA161,SA161EB0,SA100EB0,535184512,535186716,[]\n\
             03F906070AA,8919,SIMOS10.13,SA381,SA381I23,SA300I23,35144,37372,[]\n",
        )
        .unwrap();
        assert_eq!(box_codes.len(), 2);
        assert_eq!(box_codes[0].engine_name, "SIMOS10.10");
        assert_eq!(box_codes[0].ecm3_address_start, 535184512);
        let flash_dtcs = parse_vw_flash_dtcs(
            "code,pcode,name,symbol\n14823,P060600,ECM/PCM Processor,SYM.14823\n14824,P157500,Engine Mount,,\n",
        )
        .unwrap();
        assert_eq!(flash_dtcs.len(), 2);
        assert_eq!(flash_dtcs[0].pcode, "P060600");
        assert_eq!(flash_dtcs[0].name, "ECM/PCM Processor");
        let params = parse_vw_flash_parameters_22(
            "Name,Unit,Equation,Format,Address,Length,Signed,ProgMin,ProgMax,WarnMin,WarnMax,Smoothing,Enabled,Tabs,Assign To\n\
             Airflow,kg/hr,x,%01.0f,0x2032,2,FALSE,0,2000,-1000,5000,0,TRUE,Airflow,air\n\
             Dummy,%,x,%01.0f,0xffff,1,TRUE,0,100,0,100,0,TRUE,Tabs,\n",
        )
        .unwrap();
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].address, Some(0x2032));
        assert_eq!(params[0].length, Some(2));
        assert!(!params[0].signed);
        assert_eq!(params[1].address, None);
        assert!(params[1].signed);
        let odx = parse_vag_flash_odx(
            "fixture.odx",
            r#"<ODX><FLASH ID="FL_TEST"><SHORT-NAME>FL_TEST</SHORT-NAME><ECU-MEMS><ECU-MEM/></ECU-MEMS><DATABLOCKS><DATABLOCK/></DATABLOCKS><FLASHDATAS><FLASHDATA/></FLASHDATAS></FLASH></ODX>"#,
        )
        .unwrap();
        assert_eq!(odx.flash_id, "FL_TEST");
        assert_eq!(odx.ecu_mems, 1);
        assert_eq!(odx.datablocks, 1);
        assert_eq!(odx.flashdatas, 1);
        assert!(parse_vag_flash_odx("bad.odx", "<ODX></ODX>").is_err());

        let repo_dir = tmp.join("obdb").join("Fixture-Repo").join("signalsets").join("v3");
        std::fs::create_dir_all(&repo_dir).unwrap();
        std::fs::write(
            repo_dir.join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","fmt":{"len":16,"div":4}}]}]}"#,
        )
        .unwrap();
        let obdb = load_vag_obdb_index(&tmp.to_string_lossy()).unwrap();
        assert_eq!(obdb.len(), 1);
        assert_eq!(obdb[0].repo, "Fixture-Repo");
        assert_eq!(obdb[0].commands, 1);
        assert_eq!(obdb[0].signals, 1);

        // Real-data smoke (optional; early return when data/vag is absent).
        for base in ["data", "../../data"] {
            let vag_dir = Path::new(base).join("vag");
            if !vag_dir.is_dir() {
                continue;
            }
            let d = vag_dir.to_string_lossy().to_string();
            let ross = load_ross_tech(&d).unwrap();
            assert_eq!(ross.fault_codes.len(), 1096);
            assert_eq!(ross.procedures.len(), 785);
            assert_eq!(ross.fault_codes[0].code, "00003");
            assert!(!ross.search_fault_codes("Control Module", 0).is_empty());
            assert!(!ross.search_procedures("CFWA", 0).is_empty());
            let community = load_community_coding(&d).unwrap();
            assert_eq!(community.files, 4);
            assert_eq!(community.guides, 7);
            assert_eq!(community.posts, 62);
            assert_eq!(community.entries.len(), 69);
            assert!(!community.search("MQB", 0).is_empty());
            let flash = load_vag_flash(&d).unwrap();
            assert_eq!(flash.box_codes.len(), 435);
            assert_eq!(flash.dtcs.len(), 657);
            assert_eq!(flash.params22.len(), 53);
            assert_eq!(flash.valid_param_addresses(), 48);
            assert_eq!(flash.params3e_files, 6);
            assert_eq!(flash.odx.len(), 2);
            assert_eq!(flash.box_codes[0].engine_name, "SIMOS10.10");
            assert_eq!(flash.dtcs[0].pcode, "P060600");
            let airflow = flash.params22.iter().find(|p| p.name == "Airflow").unwrap();
            assert_eq!(airflow.address, Some(0x2032));
            assert!(flash.odx.iter().any(|o| o.flash_id == "FL_TEST0002"));
            assert!(flash.odx.iter().any(|o| o.ecu_mems > 0 && o.datablocks > 0));
            let obdb = load_vag_obdb_index(&d).unwrap();
            assert_eq!(obdb.len(), 90);
            assert_eq!(obdb.iter().map(|r| r.commands).sum::<usize>(), 52218);
            assert_eq!(obdb.iter().map(|r| r.signals).sum::<usize>(), 58373);
            assert!(obdb.iter().any(|r| r.repo == "Volkswagen-Golf" && r.commands > 0));
            eprintln!(
                "vag local smoke: ross codes={} procedures={}; community files={} guides={} posts={}; flash box={} dtcs={} params22={} valid={} odx={}; obdb repos={} commands={} signals={}",
                ross.fault_codes.len(),
                ross.procedures.len(),
                community.files,
                community.guides,
                community.posts,
                flash.box_codes.len(),
                flash.dtcs.len(),
                flash.params22.len(),
                flash.valid_param_addresses(),
                flash.odx.len(),
                obdb.len(),
                obdb.iter().map(|r| r.commands).sum::<usize>(),
                obdb.iter().map(|r| r.signals).sum::<usize>()
            );
            break;
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
