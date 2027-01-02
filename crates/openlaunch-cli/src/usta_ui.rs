//! OpenLaunch Usta: Turkish sanayi (auto-shop) UI backend.
//!
//! Serves the embedded multi-file dark garage tablet UI (`/usta`, `/usta/*`)
//! and a small token/Host/Origin-guarded JSON API (`/api/usta/*`). Every
//! vehicle operation delegates to the normal CLI command runner so the
//! existing [`SafetyMode`] gates (`RealReadOnly` default, `0x10 0x02` blocked,
//! DTC clear backup, `write-did` backup guard, routine `RealWrite` gate)
//! remain the single source of truth. The unified SQLite database is only
//! ever opened with [`UnifiedDb::open_read_only`]; nothing in this module can
//! write to it. Reports/backups/recordings are written under the configured
//! `report_dir` / `backup_dir` (gitignored runtime folders); learned sniff
//! overlays go to `/tmp/opencode`.

use crate::{
    authorize_http_api, data_dir_for_parsed, http_header_values, http_json_error,
    is_safe_html_report_name, run, unified_db_path, Parsed,
};
use openlaunch_core::brands::{by_id, BrandProfile};
use openlaunch_core::clear_backup::{self, sha256_hex, DtcClearBackup, DtcClearEntry};
use openlaunch_core::dtc;
use openlaunch_core::functions::{self, FunctionAction};
use openlaunch_core::json::{self, Json};
use openlaunch_core::transport::SafetyMode;
use openlaunch_core::unified_db::UnifiedDb;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const USTA_INDEX: &str = include_str!("../assets/usta/index.html");
const USTA_CSS: &str = include_str!("../assets/usta/usta.css");
const USTA_CORE_JS: &str = include_str!("../assets/usta/core.js");
const USTA_CHARTS_JS: &str = include_str!("../assets/usta/charts.js");
const USTA_APP_JS: &str = include_str!("../assets/usta/app.js");

const DEFAULT_PRESET: &str = "fiat-egea";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

// ---------------------------------------------------------------------------
// JSON construction helpers
// ---------------------------------------------------------------------------

fn s(value: &str) -> Json {
    Json::String(value.to_string())
}

fn n(value: f64) -> Json {
    Json::Number(value)
}

fn b(value: bool) -> Json {
    Json::Bool(value)
}

fn obj(entries: Vec<(&str, Json)>) -> Json {
    Json::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn jstr(value: Option<&Json>) -> String {
    value.and_then(Json::as_str).unwrap_or("").to_string()
}

fn jbool(value: Option<&Json>) -> bool {
    matches!(value, Some(Json::Bool(true)))
}

fn jnum(value: Option<&Json>) -> Option<f64> {
    value.and_then(Json::as_f64).filter(|v| v.is_finite())
}

fn ok_json(fields: Vec<(&str, Json)>) -> (u16, String) {
    let mut entries = vec![("ok".to_string(), Json::Bool(true))];
    entries.extend(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value)),
    );
    (200, json::stringify(&Json::Object(entries)))
}

fn err_json(status: u16, message: &str) -> (u16, String) {
    http_json_error(status, message)
}

fn err_extra(status: u16, message: &str, extra: Vec<(&str, Json)>) -> (u16, String) {
    let mut entries = vec![
        ("ok".to_string(), Json::Bool(false)),
        ("error".to_string(), Json::String(message.to_string())),
    ];
    entries.extend(
        extra
            .into_iter()
            .map(|(key, value)| (key.to_string(), value)),
    );
    (status, json::stringify(&Json::Object(entries)))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fmt_num(value: f64) -> String {
    if !value.is_finite() {
        return "-".to_string();
    }
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else if (value * 10.0).fract().abs() < 0.000_001 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

fn mode_label_tr(mode: SafetyMode) -> &'static str {
    match mode {
        SafetyMode::Simulation => "Simülasyon",
        SafetyMode::RealReadOnly => "Salt Okunur",
        SafetyMode::RealClearDtc => "Arıza Silme",
        SafetyMode::RealWrite => "Servis Yazma",
    }
}

fn mode_detail_tr(mode: SafetyMode) -> &'static str {
    match mode {
        SafetyMode::Simulation => "Araç bağlı değil — yerleşik simülatör ile güvenli demo",
        SafetyMode::RealReadOnly => "Gerçek araç: yalnızca okuma servisleri (0x10 0x02 programlama bloğu kapalı)",
        SafetyMode::RealClearDtc => "Gerçek araç: yalnızca yedekli DTC silme (yazma kapalı)",
        SafetyMode::RealWrite => "Gerçek araç: yedek korumalı yazma/rutin (ön kontrol zorunlu)",
    }
}

// ---------------------------------------------------------------------------
// Static embedded assets + content types
// ---------------------------------------------------------------------------

pub(crate) fn static_content_type(path: &str) -> Option<&'static str> {
    match path.split('?').next().unwrap_or(path) {
        "/usta" | "/usta/" | "/usta/index.html" | "/api/usta/report/file" => {
            Some("text/html; charset=utf-8")
        }
        "/usta/usta.css" => Some("text/css; charset=utf-8"),
        "/usta/charts.js" | "/usta/core.js" | "/usta/app.js" => {
            Some("application/javascript; charset=utf-8")
        }
        _ => None,
    }
}

fn render_index(base: &Parsed) -> String {
    let token = base.web_token.as_deref().unwrap_or("");
    USTA_INDEX
        .replace("__OPENLAUNCH_TOKEN__", token)
        .replace("__OPENLAUNCH_MODE__", base.mode.as_str())
        .replace("__OPENLAUNCH_MODE_LABEL__", mode_label_tr(base.mode))
        .replace("__USTA_VERSION__", env!("CARGO_PKG_VERSION"))
}

pub(crate) fn handle_static(path: &str, base: &Parsed) -> Option<(u16, String)> {
    match path {
        "/usta" | "/usta/" | "/usta/index.html" => Some((200, render_index(base))),
        "/usta/usta.css" => Some((200, USTA_CSS.to_string())),
        "/usta/charts.js" => Some((200, USTA_CHARTS_JS.to_string())),
        "/usta/core.js" => Some((200, USTA_CORE_JS.to_string())),
        "/usta/app.js" => Some((200, USTA_APP_JS.to_string())),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Query / body parsing helpers
// ---------------------------------------------------------------------------

fn query_map(query: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        out.push((crate::url_decode_query(key), crate::url_decode_query(value)));
    }
    out
}

fn qget<'a>(query: &'a [(String, String)], key: &str) -> Option<&'a str> {
    query
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn optional_string_field<'a>(
    value: &'a Json,
    key: &str,
) -> Result<Option<&'a str>, (u16, String)> {
    match value.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(text)) => Ok(Some(text.as_str())),
        Some(_) => Err(err_json(400, &format!("{key} must be a string"))),
    }
}

fn parse_post_body(head: &str, body: &str, base: &Parsed) -> Result<Json, (u16, String)> {
    if base.web_token.is_some() {
        let content_types = http_header_values(head, "Content-Type");
        if content_types.len() != 1
            || !content_types[0]
                .to_ascii_lowercase()
                .contains("application/json")
        {
            return Err(err_json(415, "Content-Type must be application/json"));
        }
    }
    let value = json::parse(body)
        .map_err(|e| err_json(400, &format!("invalid JSON body: {e}")))?;
    if value.as_object().is_none() {
        return Err(err_json(400, "JSON body must be an object"));
    }
    check_mode_escalation(&value, base)?;
    Ok(value)
}

/// Request bodies can never change the launch-time safety tier. A matching
/// mode name is accepted for symmetry with `/api/run`; anything else is 400.
fn check_mode_escalation(value: &Json, base: &Parsed) -> Result<(), (u16, String)> {
    let Some(mode_value) = value.get("mode") else {
        return Ok(());
    };
    let Some(mode_str) = mode_value.as_str() else {
        return Err(err_json(400, "mode must be a string"));
    };
    let requested = match mode_str {
        "sim" => SafetyMode::Simulation,
        "real" => SafetyMode::RealReadOnly,
        "real-clear-dtc" | "real_clear_dtc" | "allow-clear-dtc" => {
            SafetyMode::RealClearDtc
        }
        "real-write" | "real_write" | "allow-write" => SafetyMode::RealWrite,
        other => {
            return Err(err_json(
                400,
                &format!("unknown mode '{other}'"),
            ))
        }
    };
    if requested != base.mode {
        return Err(err_json(
            400,
            &format!(
                "mode '{mode_str}' is not allowed: server launched in '{}'; restart the web server with launch flags (--mode real, --allow-clear-dtc, --allow-write) to change tier",
                base.mode.as_str()
            ),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Curated Turkish brands + demo presets
// ---------------------------------------------------------------------------

struct BrandMeta {
    id: &'static str,
    name_tr: &'static str,
    profile_id: &'static str,
    models: &'static [&'static str],
    popular: bool,
}

static BRAND_META: &[BrandMeta] = &[
    BrandMeta { id: "fiat", name_tr: "Fiat", profile_id: "fiat", models: &["Egea", "Linea", "Doblo", "Tipo", "Egea Cross", "500", "Panda", "Ducato"], popular: true },
    BrandMeta { id: "renault", name_tr: "Renault", profile_id: "renault", models: &["Clio", "Megane", "Symbol", "Talisman", "Captur", "Kangoo", "Trafic", "Master"], popular: true },
    BrandMeta { id: "volkswagen", name_tr: "Volkswagen", profile_id: "vag", models: &["Passat", "Golf", "Polo", "Jetta", "Tiguan", "Transporter", "Caddy", "Amarok"], popular: true },
    BrandMeta { id: "ford", name_tr: "Ford", profile_id: "ford", models: &["Focus", "Fiesta", "Kuga", "Transit", "Transit Custom", "Courier", "Mondeo", "Puma"], popular: true },
    BrandMeta { id: "opel", name_tr: "Opel", profile_id: "opel", models: &["Astra", "Corsa", "Insignia", "Mokka", "Crossland", "Combo", "Vivaro"], popular: true },
    BrandMeta { id: "hyundai", name_tr: "Hyundai", profile_id: "hyundai", models: &["i20", "Tucson", "Elantra", "i10", "Kona", "Santa Fe", "Accent Blue", "Bayon"], popular: true },
    BrandMeta { id: "toyota", name_tr: "Toyota", profile_id: "toyota", models: &["Corolla", "Yaris", "RAV4", "Hilux", "C-HR", "Proace", "Auris", "Land Cruiser"], popular: true },
    BrandMeta { id: "dacia", name_tr: "Dacia", profile_id: "renault", models: &["Duster", "Sandero", "Logan", "Jogger", "Lodgy", "Spring"], popular: true },
    BrandMeta { id: "peugeot", name_tr: "Peugeot", profile_id: "opel", models: &["208", "301", "308", "3008", "2008", "Partner", "Rifter", "508"], popular: true },
    BrandMeta { id: "citroen", name_tr: "Citroën", profile_id: "opel", models: &["C3", "C4", "Berlingo", "C-Elysee", "C5 Aircross", "Jumpy"], popular: true },
    BrandMeta { id: "honda", name_tr: "Honda", profile_id: "toyota", models: &["Civic", "CR-V", "HR-V", "City", "Jazz"], popular: true },
    BrandMeta { id: "nissan", name_tr: "Nissan", profile_id: "renault", models: &["Qashqai", "Juke", "Micra", "X-Trail", "Navara"], popular: true },
    BrandMeta { id: "kia", name_tr: "Kia", profile_id: "hyundai", models: &["Ceed", "Sportage", "Rio", "Stonic", "Cerato", "EV6"], popular: true },
    BrandMeta { id: "bmw", name_tr: "BMW", profile_id: "bmw", models: &["3 Serisi", "5 Serisi", "1 Serisi", "X1", "X3", "X5", "320i"], popular: true },
    BrandMeta { id: "mercedes", name_tr: "Mercedes-Benz", profile_id: "mercedes", models: &["C-Serisi", "E-Serisi", "A-Serisi", "Sprinter", "Vito", "GLC"], popular: true },
    BrandMeta { id: "audi", name_tr: "Audi", profile_id: "vag", models: &["A3", "A4", "A6", "Q2", "Q3", "Q5"], popular: true },
    BrandMeta { id: "skoda", name_tr: "Škoda", profile_id: "vag", models: &["Octavia", "Superb", "Fabia", "Kodiaq", "Karoq"], popular: true },
    BrandMeta { id: "seat", name_tr: "SEAT", profile_id: "vag", models: &["Leon", "Ibiza", "Arona", "Ateca"], popular: true },
    BrandMeta { id: "alfaromeo", name_tr: "Alfa Romeo", profile_id: "fiat", models: &["Giulietta", "Giulia", "Stelvio", "Tonale"], popular: true },
    BrandMeta { id: "jeep", name_tr: "Jeep", profile_id: "fiat", models: &["Renegade", "Compass", "Cherokee", "Wrangler"], popular: true },
    BrandMeta { id: "volvo", name_tr: "Volvo", profile_id: "bmw", models: &["XC40", "XC60", "S60", "S90"], popular: false },
    BrandMeta { id: "mitsubishi", name_tr: "Mitsubishi", profile_id: "toyota", models: &["Lancer", "ASX", "Outlander", "Eclipse Cross", "L200"], popular: false },
    BrandMeta { id: "suzuki", name_tr: "Suzuki", profile_id: "toyota", models: &["Vitara", "Swift", "S-Cross", "Jimny"], popular: false },
    BrandMeta { id: "mazda", name_tr: "Mazda", profile_id: "toyota", models: &["Mazda3", "CX-5", "Mazda2", "CX-30"], popular: false },
    BrandMeta { id: "chevrolet", name_tr: "Chevrolet", profile_id: "opel", models: &["Aveo", "Cruze", "Spark", "Captiva"], popular: false },
    BrandMeta { id: "lancia", name_tr: "Lancia", profile_id: "fiat", models: &["Ypsilon"], popular: false },
    BrandMeta { id: "tesla", name_tr: "Tesla", profile_id: "bmw", models: &["Model Y", "Model 3", "Model S", "Model X"], popular: false },
    BrandMeta { id: "byd", name_tr: "BYD", profile_id: "toyota", models: &["Atto 3", "Seal", "Dolphin", "Han"], popular: false },
    BrandMeta { id: "mg", name_tr: "MG", profile_id: "toyota", models: &["ZS", "HS", "MG4", "Marvel R"], popular: false },
    BrandMeta { id: "chery", name_tr: "Chery", profile_id: "toyota", models: &["Tiggo 7 Pro", "Tiggo 8 Pro", "Omoda 5"], popular: false },
    BrandMeta { id: "jaecoo", name_tr: "Jaecoo", profile_id: "toyota", models: &["J7"], popular: false },
    BrandMeta { id: "cupra", name_tr: "Cupra", profile_id: "vag", models: &["Leon", "Formentor", "Born", "Ateca"], popular: false },
    BrandMeta { id: "porsche", name_tr: "Porsche", profile_id: "vag", models: &["Macan", "Cayenne", "Taycan", "911"], popular: false },
    BrandMeta { id: "mini", name_tr: "MINI", profile_id: "bmw", models: &["Cooper", "Countryman", "Clubman"], popular: false },
    BrandMeta { id: "landrover", name_tr: "Land Rover", profile_id: "bmw", models: &["Discovery", "Defender", "Range Rover Evoque", "Freelander"], popular: false },
    BrandMeta { id: "jaguar", name_tr: "Jaguar", profile_id: "bmw", models: &["XE", "XF", "F-Pace", "E-Pace"], popular: false },
    BrandMeta { id: "subaru", name_tr: "Subaru", profile_id: "toyota", models: &["XV", "Forester", "Outback", "Impreza"], popular: false },
    BrandMeta { id: "ssangyong", name_tr: "SsangYong / KGM", profile_id: "hyundai", models: &["Tivoli", "Korando", "Musso", "Rexton"], popular: false },
    BrandMeta { id: "lada", name_tr: "Lada", profile_id: "renault", models: &["Niva", "Vesta", "Granta", "Largus"], popular: false },
    BrandMeta { id: "togg", name_tr: "Togg", profile_id: "renault", models: &["T10X", "T10F"], popular: false },
];

struct DemoPreset {
    id: &'static str,
    brand: &'static str,
    title_tr: &'static str,
    subtitle_tr: &'static str,
    model: &'static str,
    year: u16,
    fuel_tr: &'static str,
}

static DEMO_PRESETS: &[DemoPreset] = &[
    DemoPreset { id: "fiat-egea", brand: "fiat", title_tr: "Fiat Egea", subtitle_tr: "1.3 MultiJet Dizel • 2019", model: "Egea", year: 2019, fuel_tr: "Dizel" },
    DemoPreset { id: "renault-clio", brand: "renault", title_tr: "Renault Clio", subtitle_tr: "1.5 dCi Joy • 2018", model: "Clio", year: 2018, fuel_tr: "Dizel" },
    DemoPreset { id: "renault-megane", brand: "renault", title_tr: "Renault Megane", subtitle_tr: "1.5 dCi Icon • 2019", model: "Megane", year: 2019, fuel_tr: "Dizel" },
    DemoPreset { id: "vw-passat", brand: "volkswagen", title_tr: "VW Passat", subtitle_tr: "1.6 TDI Comfortline • 2018", model: "Passat", year: 2018, fuel_tr: "Dizel" },
    DemoPreset { id: "vw-golf", brand: "volkswagen", title_tr: "VW Golf", subtitle_tr: "1.6 TDI Comfortline • 2019", model: "Golf", year: 2019, fuel_tr: "Dizel" },
    DemoPreset { id: "ford-focus", brand: "ford", title_tr: "Ford Focus", subtitle_tr: "1.5 TDCi Trend • 2018", model: "Focus", year: 2018, fuel_tr: "Dizel" },
    DemoPreset { id: "ford-transit", brand: "ford", title_tr: "Ford Transit", subtitle_tr: "2.2 TDCi 350L • 2017", model: "Transit", year: 2017, fuel_tr: "Dizel" },
    DemoPreset { id: "opel-astra", brand: "opel", title_tr: "Opel Astra", subtitle_tr: "1.6 CDTI Enjoy • 2017", model: "Astra", year: 2017, fuel_tr: "Dizel" },
    DemoPreset { id: "opel-corsa", brand: "opel", title_tr: "Opel Corsa", subtitle_tr: "1.3 CDTI Essentia • 2018", model: "Corsa", year: 2018, fuel_tr: "Dizel" },
    DemoPreset { id: "hyundai-i20", brand: "hyundai", title_tr: "Hyundai i20", subtitle_tr: "1.4 MPI Jump • 2019", model: "i20", year: 2019, fuel_tr: "Benzin" },
    DemoPreset { id: "hyundai-tucson", brand: "hyundai", title_tr: "Hyundai Tucson", subtitle_tr: "1.6 CRDi Style • 2020", model: "Tucson", year: 2020, fuel_tr: "Dizel" },
];

fn find_brand(id: &str) -> Option<&'static BrandMeta> {
    let key = id.trim().to_ascii_lowercase();
    BRAND_META
        .iter()
        .find(|brand| brand.id == key || brand.name_tr.eq_ignore_ascii_case(id.trim()))
}

fn find_preset(id: &str) -> Option<&'static DemoPreset> {
    let key = id.trim().to_ascii_lowercase();
    DEMO_PRESETS.iter().find(|preset| preset.id == key)
}

#[derive(Clone)]
struct Selection {
    meta: &'static BrandMeta,
    profile: &'static BrandProfile,
    preset: Option<&'static DemoPreset>,
    title_tr: String,
    vin: String,
    year: u16,
    fuel_tr: &'static str,
}

impl Selection {
    fn brand_id(&self) -> &'static str {
        self.meta.id
    }

    fn brand_name_tr(&self) -> &'static str {
        self.meta.name_tr
    }

    fn profile_id(&self) -> &'static str {
        self.profile.id
    }

    fn model(&self) -> &'static str {
        self.preset.map(|p| p.model).unwrap_or("")
    }

    fn preset_id(&self) -> Option<&'static str> {
        self.preset.map(|p| p.id)
    }

    fn profile_mapped(&self) -> bool {
        self.profile.id != self.meta.id
    }
}

fn brand_selection(meta: &'static BrandMeta) -> Result<Selection, (u16, String)> {
    let profile = by_id(meta.profile_id).ok_or_else(|| {
        err_json(
            500,
            &format!("builtin brand profile '{}' missing", meta.profile_id),
        )
    })?;
    Ok(Selection {
        meta,
        profile,
        preset: None,
        title_tr: meta.name_tr.to_string(),
        vin: profile.vin.to_string(),
        year: 0,
        fuel_tr: "Aday",
    })
}

fn preset_selection(preset: &'static DemoPreset) -> Result<Selection, (u16, String)> {
    let meta = find_brand(preset.brand)
        .ok_or_else(|| err_json(500, "preset brand metadata missing"))?;
    let mut selection = brand_selection(meta)?;
    selection.preset = Some(preset);
    selection.title_tr = preset.title_tr.to_string();
    selection.year = preset.year;
    selection.fuel_tr = preset.fuel_tr;
    Ok(selection)
}

fn default_selection() -> Result<Selection, (u16, String)> {
    let preset = find_preset(DEFAULT_PRESET)
        .ok_or_else(|| err_json(500, "default preset missing"))?;
    preset_selection(preset)
}

fn selection_from_fields(
    preset_raw: Option<&str>,
    brand_raw: Option<&str>,
) -> Result<Selection, (u16, String)> {
    if let Some(preset_id) = preset_raw.map(str::trim).filter(|v| !v.is_empty()) {
        let preset = find_preset(preset_id)
            .ok_or_else(|| err_json(400, &format!("unknown preset '{preset_id}'")))?;
        return preset_selection(preset);
    }
    if let Some(brand_id) = brand_raw.map(str::trim).filter(|v| !v.is_empty()) {
        let meta = find_brand(brand_id)
            .ok_or_else(|| err_json(400, &format!("unknown brand '{brand_id}'")))?;
        return brand_selection(meta);
    }
    default_selection()
}

fn selection_from_body(value: &Json) -> Result<Selection, (u16, String)> {
    let preset = optional_string_field(value, "preset")?;
    let brand = optional_string_field(value, "brand")?;
    selection_from_fields(preset, brand)
}

fn selection_from_query(query: &[(String, String)]) -> Result<Selection, (u16, String)> {
    selection_from_fields(qget(query, "preset"), qget(query, "brand"))
}

// ---------------------------------------------------------------------------
// Service catalog Turkish metadata
// ---------------------------------------------------------------------------

struct ServiceTr {
    id: &'static str,
    title_tr: &'static str,
    subtitle_tr: &'static str,
    icon: &'static str,
    note_tr: &'static str,
    primary: bool,
    recommended_brands: &'static [&'static str],
}

const ALL_RECOMMENDED: &[&str] = &["*"];
const PROXI_RECOMMENDED: &[&str] = &["fiat", "alfaromeo", "jeep", "lancia", "opel"];

static SERVICE_TR: &[ServiceTr] = &[
    ServiceTr { id: "oil-reset", title_tr: "Yağ / Servis Sıfırlama", subtitle_tr: "Yağ ömrü ve bakım hatırlatıcısını sıfırla", icon: "🛢️", note_tr: "Yağ ve filtre değişimi tamamlandıktan sonra, kontak açık motor kapalıyken (KOEO) uygulayın.", primary: true, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "dpf-regen", title_tr: "DPF Rejenerasyon", subtitle_tr: "Partikül filtresi servis rejenerasyonunu başlat", icon: "💨", note_tr: "Açık alanda, düz zeminde, el freni çekili; egzoz çevresi boş, yakıt ve soğutma suyu yeterli olmalı.", primary: true, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "epb-retract", title_tr: "EPB Balata Modu", subtitle_tr: "Elektronik park freni kaliperlerini bakım moduna al", icon: "🛞", note_tr: "Düz zeminde, vites P/N, tekerlekler takozlu; balata değişimi öncesi kaliperleri geri çekin.", primary: true, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "battery-registration", title_tr: "Akü Tanıtma / BMS", subtitle_tr: "Yeni aküyü BMS / şarj sistemine tanıt", icon: "🔋", note_tr: "Akü değiştirildikten sonra kontak açık motor kapalıyken uygulayın.", primary: true, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "injector-coding", title_tr: "Enjektör Kodlama (IMA/IQA)", subtitle_tr: "Enjektör sınıf/trim kodlarını yaz ve öğrenilenleri sıfırla", icon: "💉", note_tr: "Silindirlere takılan enjektör kodlarını not edin; işlem sonrası motor çalıştırıp kontrol edin.", primary: true, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "throttle-relearn", title_tr: "Boğaz Kelebeği", subtitle_tr: "Gaz kelebeği adaptasyonunu yeniden öğren", icon: "🌀", note_tr: "Akü stabil, tüm tüketiciler kapalı; işlem sırasında gaz pedalına dokunmayın.", primary: true, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "steering-angle-calibration", title_tr: "Direksiyon Açı (SAS)", subtitle_tr: "Direksiyon açı sensörü sıfır noktasını kalibre et", icon: "🎯", note_tr: "Tekerlekler düz, düz zemin; gerekliyse motor rölantide.", primary: true, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "abs-brake-bleed", title_tr: "ABS Hava Alma", subtitle_tr: "ABS hidrolik pompa/valf hava alma dizisini çalıştır", icon: "🔧", note_tr: "Fren hidroliği haznesini dolu tutun; kaliperlerden talimatla hava alın.", primary: true, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "gearbox-adaptation", title_tr: "Şanzıman / Debriyaj", subtitle_tr: "Otomatik/DSG şanzıman öğrenilen değerlerini sıfırla", icon: "⚙️", note_tr: "Şanzıman çalışma sıcaklığında, vites P, motor rölantide.", primary: true, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "proxy-alignment", title_tr: "Fiat / Alfa / Jeep PROXI", subtitle_tr: "Gövde bilgisayarı ile modülleri hizala (PROXI)", icon: "🧩", note_tr: "Eklenen/sökülen modüller bağlı olmalı; akü voltajı stabil. FCA/Stellantis grubu içindir.", primary: true, recommended_brands: PROXI_RECOMMENDED },
    ServiceTr { id: "dpf-replacement-reset", title_tr: "DPF Değişim Sıfırlama", subtitle_tr: "DPF kül ve fark basıncı öğrenilenlerini sıfırla", icon: "🧹", note_tr: "Yalnızca yeni DPF takıldıktan sonra uygulayın; kullanılmış filtrada çalıştırmayın.", primary: false, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "epb-calibration", title_tr: "EPB Kalibrasyon", subtitle_tr: "Park freni kuvvet/yol kalibrasyonunu tamamla", icon: "🛠️", note_tr: "Balata/kaliper montajı tamamlandıktan ve EPB serbest bırakıldıktan sonra uygulayın.", primary: false, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "tpms-reset", title_tr: "TPMS Reset / Öğrenme", subtitle_tr: "Lastik basınç sensörlerini sıfırla/öğren", icon: "🛞", note_tr: "Lastikleri etiket basıncına şişirdikten sonra öğrenme işlemini başlatın.", primary: false, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "ac-calibration", title_tr: "Klima Aktüatör Kalibrasyonu", subtitle_tr: "HVAC flap/klape aktüatörlerini kalibre et", icon: "❄️", note_tr: "Kontak açık, motor kapalı; kalibrasyon sırasında klima kontrollerine dokunmayın.", primary: false, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "ckp-learn", title_tr: "Krank Pozisyon Öğrenme", subtitle_tr: "Krank/eksantrik korelasyonunu yeniden öğren", icon: "🔄", note_tr: "Triger/sensör işleminden sonra, motor çalışma sıcaklığında uygulayın.", primary: false, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "nox-reset", title_tr: "NOx / SCR Sıfırlama", subtitle_tr: "NOx sensör/SCR öğrenilen değerlerini sıfırla", icon: "🌫️", note_tr: "Dizel motor kapalı, kontak açık; yalnızca sensör/SCR işlemi bittikten sonra.", primary: false, recommended_brands: &["fiat", "ford", "volkswagen", "hyundai", "kia", "opel", "bmw", "mercedes"] },
    ServiceTr { id: "adblue-reset", title_tr: "AdBlue / DEF Sıfırlama", subtitle_tr: "DEF seviye/kalite adaptasyonunu sıfırla", icon: "💧", note_tr: "Öğrenilenleri sıfırlamadan önce DEF seviyesini bilinen bir seviyeye getirin.", primary: false, recommended_brands: &["fiat", "ford", "volkswagen", "hyundai", "kia", "opel", "bmw", "mercedes"] },
    ServiceTr { id: "fuel-filter-reset", title_tr: "Yakıt Filtresi Sıfırlama", subtitle_tr: "Yakıt filtresi/sudan yakıt uyarısını sıfırla", icon: "⛽", note_tr: "Yakıt filtresi değişimi veya su tahliyesinden sonra uygulayın.", primary: false, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "air-suspension-calibration", title_tr: "Hava Süspansiyon Kalibrasyonu", subtitle_tr: "Yükseklik sensörlerini kalibre et", icon: "🎚️", note_tr: "Araç düz zeminde, yüksüz ve normal sürüş yüksekliğinde olmalı.", primary: false, recommended_brands: &["volkswagen", "bmw", "mercedes"] },
    ServiceTr { id: "window-normalization", title_tr: "Cam Otomatiği Normalizasyonu", subtitle_tr: "Cam üst/alt limitlerini yeniden öğren", icon: "🪟", note_tr: "Tüm kapılar kapalı; hareket sırasında elleri camdan uzak tutun.", primary: false, recommended_brands: ALL_RECOMMENDED },
    ServiceTr { id: "bsi-reset", title_tr: "BSI Reset (Renault)", subtitle_tr: "Gövde kontrol ünitesini (UCH/BSI) yeniden başlat", icon: "🔁", note_tr: "İşlem öncesi kontak kapalı olmalı; iç aydınlatma yeniden başlarken açık kalabilir.", primary: false, recommended_brands: &["renault", "dacia"] },
];

fn service_tr(id: &str) -> Option<&'static ServiceTr> {
    SERVICE_TR.iter().find(|entry| entry.id == id)
}

fn service_cards_json(primary: bool) -> Json {
    let cards: Vec<Json> = SERVICE_TR
        .iter()
        .filter(|entry| entry.primary == primary)
        .map(|entry| {
            let f = functions::by_id(entry.id);
            obj(vec![
                ("id", s(entry.id)),
                ("title_tr", s(entry.title_tr)),
                ("subtitle_tr", s(entry.subtitle_tr)),
                ("icon", s(entry.icon)),
                ("note_tr", s(entry.note_tr)),
                (
                    "routine_id",
                    f.map(|func| s(&format!("0x{:04X}", func.routine_id)))
                        .unwrap_or(Json::Null),
                ),
                (
                    "requires_security",
                    b(f.map(|func| func.requires_security).unwrap_or(true)),
                ),
                (
                    "preflight_steps_tr",
                    Json::Array(vec![
                        s("Kontak Açık (KOEO)"),
                        s("Motor Kapalı"),
                        s("Akü Voltajı ≥ 11.8 V"),
                        s("Kablo Rengi Uygun"),
                        s("vehicle_verified:false aday uyarısı onayı"),
                    ]),
                ),
                (
                    "recommended_brands",
                    Json::Array(entry.recommended_brands.iter().map(|v| s(v)).collect()),
                ),
            ])
        })
        .collect();
    Json::Array(cards)
}

// ---------------------------------------------------------------------------
// Linux port discovery, adapter info, MES A1-A6 cable warning
// ---------------------------------------------------------------------------

fn read_dir_paths(dir: &str, prefix: Option<&str>, full_path: bool) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(prefix) = prefix {
            if !name.starts_with(prefix) {
                continue;
            }
        }
        if full_path {
            out.push(format!("{dir}/{name}"));
        } else {
            out.push(name);
        }
    }
    out.sort();
    out
}

fn discover_ports_json() -> Json {
    let serial_by_id = read_dir_paths("/dev/serial/by-id", None, true);
    let tty_usb = read_dir_paths("/dev", Some("ttyUSB"), true);
    let tty_acm = read_dir_paths("/dev", Some("ttyACM"), true);
    let net_names = read_dir_paths("/sys/class/net", None, false);
    let vcan: Vec<String> = net_names
        .iter()
        .filter(|name| name.starts_with("vcan"))
        .cloned()
        .collect();
    let can: Vec<String> = net_names
        .iter()
        .filter(|name| name.starts_with("can"))
        .cloned()
        .collect();
    let total =
        serial_by_id.len() + tty_usb.len() + tty_acm.len() + can.len() + vcan.len();
    let mut all_paths: Vec<String> = Vec::new();
    all_paths.extend(serial_by_id.iter().cloned());
    all_paths.extend(tty_usb.iter().cloned());
    all_paths.extend(tty_acm.iter().cloned());
    all_paths.extend(can.iter().cloned());
    all_paths.extend(vcan.iter().cloned());
    let platform = if cfg!(target_os = "linux") {
        "linux"
    } else {
        std::env::consts::OS
    };
    let note_tr = if total == 0 {
        "Linux otomatik keşfi: /dev/serial/by-id, /dev/ttyUSB*, /dev/ttyACM*, can*/vcan* bulunamadı — yerleşik simülatör hazır.".to_string()
    } else {
        format!("{total} seri/CAN adaptör yolu otomatik algılandı.")
    };
    obj(vec![
        ("platform", s(platform)),
        (
            "serial_by_id",
            Json::Array(serial_by_id.iter().map(|v| s(v)).collect()),
        ),
        ("tty_usb", Json::Array(tty_usb.iter().map(|v| s(v)).collect())),
        ("tty_acm", Json::Array(tty_acm.iter().map(|v| s(v)).collect())),
        ("can", Json::Array(can.iter().map(|v| s(v)).collect())),
        ("vcan", Json::Array(vcan.iter().map(|v| s(v)).collect())),
        ("all_paths", Json::Array(all_paths.iter().map(|v| s(v)).collect())),
        ("total", n(total as f64)),
        ("note_tr", s(&note_tr)),
    ])
}

fn adapter_info(base: &Parsed) -> (String, String, bool, String) {
    if let Some(addr) = &base.elm {
        return (
            format!("ELM327/STN: {addr}"),
            "Seri/USB ELM327-STM adaptörü seçili".to_string(),
            true,
            "elm".to_string(),
        );
    }
    if let Some(iface) = &base.can {
        return (
            format!("SocketCAN: {iface}"),
            "Linux SocketCAN arayüzü seçili".to_string(),
            true,
            "can".to_string(),
        );
    }
    if let Some(port) = &base.slcan {
        return (
            format!("SLCAN: {port}"),
            "Lawicel/SLCAN seri CAN adaptörü seçili".to_string(),
            true,
            "slcan".to_string(),
        );
    }
    if let Some(addr) = &base.doip {
        return (
            format!("DoIP: {addr}"),
            "ISO 13400 DoIP TCP taşıması seçili".to_string(),
            true,
            "doip".to_string(),
        );
    }
    if let Some(addr) = &base.enet {
        return (
            format!("BMW ENET: {addr}"),
            "BMW HSFZ ENET taşıması seçili".to_string(),
            true,
            "enet".to_string(),
        );
    }
    if let Some(dll) = &base.j2534 {
        return (
            format!("J2534: {dll}"),
            "SAE J2534 Pass-Thru DLL seçili".to_string(),
            true,
            "j2534".to_string(),
        );
    }
    if let Some(port) = &base.kline {
        return (
            format!("K-Line: {port}"),
            "K-Line seri adaptörü seçili".to_string(),
            true,
            "kline".to_string(),
        );
    }
    if base.mode == SafetyMode::Simulation {
        (
            "Yerleşik Simülatör".to_string(),
            "Araç bağlı değil — tüm ekranlar simülasyon verisiyle çalışır".to_string(),
            false,
            "sim".to_string(),
        )
    } else {
        (
            "Adaptör seçilmedi".to_string(),
            "Gerçek mod: --elm/--can/--slcan adaptörü seçilmedi; komutlar yerleşik simülatör yedeğiyle çalışır"
                .to_string(),
            false,
            "none".to_string(),
        )
    }
}

fn adapter_json(base: &Parsed) -> Json {
    let (label, detail, connected, active) = adapter_info(base);
    obj(vec![
        ("active", s(&active)),
        ("label_tr", s(&label)),
        ("detail_tr", s(&detail)),
        ("connected", b(connected)),
    ])
}

fn mes_json() -> Json {
    let cables = vec![
        obj(vec![
            ("code", s("A1")),
            ("color", s("Yeşil")),
            ("color_hex", s("#22c55e")),
            ("modules_tr", s("K-Line ABS / EPS / Xenon")),
            ("note_tr", s("ABS, direksiyon (EPS), xenon ve bazı motor/klima/otomatik şanzıman hatları")),
        ]),
        obj(vec![
            ("code", s("A2")),
            ("color", s("Kırmızı")),
            ("color_hex", s("#ef4444")),
            ("modules_tr", s("Eski K-Line Airbag")),
            ("note_tr", s("Legacy K-Line hava yastığı hattı (Autoliv/Breed/Siemens/TRW)")),
        ]),
        obj(vec![
            ("code", s("A3")),
            ("color", s("Sarı")),
            ("color_hex", s("#facc15")),
            ("modules_tr", s("B-CAN 50 kbit/s gövde / gösterge / PROXI")),
            ("note_tr", s("FCA B-CAN gövde, gösterge, klima, radyo ve PROXI hattı")),
        ]),
        obj(vec![
            ("code", s("A4")),
            ("color", s("Mor")),
            ("color_hex", s("#a855f7")),
            ("modules_tr", s("Alfa 159/Brera/Delta TPMS, Lancia Thesis EPB")),
            ("note_tr", s("Alfa 159/Brera/Delta TPMS, Lancia Thesis EPB/CDC hatları")),
        ]),
        obj(vec![
            ("code", s("A5")),
            ("color", s("Mavi")),
            ("color_hex", s("#3b82f6")),
            ("modules_tr", s("İkincil MS/BH-CAN")),
            ("note_tr", s("Giulia, Stelvio, 500X, Renegade, Tipo/Egea, Ducato MCA")),
        ]),
        obj(vec![
            ("code", s("A6")),
            ("color", s("Gri")),
            ("color_hex", s("#9ca3af")),
            ("modules_tr", s("İkincil HS-CAN C2-CAN")),
            ("note_tr", s("Giulia, Stelvio, 500X, Renegade, Ducato 290MCA ABS, Tonale")),
        ]),
    ];
    obj(vec![
        ("title_tr", s("MES A1-A6 Kablo Rengi Uyarısı")),
        (
            "summary_tr",
            s("MultiECUScan 6'lı renkli kablo seti: A1 Yeşil ABS/EPS, A2 Kırmızı Airbag, A3 Sarı B-CAN gövde/gösterge, A4 Mor TPMS/EPB, A5 Mavi ikincil MS/BH-CAN, A6 Gri ikincil HS-CAN. Modüle göre yanlış kablo zarar verebilir."),
        ),
        (
            "warning_tr",
            s("2018+ FCA/Stellantis araçlarda 12+8 SGW adaptörü ayrıca gerekir; renkli kablo SGW'yi atlatmaz. PSA/Opel platform ikizleri (Corsa F, Astra L, Mokka B, Combo E, Doblo K9) bu renk düzenini kullanmaz."),
        ),
        ("cables", Json::Array(cables)),
    ])
}

// ---------------------------------------------------------------------------
// DB + command helpers
// ---------------------------------------------------------------------------

fn open_db_opt(base: &Parsed) -> Option<UnifiedDb> {
    let path = unified_db_path(base)?;
    if !path.is_file() {
        return None;
    }
    UnifiedDb::open_read_only(&path).ok()
}

fn run_parsed_json(mut parsed: Parsed) -> Result<Json, String> {
    parsed.html = None;
    parsed.from_db = false;
    let out = run(&parsed).map_err(|e| e.to_string())?;
    json::parse(&out).map_err(|e| format!("komut çıktısı JSON değil: {e}"))
}

fn run_command_json(
    base: &Parsed,
    args: Vec<String>,
    skip_db_summary: bool,
) -> Result<Json, String> {
    let mut parsed = base.clone();
    parsed.args = args;
    if skip_db_summary {
        parsed.unified_db = Some("/nonexistent/openlaunch-usta-skip.sqlite".to_string());
    }
    run_parsed_json(parsed)
}

fn health_json(base: &Parsed, profile_id: &str) -> Result<Json, String> {
    // `health` would otherwise open the unified DB for its optional summary;
    // Usta enriches DTCs from the DB itself, so skip that duplicate open.
    run_command_json(
        base,
        vec!["health".to_string(), profile_id.to_string()],
        true,
    )
}

fn stale_warning_for_job(db: &UnifiedDb, base: &Parsed) -> Json {
    let data_dir = data_dir_for_parsed(base);
    let warning = db
        .check_data_freshness(&data_dir)
        .ok()
        .and_then(|fresh| {
            if fresh.stale {
                fresh
                    .warning
                    .or_else(|| Some("new or modified data folders detected; run data-sync".to_string()))
            } else {
                None
            }
        });
    warning.map(Json::String).unwrap_or(Json::Null)
}

// ---------------------------------------------------------------------------
// OBD PID Turkish labels
// ---------------------------------------------------------------------------

fn pid_tr_info(pid: u8) -> Option<(&'static str, &'static str, &'static str)> {
    match pid {
        0x04 => Some(("load", "Motor Yükü", "%")),
        0x05 => Some(("coolant", "Soğutma Suyu Sıcaklığı", "°C")),
        0x0A => Some(("fuel_pressure", "Yakıt Basıncı", "kPa")),
        0x0B => Some(("map", "Emme Manifoldu Basıncı", "kPa")),
        0x0C => Some(("rpm", "Motor Devri", "dev/dk")),
        0x0D => Some(("speed", "Araç Hızı", "km/sa")),
        0x0F => Some(("intake", "Emme Hava Sıcaklığı", "°C")),
        0x10 => Some(("maf", "MAF Hava Debisi", "g/s")),
        0x11 => Some(("throttle", "Gaz Kelebeği", "%")),
        0x2F => Some(("fuel_level", "Yakıt Seviyesi", "%")),
        0x42 => Some(("voltage", "Akü Voltajı", "V")),
        _ => None,
    }
}

fn parse_pid_hex(raw: &str) -> Option<u8> {
    let trimmed = raw.trim();
    let digits = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if digits.is_empty() || digits.len() > 2 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u8::from_str_radix(digits, 16).ok()
}

fn telemetry_from_readings(readings: &[Json]) -> Json {
    let mut voltage = 12.6_f64;
    let mut rpm = 0.0_f64;
    let mut coolant = 20.0_f64;
    for reading in readings {
        let key = jstr(reading.get("key"));
        let value = jnum(reading.get("value"));
        match (key.as_str(), value) {
            ("voltage", Some(v)) => voltage = v,
            ("rpm", Some(v)) => rpm = v,
            ("coolant", Some(v)) => coolant = v,
            _ => {}
        }
    }
    let koeo = rpm <= 0.0;
    let status_tr = if koeo {
        "Kontak açık • motor kapalı (KOEO)"
    } else {
        "Kontak açık • motor çalışıyor"
    };
    obj(vec![
        ("voltage_v", n(voltage)),
        ("rpm", n(rpm)),
        ("coolant_c", n(coolant)),
        ("koeo", b(koeo)),
        ("status_tr", s(status_tr)),
    ])
}

fn telemetry_from_health(health: &Json) -> Json {
    let mut readings = Vec::new();
    if let Some(live) = health
        .get("obd")
        .and_then(|obd| obd.get("live_data"))
        .and_then(Json::as_array)
    {
        for item in live {
            if let Some(pid) = item.get("pid").and_then(Json::as_str).and_then(parse_pid_hex) {
                if let Some((key, name_tr, unit_tr)) = pid_tr_info(pid) {
                    readings.push(obj(vec![
                        ("key", s(key)),
                        ("value", item.get("value").cloned().unwrap_or(Json::Null)),
                        ("unit", s(unit_tr)),
                        ("name", s(name_tr)),
                    ]));
                }
            }
        }
    }
    telemetry_from_readings(&readings)
}

fn module_kind(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("engine")
        || lower.contains("pcm")
        || lower.contains("dme")
        || lower.contains("ecm")
        || lower.starts_with("me ")
        || lower.contains("me (engine)")
    {
        Some("motor")
    } else if lower.contains("gearbox")
        || lower.contains("transmission")
        || lower.contains("egs")
        || lower.contains("tcm")
    {
        Some("sanziman")
    } else if lower.contains("abs") || lower.contains("dsc") || lower.contains("esp") {
        Some("abs")
    } else if lower.contains("airbag") || lower.contains("srs") {
        Some("airbag")
    } else if lower.contains("body")
        || lower.contains("uch")
        || lower.contains("bcm")
        || lower.contains("cas")
        || lower.contains("sam")
    {
        Some("bcm")
    } else if lower.contains("instrument")
        || lower.contains("cluster")
        || lower.contains("kombi")
    {
        Some("gosterge")
    } else if lower.contains("steering") || lower.contains("eps") {
        Some("direksiyon")
    } else if lower.contains("hvac") || lower.contains("climate") || lower.contains("climatronic") {
        Some("hvac")
    } else if lower.contains("parking") || lower.contains("pdc") {
        Some("park")
    } else {
        None
    }
}

fn module_title_tr(name: &str) -> &'static str {
    match module_kind(name) {
        Some("motor") => "Motor",
        Some("sanziman") => "Şanzıman",
        Some("abs") => "ABS / ESP",
        Some("airbag") => "Airbag",
        Some("bcm") => "BCM / Gövde",
        Some("gosterge") => "Gösterge",
        Some("direksiyon") => "Direksiyon",
        Some("hvac") => "Klima",
        Some("park") => "Park Sensörü",
        _ => "Modül",
    }
}

fn freeze_frame_from_dtc(dtc_json: &Json) -> Vec<Json> {
    let entries = dtc_json
        .get("snapshot")
        .and_then(|snap| snap.get("entries"))
        .and_then(Json::as_array)
        .filter(|entries| !entries.is_empty())
        .or_else(|| {
            dtc_json
                .get("extended")
                .and_then(|ext| ext.get("entries"))
                .and_then(Json::as_array)
                .filter(|entries| !entries.is_empty())
        });
    let Some(entries) = entries else {
        return Vec::new();
    };
    entries
        .iter()
        .map(|entry| {
            let raw_did = jstr(entry.get("did"));
            let pid = entry
                .get("pid")
                .and_then(Json::as_str)
                .and_then(parse_pid_hex);
            let value = entry.get("value").cloned().unwrap_or(Json::Null);
            let entry_unit = jstr(entry.get("unit"));
            let (name_tr, unit_tr) = if let Some(pid) = pid {
                match pid_tr_info(pid) {
                    Some((_, name, unit)) => (name.to_string(), unit.to_string()),
                    None => (
                        jstr(entry.get("name")),
                        entry_unit.clone(),
                    ),
                }
            } else {
                let raw_name = jstr(entry.get("name"));
                let name = if raw_name.trim().is_empty() {
                    format!("Değer {}", raw_did)
                } else {
                    raw_name
                };
                (name, entry_unit.clone())
            };
            let unit = if unit_tr.trim().is_empty() {
                entry_unit
            } else {
                unit_tr
            };
            let text = match jnum(entry.get("value")) {
                Some(number) => fmt_num(number),
                None => jstr(entry.get("text")),
            };
            obj(vec![
                ("did", s(&raw_did)),
                (
                    "pid",
                    pid.map(|p| s(&format!("0x{p:02X}")))
                        .unwrap_or(Json::Null),
                ),
                ("name", s(&name_tr)),
                ("text", s(&text)),
                ("unit", s(&unit)),
                ("value", value),
                ("raw", s(&jstr(entry.get("raw")))),
            ])
        })
        .collect()
}

fn enrich_dtc(
    db: Option<&UnifiedDb>,
    brand_query: &str,
    dtc_json: &Json,
) -> Json {
    let code = jstr(dtc_json.get("code"));
    let description_en = {
        let raw = jstr(dtc_json.get("description"));
        if raw.trim().is_empty() {
            dtc::describe_or_generic(&code).to_string()
        } else {
            raw
        }
    };
    let mut description_tr = jstr(dtc_json.get("description_tr"));
    let mut title_tr: Option<String> = None;
    let mut source = jstr(dtc_json.get("dtc_source"));
    if let Some(db) = db {
        let mut rows = db.lookup_dtc(&code, Some(brand_query)).unwrap_or_default();
        if rows.is_empty() {
            rows = db.lookup_dtc(&code, None).unwrap_or_default();
        }
        if let Some(row) = rows.iter().find(|row| {
            row.description_tr
                .as_deref()
                .map(|text| !text.trim().is_empty())
                .unwrap_or(false)
                || row
                    .title_tr
                    .as_deref()
                    .map(|text| !text.trim().is_empty())
                    .unwrap_or(false)
        }) {
            if let Some(tr) = row
                .description_tr
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
            {
                description_tr = tr.to_string();
            } else if let Some(tr) = row
                .title_tr
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
            {
                description_tr = tr.to_string();
            }
            title_tr = row
                .title_tr
                .clone()
                .filter(|text| !text.trim().is_empty());
            source = "unified_db".to_string();
        }
    }
    if description_tr.trim().is_empty() {
        description_tr = dtc::describe_tr(&code)
            .map(str::to_string)
            .unwrap_or_else(|| dtc::describe_or_generic_tr(&code).to_string());
    }
    let freeze_frame = freeze_frame_from_dtc(dtc_json);
    let mut fields = vec![
        ("code", s(&code)),
        ("description_tr", s(description_tr.trim())),
        ("description_en", s(&description_en)),
        (
            "title_tr",
            title_tr.map(Json::String).unwrap_or(Json::Null),
        ),
        ("status", s(&jstr(dtc_json.get("status")))),
        (
            "failure_type",
            s(&jstr(dtc_json.get("failure_type"))),
        ),
        (
            "failure_type_tr",
            s(&jstr(dtc_json.get("failure_type_name_tr"))),
        ),
        ("dtc_source", s(&source)),
        ("snapshot_raw", Json::Null),
        ("freeze_frame", Json::Array(freeze_frame)),
        ("vehicle_verified", b(false)),
    ];
    if let Some(raw) = dtc_json
        .get("snapshot")
        .and_then(|snap| snap.get("raw"))
        .and_then(Json::as_str)
    {
        fields[8].1 = s(raw);
    }
    obj(fields)
}

struct CardSpec {
    id: &'static str,
    title_tr: &'static str,
    icon: &'static str,
}

const CARD_SPECS: [CardSpec; 8] = [
    CardSpec { id: "motor", title_tr: "Motor", icon: "⚙️" },
    CardSpec { id: "sanziman", title_tr: "Şanzıman", icon: "🔩" },
    CardSpec { id: "abs", title_tr: "ABS", icon: "🛑" },
    CardSpec { id: "airbag", title_tr: "Airbag", icon: "🛡️" },
    CardSpec { id: "bcm", title_tr: "BCM / Gövde", icon: "🔌" },
    CardSpec { id: "gosterge", title_tr: "Gösterge", icon: "📟" },
    CardSpec { id: "epb", title_tr: "EPB (Park Freni)", icon: "🅿️" },
    CardSpec { id: "direksiyon", title_tr: "Direksiyon", icon: "🎯" },
];

fn build_cards(
    health: &Json,
    db: Option<&UnifiedDb>,
    brand_query: &str,
) -> (Vec<Json>, Vec<Json>, Json) {
    let modules = health
        .get("modules")
        .and_then(Json::as_array)
        .unwrap_or(&[]);
    let mut cards = Vec::new();
    for spec in &CARD_SPECS {
        if spec.id == "epb" {
            let abs_module = modules.iter().find(|m| {
                module_kind(&jstr(m.get("name"))) == Some("abs")
            });
            let online = jbool(abs_module.and_then(|m| m.get("online")));
            let status_tr = if online {
                "ABS/ESP üzerinden hazır"
            } else {
                "ABS modülü cevap vermedi"
            };
            cards.push(obj(vec![
                ("id", s("epb")),
                ("title_tr", s("EPB (Park Freni)")),
                ("ecu_name", s("ABS / ESP")),
                ("icon", s("🅿️")),
                ("online", b(online)),
                ("fault_count", n(0.0)),
                ("status_tr", s(status_tr)),
                ("severity", s(if online { "ok" } else { "offline" })),
                ("dtcs", Json::Array(Vec::new())),
                ("note_tr", s("Elektronik park freni ayrı ECU değil; ABS/ESP üzerinden yönetilir")),
            ]));
            continue;
        }
        let module = modules
            .iter()
            .find(|m| module_kind(&jstr(m.get("name"))) == Some(spec.id));
        let Some(module) = module else {
            let note = if spec.id == "bcm" {
                "Bu araç profilinde ayrı BCM / gövde ECU'su tanımlı değil"
            } else {
                "Modül bu araç profilinde bulunamadı"
            };
            cards.push(obj(vec![
                ("id", s(spec.id)),
                ("title_tr", s(spec.title_tr)),
                ("ecu_name", s("—")),
                ("icon", s(spec.icon)),
                ("online", b(false)),
                ("fault_count", n(0.0)),
                ("status_tr", s("Modül yok")),
                ("severity", s("offline")),
                ("dtcs", Json::Array(Vec::new())),
                ("note_tr", s(note)),
            ]));
            continue;
        };
        let module_name = jstr(module.get("name"));
        let online = jbool(module.get("online"));
        let dtc_items = module
            .get("dtcs")
            .and_then(Json::as_array)
            .unwrap_or(&[]);
        let dtcs: Vec<Json> = dtc_items
            .iter()
            .map(|item| enrich_dtc(db, brand_query, item))
            .collect();
        let fault_count = dtcs.len();
        let (status_tr, severity) = if !online {
            ("Modül cevap vermedi".to_string(), "offline")
        } else if fault_count > 0 {
            (format!("{fault_count} arıza"), "fault")
        } else {
            ("Sağlıklı".to_string(), "ok")
        };
        cards.push(obj(vec![
            ("id", s(spec.id)),
            ("title_tr", s(spec.title_tr)),
            ("ecu_name", s(&module_name)),
            ("icon", s(spec.icon)),
            ("online", b(online)),
            ("fault_count", n(fault_count as f64)),
            ("status_tr", s(&status_tr)),
            ("severity", s(severity)),
            ("dtcs", Json::Array(dtcs)),
            ("note_tr", Json::Null),
        ]));
    }
    let mut other_modules = Vec::new();
    for module in modules {
        let name = jstr(module.get("name"));
        let kind = module_kind(&name);
        let is_card = matches!(
            kind,
            Some("motor" | "sanziman" | "abs" | "airbag" | "bcm" | "gosterge" | "direksiyon")
        );
        if is_card {
            continue;
        }
        let online = jbool(module.get("online"));
        let fault_count = module
            .get("dtcs")
            .and_then(Json::as_array)
            .map(|items| items.len())
            .unwrap_or(0);
        other_modules.push(obj(vec![
            ("name", s(&name)),
            ("name_tr", s(module_title_tr(&name))),
            ("online", b(online)),
            ("fault_count", n(fault_count as f64)),
            (
                "status_tr",
                s(if !online {
                    "Cevap yok"
                } else if fault_count > 0 {
                    "Arıza var"
                } else {
                    "Sağlıklı"
                }),
            ),
        ]));
    }
    let total_faults: usize = cards
        .iter()
        .map(|card| {
            card.get("fault_count")
                .and_then(Json::as_f64)
                .unwrap_or(0.0) as usize
        })
        .sum();
    let modules_online = cards
        .iter()
        .filter(|card| jbool(card.get("online")))
        .count();
    let healthy_count = cards
        .iter()
        .filter(|card| {
            jbool(card.get("online"))
                && card
                    .get("fault_count")
                    .and_then(Json::as_f64)
                    .unwrap_or(0.0)
                    == 0.0
        })
        .count();
    let summary = obj(vec![
        ("modules_total", n(cards.len() as f64)),
        ("modules_online", n(modules_online as f64)),
        ("fault_count", n(total_faults as f64)),
        ("healthy_count", n(healthy_count as f64)),
    ]);
    (cards, other_modules, summary)
}

fn vehicle_vin_from_health(health: &Json, fallback: &str) -> String {
    if let Some(vin) = health
        .get("obd")
        .and_then(|obd| obd.get("info"))
        .and_then(|info| info.get("vin"))
        .and_then(Json::as_str)
        .filter(|vin| !vin.trim().is_empty())
    {
        return vin.to_string();
    }
    if let Some(modules) = health.get("modules").and_then(Json::as_array) {
        for module in modules {
            if let Some(vin) = module
                .get("vin")
                .and_then(Json::as_str)
                .filter(|vin| !vin.trim().is_empty())
            {
                return vin.to_string();
            }
        }
    }
    fallback.to_string()
}

fn scan_payload(base: &Parsed, selection: &Selection) -> Result<Json, String> {
    let started = Instant::now();
    let health = health_json(base, selection.profile_id())?;
    let db = open_db_opt(base);
    let (cards, other_modules, summary_counts) =
        build_cards(&health, db.as_ref(), selection.brand_id());
    let telemetry = telemetry_from_health(&health);
    let vin = vehicle_vin_from_health(&health, &selection.vin);
    let total_faults = summary_counts
        .get("fault_count")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let modules_online = summary_counts
        .get("modules_online")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let modules_total = summary_counts
        .get("modules_total")
        .and_then(Json::as_f64)
        .unwrap_or(8.0);
    let (overall, overall_tr) = if total_faults > 0.0 {
        ("faults", "Arıza Var")
    } else if modules_online < modules_total {
        ("attention", "Kontrol Gerekli")
    } else {
        ("healthy", "Sağlıklı")
    };
    let mut summary_fields = match summary_counts.as_object() {
        Some(entries) => entries.to_vec(),
        None => Vec::new(),
    };
    summary_fields.extend([
        ("overall".to_string(), s(overall)),
        ("overall_tr".to_string(), s(overall_tr)),
        (
            "status_tr".to_string(),
            s(&format!(
                "{overall_tr} • {} arıza • {:.0}/{:.0} modül çevrimiçi",
                fmt_num(total_faults),
                modules_online,
                modules_total
            )),
        ),
    ]);
    let summary = Json::Object(summary_fields);
    let (adapter_label, _, _, _) = adapter_info(base);
    let warning = openlaunch_core::auto_detect::sgw_sfd_warning(
        Some(selection.profile_id()),
        None,
    );
    let warning_json = obj(vec![
        ("title_tr", s("SGW/SFD Güvenlik Uyarısı")),
        ("text_tr", s(&warning.warning_tr)),
        (
            "wires",
            Json::Array(warning.wires.iter().map(|wire| s(wire)).collect()),
        ),
        ("next_step_tr", s(&warning.next_step_tr)),
    ]);
    let protocol_tr = if base.mode == SafetyMode::Simulation {
        "UDS / OBD-II (simülasyon)"
    } else {
        "UDS / OBD-II (salt-okunur gerçek mod)"
    };
    let model = selection.model();
    Ok(obj(vec![
        ("vehicle_verified", b(false)),
        ("mode", s(base.mode.as_str())),
        ("demo", b(base.mode == SafetyMode::Simulation)),
        (
            "preset",
            selection
                .preset_id()
                .map(s)
                .unwrap_or(Json::Null),
        ),
        (
            "brand",
            obj(vec![
                ("id", s(selection.brand_id())),
                ("name_tr", s(selection.brand_name_tr())),
                ("profile", s(selection.profile_id())),
                ("profile_display", s(selection.profile.display)),
                ("profile_mapped", b(selection.profile_mapped())),
            ]),
        ),
        (
            "vehicle",
            obj(vec![
                ("vin", s(&vin)),
                ("brand", s(selection.brand_name_tr())),
                ("model", s(model)),
                ("title_tr", s(&selection.title_tr)),
                ("year", n(f64::from(selection.year))),
                ("fuel_tr", s(selection.fuel_tr)),
            ]),
        ),
        (
            "connection",
            obj(vec![
                ("adapter_label_tr", s(&adapter_label)),
                (
                    "port",
                    s(if base.mode == SafetyMode::Simulation {
                        "sim"
                    } else {
                        "adaptor"
                    }),
                ),
                ("protocol_tr", s(protocol_tr)),
            ]),
        ),
        ("telemetry", telemetry),
        ("summary", summary),
        ("cards", Json::Array(cards)),
        ("other_modules", Json::Array(other_modules)),
        ("security_warning", warning_json),
        (
            "candidate_note_tr",
            s("Tüm sonuçlar adaydır (vehicle_verified:false) — gerçek araçta doğrulanmalıdır."),
        ),
        ("scan_ms", n(started.elapsed().as_millis() as f64)),
    ]))
}

// ---------------------------------------------------------------------------
// API handlers
// ---------------------------------------------------------------------------

pub(crate) fn handle_api(
    method: &str,
    path: &str,
    head: &str,
    body: &str,
    base: &Parsed,
) -> (u16, String) {
    if let Some(err) = authorize_http_api(head, base) {
        return err;
    }
    let (route, raw_query) = path.split_once('?').unwrap_or((path, ""));
    let query = query_map(raw_query);
    match (method, route) {
        ("GET", "/api/usta/bootstrap") => api_bootstrap(base),
        ("GET", "/api/usta/brands") => api_brands(),
        ("GET", "/api/usta/support") => api_support(base),
        ("GET", "/api/usta/brand") => api_brand(base, &query),
        ("GET", "/api/usta/dtcs") => api_dtcs(base, &query),
        ("GET", "/api/usta/live/search") => api_live_search(base, &query),
        ("GET", "/api/usta/live/sample") => api_live_sample(base, &query),
        ("GET", "/api/usta/proxi") => api_proxi(base, &query),
        ("GET", "/api/usta/doctor") => api_doctor(base, &query),
        ("GET", "/api/usta/report/file") => api_report_file(base, &query),
        ("POST", "/api/usta/scan") => with_json(base, head, body, |value| api_scan(base, value)),
        ("POST", "/api/usta/report") => {
            with_json(base, head, body, |value| api_report(base, value))
        }
        ("POST", "/api/usta/dtc/backup") => {
            with_json(base, head, body, |value| api_dtc_backup(base, value))
        }
        ("POST", "/api/usta/dtc/clear") => {
            with_json(base, head, body, |value| api_dtc_clear(base, value))
        }
        ("POST", "/api/usta/service/run") => {
            with_json(base, head, body, |value| api_service_run(base, value))
        }
        ("POST", "/api/usta/live/read") => {
            with_json(base, head, body, |value| api_live_read(base, value))
        }
        ("POST", "/api/usta/live/record") => {
            with_json(base, head, body, |value| api_live_record(base, value))
        }
        ("POST", "/api/usta/proxi/backup") => {
            with_json(base, head, body, |value| api_proxi_backup(base, value))
        }
        ("POST", "/api/usta/proxi/apply") => {
            with_json(base, head, body, |value| api_proxi_apply(base, value))
        }
        ("POST", "/api/usta/sniff/learn") => {
            with_json(base, head, body, |value| api_sniff_learn(base, value))
        }
        _ => err_json(404, "not found"),
    }
}

fn with_json<F>(base: &Parsed, head: &str, body: &str, handler: F) -> (u16, String)
where
    F: FnOnce(&Json) -> (u16, String),
{
    let value = match parse_post_body(head, body, base) {
        Ok(value) => value,
        Err(err) => return err,
    };
    handler(&value)
}

fn brand_meta_json(meta: &BrandMeta) -> Json {
    obj(vec![
        ("id", s(meta.id)),
        ("name_tr", s(meta.name_tr)),
        ("popular", b(meta.popular)),
        (
            "models",
            Json::Array(meta.models.iter().map(|model| s(model)).collect()),
        ),
        ("builtin_profile", s(meta.profile_id)),
        ("db_brand", s(meta.id)),
    ])
}

fn preset_json(preset: &DemoPreset) -> Json {
    let profile = by_id(preset.brand).or_else(|| find_brand(preset.brand).and_then(|meta| by_id(meta.profile_id)));
    let brand_display = find_brand(preset.brand)
        .map(|meta| meta.name_tr)
        .unwrap_or(preset.brand);
    obj(vec![
        ("id", s(preset.id)),
        ("brand", s(preset.brand)),
        (
            "profile",
            s(profile.map(|p| p.id).unwrap_or(preset.brand)),
        ),
        ("brand_display", s(brand_display)),
        ("model", s(preset.model)),
        ("title_tr", s(preset.title_tr)),
        ("subtitle_tr", s(preset.subtitle_tr)),
        ("vin", s(profile.map(|p| p.vin).unwrap_or(""))),
        ("year", n(f64::from(preset.year))),
        ("fuel_tr", s(preset.fuel_tr)),
        ("popular", b(true)),
    ])
}

fn api_bootstrap(base: &Parsed) -> (u16, String) {
    let db_path = unified_db_path(base);
    let (db_available, db_path_text, db_size) = match db_path.filter(|path| path.is_file()) {
        Some(path) => {
            let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            (
                true,
                path.to_string_lossy().into_owned(),
                size,
            )
        }
        None => (
            false,
            unified_db_path(base)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            0,
        ),
    };
    let size_mb = ((db_size as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0;
    let default_telemetry = obj(vec![
        ("voltage_v", n(12.6)),
        ("rpm", n(0.0)),
        ("coolant_c", n(20.0)),
        ("koeo", b(true)),
        ("status_tr", s("Kontak açık • motor kapalı (KOEO)")),
    ]);
    ok_json(vec![
        ("app", s("OpenLaunch Usta")),
        ("version", s(env!("CARGO_PKG_VERSION"))),
        ("vehicle_verified", b(false)),
        ("mode", s(base.mode.as_str())),
        ("mode_label_tr", s(mode_label_tr(base.mode))),
        ("mode_detail_tr", s(mode_detail_tr(base.mode))),
        (
            "safety",
            obj(vec![
                ("allows_clear_dtc", b(base.mode.allows(0x14))),
                (
                    "allows_service",
                    b(matches!(
                        base.mode,
                        SafetyMode::Simulation | SafetyMode::RealWrite
                    )),
                ),
                (
                    "allows_writing",
                    b(matches!(base.mode, SafetyMode::RealWrite)),
                ),
                ("read_only", b(base.mode.is_read_only())),
                ("programming_blocked", b(true)),
            ]),
        ),
        ("adapter", adapter_json(base)),
        (
            "ports",
            discover_ports_json(),
        ),
        ("telemetry", default_telemetry),
        ("mes", mes_json()),
        (
            "presets",
            Json::Array(DEMO_PRESETS.iter().map(preset_json).collect()),
        ),
        (
            "brands",
            Json::Array(BRAND_META.iter().map(brand_meta_json).collect()),
        ),
        (
            "service_cards",
            service_cards_json(true),
        ),
        (
            "extra_service_cards",
            service_cards_json(false),
        ),
        ("default_preset", s(DEFAULT_PRESET)),
        ("reports_dir", s(&base.report_dir)),
        ("backups_dir", s(&base.backup_dir)),
        (
            "db",
            obj(vec![
                ("available", b(db_available)),
                ("path", s(&db_path_text)),
                ("size_bytes", n(db_size as f64)),
                ("size_mb", n(size_mb)),
            ]),
        ),
    ])
}

fn api_brands() -> (u16, String) {
    ok_json(vec![
        ("vehicle_verified", b(false)),
        ("count", n(BRAND_META.len() as f64)),
        (
            "brands",
            Json::Array(BRAND_META.iter().map(brand_meta_json).collect()),
        ),
    ])
}

const SUPPORT_CATEGORIES: &[(&str, &str, &str)] = &[
    ("all", "Tümü", "✅"),
    ("bakim", "Bakım", "🛢️"),
    ("motor", "Motor & Emisyon", "⚙️"),
    ("fren", "Fren & EPB", "🛞"),
    ("elektrik", "Elektrik & Lastik", "🔋"),
    ("sanziman", "Şanzıman", "🔧"),
    ("kodlama", "Kodlama & Gövde", "🧩"),
];

fn service_category_tr(id: &str) -> (&'static str, &'static str, &'static str) {
    let key = match id {
        "oil-reset" | "fuel-filter-reset" | "ac-calibration" | "air-suspension-calibration" => "bakim",
        "dpf-regen" | "dpf-replacement-reset" | "injector-coding" | "throttle-relearn"
        | "ckp-learn" | "nox-reset" | "adblue-reset" => "motor",
        "epb-retract" | "epb-calibration" | "abs-brake-bleed"
        | "steering-angle-calibration" => "fren",
        "battery-registration" | "tpms-reset" | "bsi-reset" => "elektrik",
        "gearbox-adaptation" => "sanziman",
        "proxy-alignment" | "window-normalization" => "kodlama",
        _ => "bakim",
    };
    SUPPORT_CATEGORIES
        .iter()
        .find(|(cat_id, _, _)| *cat_id == key)
        .copied()
        .unwrap_or(("bakim", "Bakım", "🛢️"))
}

fn service_short_title_tr(id: &str) -> &'static str {
    match id {
        "oil-reset" => "Yağ Sıfırlama",
        "dpf-regen" => "DPF Rejenerasyon",
        "dpf-replacement-reset" => "DPF Değişim",
        "epb-retract" => "EPB Balata Modu",
        "epb-calibration" => "EPB Kalibrasyon",
        "battery-registration" => "Akü Tanıtma",
        "injector-coding" => "Enjektör Kodlama",
        "throttle-relearn" => "Boğaz Kelebeği",
        "steering-angle-calibration" => "SAS Kalibrasyon",
        "abs-brake-bleed" => "ABS Hava Alma",
        "gearbox-adaptation" => "Şanzıman Adaptasyon",
        "proxy-alignment" => "PROXI Hizalama",
        "tpms-reset" => "TPMS Reset",
        "ac-calibration" => "Klima Kalibrasyon",
        "ckp-learn" => "Krank Öğrenme",
        "nox-reset" => "NOx/SCR Sıfırlama",
        "adblue-reset" => "AdBlue Sıfırlama",
        "fuel-filter-reset" => "Yakıt Filtresi",
        "air-suspension-calibration" => "Hava Süspansiyon",
        "window-normalization" => "Cam Normalizasyon",
        "bsi-reset" => "BSI Reset",
        _ => "Servis İşlemi",
    }
}

fn support_level_tr(total: u64, db_available: bool) -> (&'static str, &'static str, &'static str) {
    if !db_available {
        return (
            "profile",
            "Servis Profili",
            "Veri tabanı bağlı değil; servis adımları hazır",
        );
    }
    if total >= 10_000 {
        (
            "full",
            "Tam Destek",
            "Zengin veri ve tüm servis işlemleri hazır",
        )
    } else if total >= 1_000 {
        (
            "wide",
            "Geniş Destek",
            "Veri ve servis işlemleri hazır",
        )
    } else if total > 0 {
        (
            "basic",
            "Temel Destek",
            "Temel veri ve servis işlemleri hazır",
        )
    } else {
        (
            "profile",
            "Servis Profili",
            "Servis adımları hazır; veri kaydı henüz yok",
        )
    }
}

fn support_counts_json(counts: Option<&openlaunch_core::unified_db::BrandSupportCounts>, error: Option<&str>) -> Json {
    match counts {
        Some(counts) => obj(vec![
            ("available", b(true)),
            ("dtcs", n(counts.dtc_count as f64)),
            ("dids", n(counts.did_count as f64)),
            ("proxi", n(counts.proxi_count as f64)),
            ("ecus", n(counts.ecu_count as f64)),
            ("routines", n(counts.routine_count as f64)),
            ("topology", n(counts.topology_count as f64)),
            ("total", n(counts.total() as f64)),
            ("error", Json::Null),
        ]),
        None => obj(vec![
            ("available", b(false)),
            ("dtcs", n(0.0)),
            ("dids", n(0.0)),
            ("proxi", n(0.0)),
            ("ecus", n(0.0)),
            ("routines", n(0.0)),
            ("topology", n(0.0)),
            ("total", n(0.0)),
            ("error", error.map(s).unwrap_or(Json::Null)),
        ]),
    }
}

/// Mechanic-facing "which vehicle can do what" guide. This endpoint never
/// scans or writes; it joins the curated Turkish service catalog with the
/// per-brand read-only DB coverage counts so a non-computer-savvy technician
/// can see supported vehicles and their ready jobs in one screen.
fn api_support(base: &Parsed) -> (u16, String) {
    let db = open_db_opt(base);
    let db_available = db.is_some();
    let brand_ids: Vec<&str> = BRAND_META.iter().map(|meta| meta.id).collect();
    let batch_result = db
        .as_ref()
        .map(|db| db.brand_support_counts_batch(&brand_ids));
    let batch = match &batch_result {
        Some(Ok(counts)) => Some(counts),
        _ => None,
    };
    let batch_error = match &batch_result {
        Some(Err(err)) => Some(err.to_string()),
        _ => None,
    };
    let mut brands_json: Vec<Json> = Vec::new();
    let mut total_models: usize = 0;
    for (idx, meta) in BRAND_META.iter().enumerate() {
        let profile = by_id(meta.profile_id);
        let mut functions_json: Vec<Json> = Vec::new();
        let mut primary_count: usize = 0;
        for entry in SERVICE_TR {
            let Some(func) = functions::by_id(entry.id) else {
                continue;
            };
            let Some(profile_ref) = profile else {
                continue;
            };
            if functions::resolve_ecu_index(profile_ref, func.role).is_none() {
                continue;
            }
            let (cat_id, cat_label, cat_icon) = service_category_tr(entry.id);
            let recommended = entry
                .recommended_brands
                .iter()
                .any(|b| *b == "*" || *b == meta.id);
            if entry.primary {
                primary_count += 1;
            }
            functions_json.push(obj(vec![
                ("id", s(entry.id)),
                ("title_tr", s(entry.title_tr)),
                ("short_title_tr", s(service_short_title_tr(entry.id))),
                ("subtitle_tr", s(entry.subtitle_tr)),
                ("icon", s(entry.icon)),
                ("note_tr", s(entry.note_tr)),
                ("category_id", s(cat_id)),
                ("category_tr", s(cat_label)),
                ("category_icon", s(cat_icon)),
                ("primary", b(entry.primary)),
                ("requires_security", b(func.requires_security)),
                ("routine_id", s(&format!("0x{:04X}", func.routine_id))),
                ("recommended", b(recommended)),
                ("available", b(true)),
            ]));
        }
        let counts = batch.and_then(|all| all.get(idx));
        let total = counts.map(|c| c.total()).unwrap_or(0);
        let (level_id, level_tr, level_note) =
            support_level_tr(total, db_available && counts.is_some());
        total_models += meta.models.len();
        brands_json.push(obj(vec![
            ("id", s(meta.id)),
            ("name_tr", s(meta.name_tr)),
            ("popular", b(meta.popular)),
            (
                "models",
                Json::Array(meta.models.iter().map(|m| s(m)).collect()),
            ),
            ("profile_id", s(meta.profile_id)),
            (
                "profile_display",
                s(profile.map(|p| p.display).unwrap_or(meta.name_tr)),
            ),
            ("support_level_id", s(level_id)),
            ("support_level_tr", s(level_tr)),
            ("support_level_note_tr", s(level_note)),
            ("function_count", n(functions_json.len() as f64)),
            ("primary_function_count", n(primary_count as f64)),
            ("functions", Json::Array(functions_json)),
            (
                "db",
                support_counts_json(counts, batch_error.as_deref()),
            ),
        ]));
    }
    let categories: Vec<Json> = SUPPORT_CATEGORIES
        .iter()
        .map(|(id, label, icon)| {
            obj(vec![
                ("id", s(id)),
                ("label_tr", s(label)),
                ("icon", s(icon)),
            ])
        })
        .collect();
    ok_json(vec![
        ("vehicle_verified", b(false)),
        ("guide_only", b(true)),
        (
            "safety_note_tr",
            s("Bu sayfa sadece destek rehberidir; araç üzerinde işlem yapmaz. İşlemler aday veridir (vehicle_verified:false)."),
        ),
        (
            "totals",
            obj(vec![
                ("brands", n(BRAND_META.len() as f64)),
                ("models", n(total_models as f64)),
                ("service_functions", n(SERVICE_TR.len() as f64)),
            ]),
        ),
        ("categories", Json::Array(categories)),
        ("brands", Json::Array(brands_json)),
    ])
}

fn api_brand(base: &Parsed, query: &[(String, String)]) -> (u16, String) {
    let selection = match selection_from_query(query) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let db = open_db_opt(base);
    let (counts, top_ecus, samples, stale_warning, topology, db_available, db_error) =
        if let Some(db) = &db {
            let summary = db.vehicle_summary(selection.brand_id());
            let topology_rows = db
                .ecu_topology_for_brand(selection.brand_id())
                .unwrap_or_default();
            let topo_sample: Vec<Json> = topology_rows
                .iter()
                .take(12)
                .map(|row| {
                    obj(vec![
                        ("ecu_name", s(&row.ecu_name)),
                        ("protocol", s(&row.protocol)),
                        ("tx_id_hex", s(&row.tx_hex())),
                        ("rx_id_hex", s(&row.rx_hex())),
                        ("addressing", s(&row.addressing)),
                        ("bus", s(&row.bus)),
                    ])
                })
                .collect();
            let total_topology = topology_rows.len();
            match summary {
                Ok(summary) => {
                    let mut count_fields: Vec<(String, Json)> = vec![
                        ("dtcs".to_string(), n(summary.dtc_count as f64)),
                        ("dids".to_string(), n(summary.did_count as f64)),
                        ("proxi".to_string(), n(summary.proxi_count as f64)),
                        ("ecus".to_string(), n(summary.ecu_count as f64)),
                        ("routines".to_string(), n(summary.routine_count as f64)),
                        ("topology".to_string(), n(total_topology as f64)),
                    ];
                    let total = summary.dtc_count
                        + summary.did_count
                        + summary.proxi_count
                        + summary.ecu_count
                        + summary.routine_count
                        + total_topology as u64;
                    count_fields.push(("total".to_string(), n(total as f64)));
                    let top_ecus: Vec<Json> = summary
                        .top_ecus
                        .iter()
                        .map(|entry| {
                            obj(vec![
                                ("name", s(&entry.name)),
                                ("count", n(entry.count as f64)),
                            ])
                        })
                        .collect();
                    let samples = obj(vec![
                        (
                            "dtcs",
                            Json::Array(
                                summary.sample_dtcs.iter().map(|hit| hit.to_json()).collect(),
                            ),
                        ),
                        (
                            "ecus",
                            Json::Array(
                                summary.sample_ecus.iter().map(|hit| hit.to_json()).collect(),
                            ),
                        ),
                        (
                            "dids",
                            Json::Array(
                                summary.sample_dids.iter().map(|hit| hit.to_json()).collect(),
                            ),
                        ),
                        (
                            "proxi",
                            Json::Array(
                                summary.sample_proxi.iter().map(|hit| hit.to_json()).collect(),
                            ),
                        ),
                    ]);
                    (
                        Json::Object(count_fields),
                        Json::Array(top_ecus),
                        samples,
                        stale_warning_for_job(db, base),
                        Json::Array(topo_sample),
                        true,
                        Json::Null,
                    )
                }
                Err(err) => (
                    empty_counts_json(),
                    Json::Array(Vec::new()),
                    empty_samples_json(),
                    stale_warning_for_job(db, base),
                    Json::Array(Vec::new()),
                    true,
                    s(&err.to_string()),
                ),
            }
        } else {
            (
                empty_counts_json(),
                Json::Array(Vec::new()),
                empty_samples_json(),
                Json::Null,
                Json::Array(Vec::new()),
                false,
                s("unified SQLite veritabanı bulunamadı"),
            )
        };
    let functions_json: Vec<Json> = SERVICE_TR
        .iter()
        .filter_map(|entry| {
            let func = functions::by_id(entry.id)?;
            let ecu_index = functions::resolve_ecu_index(selection.profile, func.role);
            let ecu_name = ecu_index
                .map(|idx| selection.profile.ecus[idx].name.to_string())
                .unwrap_or_else(|| "—".to_string());
            Some(obj(vec![
                ("id", s(entry.id)),
                ("title_tr", s(entry.title_tr)),
                ("subtitle_tr", s(entry.subtitle_tr)),
                ("description_tr", s(entry.note_tr)),
                ("routine_id", s(&format!("0x{:04X}", func.routine_id))),
                ("available", b(ecu_index.is_some())),
                ("ecu_name", s(&ecu_name)),
                ("requires_security", b(func.requires_security)),
                ("note_tr", s(entry.note_tr)),
            ]))
        })
        .collect();
    let matching_preset = DEMO_PRESETS
        .iter()
        .find(|preset| preset.brand == selection.brand_id())
        .map(|preset| preset.id);
    ok_json(vec![
        ("vehicle_verified", b(false)),
        ("brand", brand_meta_json(selection.meta)),
        (
            "profile",
            obj(vec![
                ("id", s(selection.profile.id)),
                ("display", s(selection.profile.display)),
                ("vin", s(selection.profile.vin)),
                ("mapped", b(selection.profile_mapped())),
            ]),
        ),
        (
            "db",
            obj(vec![
                ("available", b(db_available)),
                ("error", db_error),
                ("counts", counts),
                ("top_ecus", top_ecus),
                ("sample_dtcs", samples.get("dtcs").cloned().unwrap_or(Json::Array(Vec::new()))),
                ("sample_ecus", samples.get("ecus").cloned().unwrap_or(Json::Array(Vec::new()))),
                ("sample_dids", samples.get("dids").cloned().unwrap_or(Json::Array(Vec::new()))),
                ("sample_proxi", samples.get("proxi").cloned().unwrap_or(Json::Array(Vec::new()))),
                ("stale_data_warning", stale_warning),
            ]),
        ),
        ("functions", Json::Array(functions_json)),
        ("topology", topology),
        (
            "preset",
            matching_preset.map(s).unwrap_or(Json::Null),
        ),
    ])
}

fn empty_counts_json() -> Json {
    obj(vec![
        ("dtcs", n(0.0)),
        ("dids", n(0.0)),
        ("proxi", n(0.0)),
        ("ecus", n(0.0)),
        ("routines", n(0.0)),
        ("topology", n(0.0)),
        ("total", n(0.0)),
    ])
}

fn empty_samples_json() -> Json {
    obj(vec![
        ("dtcs", Json::Array(Vec::new())),
        ("ecus", Json::Array(Vec::new())),
        ("dids", Json::Array(Vec::new())),
        ("proxi", Json::Array(Vec::new())),
    ])
}

fn api_scan(base: &Parsed, value: &Json) -> (u16, String) {
    let selection = match selection_from_body(value) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    match scan_payload(base, &selection) {
        Ok(payload) => {
            let mut fields = match payload {
                Json::Object(entries) => entries,
                other => vec![("payload".to_string(), other)],
            };
            let mut out = vec![("ok".to_string(), Json::Bool(true))];
            out.append(&mut fields);
            (200, json::stringify(&Json::Object(out)))
        }
        Err(error) => err_extra(
            200,
            &format!("Tarama başarısız: {error}"),
            vec![
                ("vehicle_verified", b(false)),
                ("mode", s(base.mode.as_str())),
            ],
        ),
    }
}

fn api_report(base: &Parsed, value: &Json) -> (u16, String) {
    let selection = match selection_from_body(value) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let requested_name = match optional_string_field(value, "html_file") {
        Ok(name) => name,
        Err(err) => return err,
    };
    let file_name = if let Some(name) = requested_name {
        if !is_safe_html_report_name(name) {
            return err_json(
                400,
                "invalid html_file: must be a plain .html filename inside the reports directory (no path separators or '..')",
            );
        }
        name.to_string()
    } else {
        format!(
            "usta-musteri-raporu-{}-{}.html",
            selection.brand_id(),
            now_ms()
        )
    };
    let scan = match scan_payload(base, &selection) {
        Ok(scan) => scan,
        Err(error) => {
            return err_extra(
                200,
                &format!("Rapor için tarama başarısız: {error}"),
                vec![("vehicle_verified", b(false))],
            )
        }
    };
    let html = render_customer_report(&scan, &selection, base);
    let report_dir = Path::new(&base.report_dir);
    if let Err(err) = fs::create_dir_all(report_dir) {
        return err_json(
            500,
            &format!("rapor klasörü oluşturulamadı: {err}"),
        );
    }
    let path = report_dir.join(&file_name);
    if let Err(err) = fs::write(&path, html.as_bytes()) {
        return err_json(500, &format!("rapor yazılamadı: {err}"));
    }
    ok_json(vec![
        ("vehicle_verified", b(false)),
        ("report_file", s(&file_name)),
        ("report_path", s(&path.to_string_lossy())),
        ("report_size_bytes", n(html.len() as f64)),
        ("title_tr", s("Müşteri Raporu")),
        (
            "message_tr",
            s(&format!(
                "Müşteri raporu {} klasörüne kaydedildi: {}",
                base.report_dir, file_name
            )),
        ),
    ])
}

fn api_report_file(base: &Parsed, query: &[(String, String)]) -> (u16, String) {
    let Some(name) = qget(query, "name") else {
        return err_json(400, "missing name query parameter");
    };
    if !name.ends_with(".html") || !is_safe_html_report_name(name) {
        return err_json(
            400,
            "invalid report file name: must be a plain .html filename inside the reports directory",
        );
    }
    let path = Path::new(&base.report_dir).join(name);
    if !path.is_file() {
        return err_json(404, "report not found");
    }
    match fs::read_to_string(&path) {
        Ok(html) => (200, html),
        Err(err) => err_json(500, &format!("report read failed: {err}")),
    }
}

fn module_dtcs_from_health(
    health: &Json,
    db: Option<&UnifiedDb>,
    brand_query: &str,
) -> (Vec<Json>, usize) {
    let modules = health
        .get("modules")
        .and_then(Json::as_array)
        .unwrap_or(&[]);
    let mut out = Vec::new();
    let mut total = 0usize;
    for module in modules {
        let name = jstr(module.get("name"));
        let online = jbool(module.get("online"));
        let dtcs_raw = module
            .get("dtcs")
            .and_then(Json::as_array)
            .unwrap_or(&[]);
        let dtcs: Vec<Json> = dtcs_raw
            .iter()
            .map(|item| enrich_dtc(db, brand_query, item))
            .collect();
        total += dtcs.len();
        out.push(obj(vec![
            ("name", s(&name)),
            ("name_tr", s(module_title_tr(&name))),
            ("online", b(online)),
            ("fault_count", n(dtcs.len() as f64)),
            ("dtcs", Json::Array(dtcs)),
        ]));
    }
    (out, total)
}

fn obd_codes(health: &Json, key: &str) -> Json {
    let codes: Vec<Json> = health
        .get("obd")
        .and_then(|obd| obd.get(key))
        .and_then(Json::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    s(item
                        .get("code")
                        .and_then(Json::as_str)
                        .unwrap_or(""))
                })
                .collect()
        })
        .unwrap_or_default();
    Json::Array(codes)
}

fn api_dtcs(base: &Parsed, query: &[(String, String)]) -> (u16, String) {
    let selection = match selection_from_query(query) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let health = match health_json(base, selection.profile_id()) {
        Ok(health) => health,
        Err(error) => {
            return err_extra(
                200,
                &format!("Arıza okuma başarısız: {error}"),
                vec![("vehicle_verified", b(false))],
            )
        }
    };
    let db = open_db_opt(base);
    let (modules, total_faults) =
        module_dtcs_from_health(&health, db.as_ref(), selection.brand_id());
    let vin = vehicle_vin_from_health(&health, &selection.vin);
    let allowed = base.mode.allows(0x14);
    let clear_label = match base.mode {
        SafetyMode::Simulation => "Simülasyon — Yedekli Silme Aktif",
        SafetyMode::RealReadOnly => "Salt Okunur — Silme Kapalı",
        SafetyMode::RealClearDtc => "Arıza Silme Modu — Yedekli Silme Aktif",
        SafetyMode::RealWrite => "Servis Yazma Modu — Yedekli Silme Aktif",
    };
    let mut fields = vec![
        ("vehicle_verified".to_string(), b(false)),
        ("mode".to_string(), s(base.mode.as_str())),
        (
            "brand".to_string(),
            obj(vec![
                ("id", s(selection.brand_id())),
                ("name_tr", s(selection.brand_name_tr())),
                ("profile", s(selection.profile_id())),
            ]),
        ),
        (
            "preset".to_string(),
            selection.preset_id().map(s).unwrap_or(Json::Null),
        ),
        (
            "vehicle".to_string(),
            obj(vec![
                ("vin", s(&vin)),
                ("title_tr", s(&selection.title_tr)),
            ]),
        ),
        ("total_faults".to_string(), n(total_faults as f64)),
        ("modules".to_string(), Json::Array(modules)),
        (
            "obd_extra".to_string(),
            obj(vec![
                ("stored_dtcs", obd_codes(&health, "stored_dtcs")),
                ("pending_dtcs", obd_codes(&health, "pending_dtcs")),
                ("permanent_dtcs", obd_codes(&health, "permanent_dtcs")),
            ]),
        ),
        (
            "clear".to_string(),
            obj(vec![
                ("allowed", b(allowed)),
                ("label_tr", s(clear_label)),
                ("requires_backup", b(true)),
            ]),
        ),
    ];
    let mut out = vec![("ok".to_string(), Json::Bool(true))];
    out.append(&mut fields);
    (200, json::stringify(&Json::Object(out)))
}

fn api_dtc_backup(base: &Parsed, value: &Json) -> (u16, String) {
    let selection = match selection_from_body(value) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let health = match health_json(base, selection.profile_id()) {
        Ok(health) => health,
        Err(error) => {
            return err_extra(
                200,
                &format!("Yedek için arıza okuma başarısız: {error}"),
                vec![("vehicle_verified", b(false))],
            )
        }
    };
    let db = open_db_opt(base);
    let modules = health
        .get("modules")
        .and_then(Json::as_array)
        .unwrap_or(&[]);
    let mut entries: Vec<DtcClearEntry> = Vec::new();
    for module in modules {
        let module_name = jstr(module.get("name"));
        for dtc_item in module
            .get("dtcs")
            .and_then(Json::as_array)
            .unwrap_or(&[])
        {
            let enriched = enrich_dtc(db.as_ref(), selection.brand_id(), dtc_item);
            let code = jstr(enriched.get("code"));
            if code.trim().is_empty() {
                continue;
            }
            entries.push(DtcClearEntry::new(
                code,
                jstr(enriched.get("status")),
                format!("module={module_name}"),
            ));
        }
    }
    if entries.is_empty() {
        return err_extra(
            200,
            "Silinecek arıza kodu bulunamadı.",
            vec![("vehicle_verified", b(false))],
        );
    }
    let vin = vehicle_vin_from_health(&health, &selection.vin);
    let backup_dir = Path::new(&base.backup_dir);
    let (path, record) = match clear_backup::write_clear_backup(
        backup_dir,
        selection.profile_id(),
        "Tüm Modüller / All ECUs",
        Some(0),
        "uds",
        &vin,
        entries,
    ) {
        Ok(result) => result,
        Err(error) => {
            return err_json(500, &format!("yedek yazılamadı: {error}"));
        }
    };
    let backup_file = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    let entries_json: Vec<Json> = record
        .dtcs
        .iter()
        .map(|entry| {
            obj(vec![
                ("code", s(&entry.code)),
                ("status", s(&entry.status)),
                ("extra", s(&entry.extra)),
            ])
        })
        .collect();
    ok_json(vec![
        ("vehicle_verified", b(false)),
        ("backup_file", s(&backup_file)),
        ("backup_path", s(&path.to_string_lossy())),
        ("backup_sha256", s(record.checksum_hex())),
        ("count", n(record.dtcs.len() as f64)),
        ("entries", Json::Array(entries_json)),
        ("brand", s(selection.profile_id())),
        ("vin", s(&vin)),
        ("message_tr", s("Yedek alındı. SHA-256 özetini onaylayın.")),
    ])
}

fn is_safe_backup_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 180
        && name.ends_with(".json")
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.contains(':')
        && !name.contains('\0')
        && !name.chars().any(char::is_control)
}

fn api_dtc_clear(base: &Parsed, value: &Json) -> (u16, String) {
    let selection = match selection_from_body(value) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    if !jbool(value.get("confirm")) {
        return err_json(400, "SHA-256 yedek onayı gerekli (confirm:true)");
    }
    let backup_file = jstr(value.get("backup_file"));
    let backup_sha = jstr(value.get("backup_sha256")).to_ascii_lowercase();
    if !is_safe_backup_file_name(&backup_file) {
        return err_json(400, "invalid backup_file: must be a plain .json filename inside the backups directory");
    }
    if backup_sha.len() != 64 || !backup_sha.bytes().all(|c| c.is_ascii_hexdigit()) {
        return err_json(400, "backup_sha256 must be a 64-character hex SHA-256 digest");
    }
    let path = Path::new(&base.backup_dir).join(&backup_file);
    let record = match DtcClearBackup::from_file(&path) {
        Ok(record) => record,
        Err(error) => {
            return err_json(
                400,
                &format!("yedek dosyası doğrulanamadı: {error}"),
            )
        }
    };
    if let Err(error) = record.validate() {
        return err_json(400, &format!("yedek doğrulama hatası: {error}"));
    }
    if record.checksum_hex().to_ascii_lowercase() != backup_sha {
        return err_json(
            400,
            "SHA-256 özeti yedek dosyasıyla eşleşmiyor; silme reddedildi",
        );
    }
    if record.brand != selection.profile_id() && record.brand != selection.brand_id() {
        return err_json(400, "yedek farklı bir marka/araca ait");
    }
    match run_command_json(
        base,
        vec![
            "clear-dtc".to_string(),
            selection.profile_id().to_string(),
            "0".to_string(),
        ],
        false,
    ) {
        Ok(result) => ok_json(vec![
            ("cleared", b(true)),
            ("vehicle_verified", b(false)),
            ("mode", s(base.mode.as_str())),
            ("brand", s(selection.profile_id())),
            ("backup_file", s(&backup_file)),
            ("backup_sha256", s(&backup_sha)),
            ("backup_path", s(&path.to_string_lossy())),
            ("result", result),
            (
                "message_tr",
                s("Arıza kodları SHA-256 yedek doğrulandıktan sonra silindi."),
            ),
        ]),
        Err(error) => {
            let blocked = error.contains("blocked");
            err_extra(
                200,
                &error,
                vec![
                    ("blocked", b(blocked)),
                    ("vehicle_verified", b(false)),
                    ("mode", s(base.mode.as_str())),
                    ("backup_sha256", s(&backup_sha)),
                ],
            )
        }
    }
}

fn validate_preflight(
    value: &Json,
    require_cable: bool,
) -> Result<(f64, String), String> {
    let Some(preflight) = value.get("preflight") else {
        return Err(
            "Ön kontrol onayları eksik: preflight zorunlu (Kontak Açık, Motor Kapalı, Akü Voltajı ≥ 11.8 V, Aday Onayı)".to_string(),
        );
    };
    let kontak = jbool(preflight.get("kontak_acik"));
    let motor = jbool(preflight.get("motor_kapali"));
    let aday = jbool(preflight.get("aday_onay"));
    let voltage = preflight
        .get("aku_voltaji")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let cable = preflight
        .get("kablo_rengi")
        .and_then(Json::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let mut missing = Vec::new();
    if !kontak {
        missing.push("Kontak Açık (KOEO)");
    }
    if !motor {
        missing.push("Motor Kapalı");
    }
    if !(voltage.is_finite() && voltage >= 11.8) {
        missing.push("Akü Voltajı ≥ 11.8 V");
    }
    if !aday {
        missing.push("Aday Onayı (vehicle_verified:false aday uyarısı)");
    }
    if require_cable && cable.is_empty() {
        missing.push("Kablo Rengi seçimi");
    }
    if !missing.is_empty() {
        return Err(format!(
            "Ön kontrol onayları eksik: {}",
            missing.join(", ")
        ));
    }
    if cable.len() > 80 || voltage > 30.0 {
        return Err("Ön kontrol değerleri geçersiz (kablo/voltaj aralığı)".to_string());
    }
    Ok((voltage, cable))
}

fn api_service_run(base: &Parsed, value: &Json) -> (u16, String) {
    let selection = match selection_from_body(value) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let function_id = jstr(value.get("function_id"));
    let Some(func) = functions::by_id(&function_id) else {
        return err_json(
            400,
            &format!("unknown service function '{function_id}'"),
        );
    };
    let action = match optional_string_field(value, "action") {
        Ok(Some(raw)) => match FunctionAction::parse(raw) {
            Some(action) => action,
            None => {
                return err_json(
                    400,
                    &format!("unknown function action '{raw}' (run|start|stop|status)"),
                )
            }
        },
        Ok(None) => FunctionAction::Run,
        Err(err) => return err,
    };
    if let Err(error) = validate_preflight(value, true) {
        return err_extra(
            400,
            &error,
            vec![
                ("preflight_required", b(true)),
                ("vehicle_verified", b(false)),
            ],
        );
    }
    if functions::resolve_ecu_index(selection.profile, func.role).is_none() {
        return err_extra(
            400,
            &format!(
                "Bu servis fonksiyonu {} profili için uygun değil ({} ECU bulunamadı)",
                selection.profile.id,
                func.role.as_str()
            ),
            vec![("vehicle_verified", b(false))],
        );
    }
    let title_tr = service_tr(&function_id)
        .map(|entry| entry.title_tr)
        .unwrap_or(func.name);
    match run_command_json(
        base,
        vec![
            "function".to_string(),
            selection.profile_id().to_string(),
            function_id.clone(),
            action.as_str().to_string(),
        ],
        false,
    ) {
        Ok(result) => {
            let status = result
                .get("status")
                .and_then(Json::as_u32)
                .unwrap_or(0);
            let status_name = jstr(result.get("status_name"));
            let status_tr = match status {
                2 => "Tamamlandı",
                1 => "Devam Ediyor",
                0 => "Bekliyor",
                _ => "Bilinmiyor",
            };
            let recommended = functions::for_brand(selection.profile_id())
                .iter()
                .any(|item| item.id == func.id);
            let suffix = if base.mode == SafetyMode::Simulation {
                " (simülasyon)"
            } else {
                ""
            };
            ok_json(vec![
                ("vehicle_verified", b(false)),
                ("mode", s(base.mode.as_str())),
                ("brand", s(selection.profile_id())),
                (
                    "preset",
                    selection.preset_id().map(s).unwrap_or(Json::Null),
                ),
                ("function_id", s(func.id)),
                ("title_tr", s(title_tr)),
                ("status", n(f64::from(status))),
                ("status_name", s(&status_name)),
                ("status_tr", s(status_tr)),
                ("action", s(action.as_str())),
                (
                    "routine_id",
                    result
                        .get("routine_id")
                        .cloned()
                        .unwrap_or_else(|| s(&format!("0x{:04X}", func.routine_id))),
                ),
                (
                    "ecu_name",
                    result
                        .get("ecu_name")
                        .cloned()
                        .unwrap_or(Json::Null),
                ),
                ("preflight_accepted", b(true)),
                ("recommended", b(recommended)),
                (
                    "message_tr",
                    s(&format!("{title_tr} tamamlandı{suffix}.")),
                ),
                ("result", result),
            ])
        }
        Err(error) => {
            let blocked = error.contains("blocked");
            err_extra(
                200,
                &error,
                vec![
                    ("blocked", b(blocked)),
                    ("vehicle_verified", b(false)),
                    ("mode", s(base.mode.as_str())),
                    ("function_id", s(func.id)),
                    ("title_tr", s(title_tr)),
                ],
            )
        }
    }
}

fn api_live_search(base: &Parsed, query: &[(String, String)]) -> (u16, String) {
    let selection = match selection_from_query(query) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let q = qget(query, "q").unwrap_or("").trim().to_string();
    let limit = qget(query, "limit")
        .and_then(|raw| raw.parse::<usize>().ok())
        .unwrap_or(25)
        .clamp(1, 50);
    let db = open_db_opt(base);
    let Some(db) = db else {
        return ok_json(vec![
            ("vehicle_verified", b(false)),
            ("brand", s(selection.brand_id())),
            ("q", s(&q)),
            ("count", n(0.0)),
            ("results", Json::Array(Vec::new())),
            ("db_available", b(false)),
            ("stale_data_warning", Json::Null),
        ]);
    };
    if q.is_empty() {
        return ok_json(vec![
            ("vehicle_verified", b(false)),
            ("brand", s(selection.brand_id())),
            ("q", s("")),
            ("count", n(0.0)),
            ("results", Json::Array(Vec::new())),
            ("db_available", b(true)),
            (
                "hint_tr",
                s("Aramak için PID/DID kodu veya ad yazın (örn. F190, 2001, sıcaklık)"),
            ),
            ("stale_data_warning", stale_warning_for_job(&db, base)),
        ]);
    }
    let rows = db
        .live_dids_for_brand(selection.brand_id(), &q, limit)
        .unwrap_or_default();
    let results: Vec<Json> = rows.iter().map(|row| row.to_json()).collect();
    ok_json(vec![
        ("vehicle_verified", b(false)),
        ("brand", s(selection.brand_id())),
        ("q", s(&q)),
        ("count", n(results.len() as f64)),
        ("results", Json::Array(results)),
        ("db_available", b(true)),
        ("stale_data_warning", stale_warning_for_job(&db, base)),
    ])
}

fn decode_hex_string(raw: &str) -> Result<Vec<u8>, String> {
    let digits = raw.trim();
    if digits.is_empty() || !digits.len().is_multiple_of(2) {
        return Err("invalid hex".to_string());
    }
    let bytes = digits.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let hi = (pair[0] as char)
            .to_digit(16)
            .ok_or_else(|| "invalid hex".to_string())?;
        let lo = (pair[1] as char)
            .to_digit(16)
            .ok_or_else(|| "invalid hex".to_string())?;
        out.push(((hi << 4) | lo) as u8);
    }
    Ok(out)
}

fn api_live_read(base: &Parsed, value: &Json) -> (u16, String) {
    let selection = match selection_from_body(value) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let query = match optional_string_field(value, "query") {
        Ok(Some(q)) if !q.trim().is_empty() => q.trim().to_string(),
        Ok(_) => return err_json(400, "query alanı zorunlu (örn. F190 veya 2001)"),
        Err(err) => return err,
    };
    match run_command_json(
        base,
        vec![
            "live-db".to_string(),
            selection.brand_id().to_string(),
            query.clone(),
            "1".to_string(),
        ],
        false,
    ) {
        Ok(result) => {
            let mut text = result.get("text").cloned().unwrap_or(Json::Null);
            // Present the VIN as readable ASCII when F190's bytes formula
            // would otherwise surface only hex in the mechanic-facing UI.
            if result.get("did").and_then(Json::as_str) == Some("0xF190") {
                if let Some(raw) = result.get("raw").and_then(Json::as_str) {
                    if let Ok(bytes) = decode_hex_string(raw) {
                        let ascii: String = bytes
                            .iter()
                            .copied()
                            .filter(|b| *b >= 0x20 && *b < 0x7F)
                            .map(char::from)
                            .collect();
                        if ascii.len() >= 8 && ascii.len() == bytes.len() {
                            text = s(&ascii);
                        }
                    }
                }
            }
            ok_json(vec![
                ("vehicle_verified", b(false)),
                ("mode", s(base.mode.as_str())),
                ("brand", s(selection.brand_id())),
                ("query", s(&query)),
                (
                    "name",
                    result.get("name").cloned().unwrap_or(Json::Null),
                ),
                (
                    "identifier",
                    result.get("identifier").cloned().unwrap_or(Json::Null),
                ),
                ("did", result.get("did").cloned().unwrap_or(Json::Null)),
                (
                    "protocol",
                    result.get("protocol").cloned().unwrap_or(Json::Null),
                ),
                (
                    "unit",
                    result.get("unit").cloned().unwrap_or(Json::Null),
                ),
                (
                    "formula",
                    result.get("formula").cloned().unwrap_or(Json::Null),
                ),
                (
                    "value",
                    result.get("value").cloned().unwrap_or(Json::Null),
                ),
                ("text", text),
                (
                    "raw",
                    result.get("raw").cloned().unwrap_or(Json::Null),
                ),
                (
                    "ecu_name",
                    result.get("ecu_name").cloned().unwrap_or(Json::Null),
                ),
                ("result", result),
            ])
        }
        Err(error) => err_extra(
            200,
            &error,
            vec![
                ("vehicle_verified", b(false)),
                (
                    "hint_tr",
                    s("İpucu: Simülasyonda F190 (VIN), renault 2001, vag 2003 gibi DID'ler yanıt verir; OBD grafikleri her zaman çalışır."),
                ),
            ],
        ),
    }
}

fn api_live_sample(base: &Parsed, query: &[(String, String)]) -> (u16, String) {
    let selection = match selection_from_query(query) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let raw_pids = qget(query, "pids").unwrap_or("0C,05,0D,11,04,42");
    let mut pids = Vec::new();
    for part in raw_pids.split(',') {
        let Some(pid) = parse_pid_hex(part) else {
            return err_json(
                400,
                &format!("invalid PID '{part}' (expected 2-digit hex)"),
            );
        };
        pids.push(format!("{pid:02X}"));
    }
    if pids.is_empty() || pids.len() > 12 {
        return err_json(400, "pids must contain 1..=12 comma-separated hex PIDs");
    }
    // Read battery voltage (PID 0x42) first so the simulator's deterministic
    // 12-sample battery profile reports its resting 12.6 V stage on each
    // single-sample UI poll (rather than the cranking dip stage).
    if pids.iter().any(|pid| pid == "42") {
        let mut ordered = vec!["42".to_string()];
        ordered.extend(pids.into_iter().filter(|pid| pid != "42"));
        pids = ordered;
    }
    let pid_list = pids.join(",");
    match run_command_json(
        base,
        vec![
            "obd-live".to_string(),
            selection.profile_id().to_string(),
            pid_list,
            "1".to_string(),
        ],
        false,
    ) {
        Ok(result) => {
            let sample = result
                .get("samples")
                .and_then(Json::as_array)
                .and_then(|samples| samples.first());
            let t_ms = sample
                .and_then(|sample| sample.get("t_ms"))
                .cloned()
                .unwrap_or(Json::Null);
            let raw_readings = sample
                .and_then(|sample| sample.get("readings"))
                .and_then(Json::as_array)
                .unwrap_or(&[]);
            let mut readings = Vec::new();
            for reading in raw_readings {
                let pid_hex = jstr(reading.get("pid"));
                let pid = parse_pid_hex(&pid_hex);
                let (key, name_tr, unit_tr) = match pid.and_then(pid_tr_info) {
                    Some((key, name, unit)) => (key.to_string(), name.to_string(), unit.to_string()),
                    None => (
                        format!("pid_{pid_hex}"),
                        jstr(reading.get("name")),
                        jstr(reading.get("unit")),
                    ),
                };
                let value = reading.get("value").cloned().unwrap_or(Json::Null);
                let text = match jnum(reading.get("value")) {
                    Some(number) => format!("{} {}", fmt_num(number), unit_tr),
                    None => jstr(reading.get("text")),
                };
                readings.push(obj(vec![
                    ("pid", s(&pid_hex)),
                    ("key", s(&key)),
                    ("name", s(&name_tr)),
                    ("name_en", s(&jstr(reading.get("name")))),
                    ("value", value),
                    ("unit", s(&unit_tr)),
                    ("text", s(&text)),
                ]));
            }
            let telemetry = telemetry_from_readings(&readings);
            ok_json(vec![
                ("vehicle_verified", b(false)),
                ("mode", s(base.mode.as_str())),
                ("brand", s(selection.brand_id())),
                (
                    "preset",
                    selection.preset_id().map(s).unwrap_or(Json::Null),
                ),
                ("t_ms", t_ms),
                ("readings", Json::Array(readings)),
                ("telemetry", telemetry),
            ])
        }
        Err(error) => err_extra(
            200,
            &format!("Canlı örnekleme başarısız: {error}"),
            vec![("vehicle_verified", b(false))],
        ),
    }
}

fn api_live_record(base: &Parsed, value: &Json) -> (u16, String) {
    let selection = match selection_from_body(value) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let Some(samples) = value.get("samples").and_then(Json::as_array) else {
        return err_json(400, "samples array is required");
    };
    if samples.is_empty() || samples.len() > 5000 {
        return err_json(400, "samples must contain 1..=5000 entries");
    }
    for sample in samples {
        if sample.as_object().is_none() {
            return err_json(400, "samples entries must be JSON objects");
        }
    }
    let file_name = format!(
        "usta-canli-kayit-{}-{}.jsonl",
        selection.brand_id(),
        now_ms()
    );
    let report_dir = Path::new(&base.report_dir);
    if let Err(err) = fs::create_dir_all(report_dir) {
        return err_json(500, &format!("kayıt klasörü oluşturulamadı: {err}"));
    }
    let path = report_dir.join(&file_name);
    let mut body = String::new();
    for sample in samples {
        body.push_str(&json::stringify(sample));
        body.push('\n');
    }
    if let Err(err) = fs::write(&path, body.as_bytes()) {
        return err_json(500, &format!("kayıt yazılamadı: {err}"));
    }
    ok_json(vec![
        ("vehicle_verified", b(false)),
        ("file", s(&file_name)),
        ("path", s(&path.to_string_lossy())),
        ("count", n(samples.len() as f64)),
        (
            "message_tr",
            s(&format!(
                "Canlı veri kaydı kaydedildi: {} ({} örnek)",
                file_name,
                samples.len()
            )),
        ),
    ])
}

fn proxi_matches(row: &openlaunch_core::unified_db::ProxiRow, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {} {} {} {} {}",
        row.identifier,
        row.kind,
        row.feature.as_deref().unwrap_or(""),
        row.values_json,
        row.notes.as_deref().unwrap_or(""),
        row.platform,
        row.byte_index.map(|b| b.to_string()).unwrap_or_default()
    )
    .to_ascii_lowercase();
    haystack.contains(needle)
}

fn api_proxi(base: &Parsed, query: &[(String, String)]) -> (u16, String) {
    let selection = match selection_from_query(query) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let q = qget(query, "q").unwrap_or("").trim().to_ascii_lowercase();
    let limit = qget(query, "limit")
        .and_then(|raw| raw.parse::<usize>().ok())
        .unwrap_or(50)
        .clamp(1, 100);
    let Some(db) = open_db_opt(base) else {
        return ok_json(vec![
            ("vehicle_verified", b(false)),
            ("brand", s(selection.brand_id())),
            ("q", s(&q)),
            ("total", n(0.0)),
            ("count", n(0.0)),
            ("rows", Json::Array(Vec::new())),
            ("db_available", b(false)),
        ]);
    };
    let rows = db
        .proxi_for_brand(None, Some(selection.brand_id()))
        .unwrap_or_default();
    let total = rows.len();
    let filtered: Vec<Json> = rows
        .iter()
        .filter(|row| proxi_matches(row, &q))
        .take(limit)
        .map(|row| row.to_json())
        .collect();
    ok_json(vec![
        ("vehicle_verified", b(false)),
        ("brand", s(selection.brand_id())),
        ("q", s(&q)),
        ("total", n(total as f64)),
        ("count", n(filtered.len() as f64)),
        ("rows", Json::Array(filtered)),
        ("db_available", b(true)),
        ("stale_data_warning", stale_warning_for_job(&db, base)),
    ])
}

fn api_proxi_backup(base: &Parsed, value: &Json) -> (u16, String) {
    let selection = match selection_from_body(value) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let result = match run_command_json(
        base,
        vec![
            "read-did".to_string(),
            selection.profile_id().to_string(),
            "0".to_string(),
            "F199".to_string(),
        ],
        false,
    ) {
        Ok(result) => result,
        Err(error) => {
            return err_extra(
                200,
                &format!("Kodlama yedeği okunamadı: {error}"),
                vec![("vehicle_verified", b(false))],
            )
        }
    };
    let current_hex = jstr(result.get("data"));
    let ecu = jstr(result.get("ecu"));
    let body = obj(vec![
        ("kind", s("usta_proxi_backup")),
        ("version", n(1.0)),
        ("created_utc", n(now_ms() as f64)),
        ("brand", s(selection.profile_id())),
        ("selected_brand", s(selection.brand_id())),
        ("ecu", s(&ecu)),
        ("vin", s(&selection.vin)),
        ("did", s("F199")),
        ("current_hex", s(&current_hex)),
        ("vehicle_verified", b(false)),
    ]);
    let body_text = json::stringify(&body);
    let digest = sha256_hex(body_text.as_bytes());
    let record = obj(vec![
        ("kind", s("usta_proxi_backup")),
        ("version", n(1.0)),
        ("created_utc", body.get("created_utc").cloned().unwrap_or(Json::Null)),
        ("brand", s(selection.profile_id())),
        ("selected_brand", s(selection.brand_id())),
        ("ecu", s(&ecu)),
        ("vin", s(&selection.vin)),
        ("did", s("F199")),
        ("current_hex", s(&current_hex)),
        ("vehicle_verified", b(false)),
        ("sha256", s(&digest)),
    ]);
    let backup_dir = Path::new(&base.backup_dir);
    if let Err(err) = fs::create_dir_all(backup_dir) {
        return err_json(
            500,
            &format!("yedek klasörü oluşturulamadı: {err}"),
        );
    }
    let stem = format!(
        "usta_proxi_backup_{}_{}",
        selection.profile_id(),
        now_ms()
    );
    let mut path = backup_dir.join(format!("{stem}.json"));
    let mut suffix = 1u32;
    while path.exists() {
        path = backup_dir.join(format!("{stem}_{suffix}.json"));
        suffix += 1;
    }
    let text = json::stringify(&record);
    let tmp = backup_dir.join(format!(
        ".{}.{}.tmp",
        path.file_stem().and_then(|s| s.to_str()).unwrap_or("backup"),
        std::process::id()
    ));
    if let Err(err) = fs::write(&tmp, text.as_bytes()).and_then(|_| fs::rename(&tmp, &path)) {
        let _ = fs::remove_file(&tmp);
        return err_json(500, &format!("yedek yazılamadı: {err}"));
    }
    let backup_file = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    ok_json(vec![
        ("vehicle_verified", b(false)),
        ("brand", s(selection.brand_id())),
        ("profile", s(selection.profile_id())),
        ("backup_file", s(&backup_file)),
        ("backup_path", s(&path.to_string_lossy())),
        ("backup_sha256", s(&digest)),
        ("did", s("F199")),
        ("current_hex", s(&current_hex)),
        ("vin", s(&selection.vin)),
        ("message_tr", s("PROXI/kodlama yedeği alındı (SHA-256).")),
    ])
}

fn verify_proxi_backup(
    backup_dir: &Path,
    backup_file: &str,
    expected_sha: &str,
    profile_id: &str,
    selected_brand: &str,
) -> Result<(), String> {
    if !is_safe_backup_file_name(backup_file) {
        return Err("invalid backup_file: must be a plain .json filename inside the backups directory".to_string());
    }
    if expected_sha.len() != 64 || !expected_sha.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("backup_sha256 must be a 64-character hex SHA-256 digest".to_string());
    }
    let path = backup_dir.join(backup_file);
    let text = fs::read_to_string(&path)
        .map_err(|err| format!("yedek dosyası okunamadı: {err}"))?;
    let parsed = json::parse(&text).map_err(|err| format!("yedek JSON geçersiz: {err}"))?;
    let Some(entries) = parsed.as_object() else {
        return Err("yedek JSON nesnesi değil".to_string());
    };
    if entries
        .iter()
        .find(|(key, _)| key == "kind")
        .and_then(|(_, value)| value.as_str())
        != Some("usta_proxi_backup")
    {
        return Err("yedek türü usta_proxi_backup değil".to_string());
    }
    let brand = entries
        .iter()
        .find(|(key, _)| key == "brand")
        .and_then(|(_, value)| value.as_str())
        .unwrap_or("");
    let selected = entries
        .iter()
        .find(|(key, _)| key == "selected_brand")
        .and_then(|(_, value)| value.as_str())
        .unwrap_or("");
    if brand != profile_id && selected != selected_brand {
        return Err("yedek farklı bir marka/araca ait".to_string());
    }
    let stored = entries
        .iter()
        .find(|(key, _)| key == "sha256")
        .and_then(|(_, value)| value.as_str())
        .unwrap_or("");
    let body_entries: Vec<(String, Json)> = entries
        .iter()
        .filter(|(key, _)| key != "sha256")
        .cloned()
        .collect();
    let computed = sha256_hex(json::stringify(&Json::Object(body_entries)).as_bytes());
    if !stored.eq_ignore_ascii_case(expected_sha)
        || !computed.eq_ignore_ascii_case(expected_sha)
    {
        return Err("SHA-256 özeti yedek dosyasıyla eşleşmiyor; kodlama reddedildi".to_string());
    }
    Ok(())
}

fn api_proxi_apply(base: &Parsed, value: &Json) -> (u16, String) {
    let selection = match selection_from_body(value) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    if !jbool(value.get("onay")) {
        return err_json(400, "Kodlama onayı gerekli (onay:true)");
    }
    let data_hex = match optional_string_field(value, "data_hex") {
        Ok(Some(raw)) => raw.trim().trim_start_matches("0x").trim_start_matches("0X").to_ascii_uppercase(),
        Ok(None) => return err_json(400, "data_hex alanı zorunlu"),
        Err(err) => return err,
    };
    if data_hex.is_empty()
        || data_hex.len() % 2 != 0
        || data_hex.len() > 64
        || !data_hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return err_json(400, "data_hex 1..=32 baytlık çift uzunlukta hex olmalı");
    }
    if let Err(error) = validate_preflight(value, false) {
        return err_extra(
            400,
            &error,
            vec![
                ("preflight_required", b(true)),
                ("vehicle_verified", b(false)),
            ],
        );
    }
    let backup_file = jstr(value.get("backup_file"));
    let backup_sha = jstr(value.get("backup_sha256")).to_ascii_lowercase();
    if let Err(error) = verify_proxi_backup(
        Path::new(&base.backup_dir),
        &backup_file,
        &backup_sha,
        selection.profile_id(),
        selection.brand_id(),
    ) {
        return err_json(400, &error);
    }
    match run_command_json(
        base,
        vec![
            "write-did".to_string(),
            selection.profile_id().to_string(),
            "0".to_string(),
            "F199".to_string(),
            data_hex.clone(),
        ],
        false,
    ) {
        Ok(result) => ok_json(vec![
            ("applied", b(true)),
            ("vehicle_verified", b(false)),
            ("mode", s(base.mode.as_str())),
            ("brand", s(selection.profile_id())),
            ("did", s("0xF199")),
            ("backup_file", s(&backup_file)),
            ("backup_sha256", s(&backup_sha)),
            ("data_hex", s(&data_hex)),
            ("result", result),
            (
                "message_tr",
                s("Aday kodlama yedek doğrulandıktan sonra uygulandı."),
            ),
        ]),
        Err(error) => {
            let blocked = error.contains("blocked");
            err_extra(
                200,
                &error,
                vec![
                    ("blocked", b(blocked)),
                    ("vehicle_verified", b(false)),
                    ("mode", s(base.mode.as_str())),
                    ("backup_file", s(&backup_file)),
                    ("backup_sha256", s(&backup_sha)),
                ],
            )
        }
    }
}

const DEMO_CANDUMP: &str = "\
# OpenLaunch Usta Delphi Y-kablo pasif demo yakalamasi (zero TX)\n\
(1700000000.100000) can0 7E0#0322F190\n\
(1700000000.105000) can0 7E8#0562F1905742\n\
(1700000000.200000) can0 7E0#03220001\n\
(1700000000.205000) can0 7E8#046220010BB8\n\
(1700000000.300000) can0 7E0#041902FF00\n\
(1700000000.310000) can0 7E8#075902FF03010109\n\
(1700000000.400000) can0 7E0#043101FF00\n\
(1700000000.410000) can0 7E8#057101FF0002\n\
(1700000000.500000) can0 7E0#042EF19901\n\
(1700000000.510000) can0 7E8#036EF199\n\
(1700000000.600000) can0 7E0#03240100\n\
(1700000000.610000) can0 7E8#0154\n";

fn api_sniff_learn(base: &Parsed, value: &Json) -> (u16, String) {
    let demo = jbool(value.get("demo"));
    let candump_text = optional_string_field(value, "candump")
        .ok()
        .flatten()
        .unwrap_or("")
        .to_string();
    if !demo && candump_text.trim().is_empty() {
        return err_json(400, "demo:true veya candump metni gerekli");
    }
    if candump_text.len() > 262_144 {
        return err_json(400, "candump metni çok büyük (max 256 KB)");
    }
    let tool_raw = optional_string_field(value, "tool")
        .ok()
        .flatten()
        .unwrap_or("delphi_ds150e");
    let tool: String = tool_raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(32)
        .collect();
    let tool = if tool.is_empty() {
        "delphi_ds150e".to_string()
    } else {
        tool
    };
    let label_raw = optional_string_field(value, "label")
        .ok()
        .flatten()
        .unwrap_or("usta-demo");
    let label: String = label_raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    let label = if label.is_empty() {
        "usta-demo".to_string()
    } else {
        label
    };
    let base_tmp = std::env::temp_dir().join("opencode");
    let counter = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = base_tmp.join(format!("usta-sniff-{}-{counter}", std::process::id()));
    if let Err(err) = fs::create_dir_all(&dir) {
        return err_json(500, &format!("geçici klasör oluşturulamadı: {err}"));
    }
    let candump_path = dir.join("capture.candump");
    let content = if candump_text.trim().is_empty() {
        DEMO_CANDUMP
    } else {
        &candump_text
    };
    if let Err(err) = fs::write(&candump_path, content.as_bytes()) {
        return err_json(500, &format!("geçici replay yazılamadı: {err}"));
    }
    let learned_db = dir.join("learned_overlay.sqlite");
    let mut parsed = base.clone();
    parsed.args = vec!["sniff-learn".to_string()];
    parsed.replay = Some(candump_path.to_string_lossy().into_owned());
    parsed.tool = Some(tool.clone());
    parsed.label = Some(label.clone());
    parsed.learned_db = Some(learned_db.to_string_lossy().into_owned());
    parsed.can = None;
    parsed.slcan = None;
    parsed.elm = None;
    parsed.doip = None;
    parsed.enet = None;
    parsed.j2534 = None;
    parsed.kline = None;
    parsed.duration_ms = None;
    parsed.max_frames = None;
    parsed.html = None;
    parsed.from_db = false;
    match run_parsed_json(parsed) {
        Ok(result) => {
            let summary_tr = jstr(result.get("summary_tr"));
            let lesson_cards = vec![
                obj(vec![
                    ("title_tr", s("Öğrenilen ECU Çifti")),
                    (
                        "value_tr",
                        s(&format!(
                            "{} ECU çifti • {} çerçeve • {} ISO-TP mesaj",
                            result
                                .get("ecu_pairs")
                                .and_then(Json::as_array)
                                .map(|a| a.len())
                                .unwrap_or(0),
                            result.get("frames").and_then(Json::as_f64).unwrap_or(0.0),
                            result
                                .get("isotp_messages")
                                .and_then(Json::as_f64)
                                .unwrap_or(0.0)
                        )),
                    ),
                ]),
                obj(vec![
                    ("title_tr", s("Öğrenilen DID (0x62)")),
                    (
                        "value_tr",
                        s(&format!(
                            "{} DID okuma/yanıtı",
                            result
                                .get("dids")
                                .and_then(Json::as_array)
                                .map(|a| a.len())
                                .unwrap_or(0)
                        )),
                    ),
                ]),
                obj(vec![
                    ("title_tr", s("Öğrenilen DTC (0x59)")),
                    (
                        "value_tr",
                        s(&format!(
                            "{} DTC yanıtı",
                            result
                                .get("dtcs")
                                .and_then(Json::as_array)
                                .map(|a| a.len())
                                .unwrap_or(0)
                        )),
                    ),
                ]),
                obj(vec![
                    ("title_tr", s("Öğrenilen Rutin (0x31/0x71)")),
                    (
                        "value_tr",
                        s(&format!(
                            "{} rutin çağrısı",
                            result
                                .get("routines")
                                .and_then(Json::as_array)
                                .map(|a| a.len())
                                .unwrap_or(0)
                        )),
                    ),
                ]),
            ];
            ok_json(vec![
                ("vehicle_verified", b(false)),
                ("mode", s(base.mode.as_str())),
                ("listen_only", b(true)),
                ("zero_tx", b(true)),
                ("demo", b(demo)),
                ("summary_tr", s(&summary_tr)),
                ("lesson_cards", Json::Array(lesson_cards)),
                ("result", result),
            ])
        }
        Err(error) => err_extra(
            200,
            &format!("Sniff-Learn başarısız: {error}"),
            vec![("vehicle_verified", b(false))],
        ),
    }
}

fn api_doctor(base: &Parsed, query: &[(String, String)]) -> (u16, String) {
    let selection = match selection_from_query(query) {
        Ok(selection) => selection,
        Err(err) => return err,
    };
    let (doctor_report, probe_error) = match run_command_json(
        base,
        vec![
            "doctor".to_string(),
            selection.profile_id().to_string(),
        ],
        true,
    ) {
        Ok(output) => (
            output.get("report").cloned().unwrap_or(Json::Null),
            Json::Null,
        ),
        Err(error) => (Json::Null, s(&error)),
    };
    let cable_guide = doctor_report
        .get("cable_guide")
        .cloned()
        .unwrap_or_else(|| {
            openlaunch_core::adapter_doctor::cable_guide(
                selection.profile_id(),
                "genel",
                None,
            )
            .to_json()
        });
    let security_gate = doctor_report
        .get("security_gate")
        .cloned()
        .unwrap_or(Json::Null);
    let adapter_report = doctor_report
        .get("adapter")
        .cloned()
        .unwrap_or(Json::Null);
    ok_json(vec![
        ("vehicle_verified", b(false)),
        ("brand", s(selection.brand_id())),
        ("profile", s(selection.profile_id())),
        ("mode", s(base.mode.as_str())),
        ("doctor", doctor_report),
        ("adapter_report", adapter_report),
        ("probe_error", probe_error),
        ("ports", discover_ports_json()),
        ("adapter", adapter_json(base)),
        ("mes", mes_json()),
        ("cable_guide", cable_guide),
        ("security_gate", security_gate),
        (
            "message_tr",
            s("Kablo/Cihaz Doktoru hazır — salt-okunur teşhis (vehicle_verified:false)."),
        ),
    ])
}

// ---------------------------------------------------------------------------
// Turkish customer report HTML
// ---------------------------------------------------------------------------

fn format_utc(ms: u64) -> String {
    let total_secs = ms / 1000;
    let days = (total_secs / 86_400) as i64;
    let rem = total_secs % 86_400;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    // Howard Hinnant's civil_from_days algorithm (UTC, days since epoch).
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

fn render_customer_report(scan: &Json, selection: &Selection, base: &Parsed) -> String {
    let vehicle = scan.get("vehicle").cloned().unwrap_or(Json::Null);
    let vin = jstr(vehicle.get("vin"));
    let title = jstr(vehicle.get("title_tr"));
    let year = vehicle
        .get("year")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let fuel = jstr(vehicle.get("fuel_tr"));
    let mode_label = mode_label_tr(base.mode);
    let summary = scan.get("summary").cloned().unwrap_or(Json::Null);
    let overall_tr = jstr(summary.get("overall_tr"));
    let fault_count = summary
        .get("fault_count")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let modules_online = summary
        .get("modules_online")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let modules_total = summary
        .get("modules_total")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let telemetry = scan.get("telemetry").cloned().unwrap_or(Json::Null);
    let voltage = telemetry
        .get("voltage_v")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let rpm = telemetry
        .get("rpm")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let security_text = jstr(
        scan.get("security_warning")
            .and_then(|w| w.get("text_tr")),
    );
    let generated = format_utc(now_ms());
    let mut cards_html = String::new();
    if let Some(cards) = scan.get("cards").and_then(Json::as_array) {
        for card in cards {
            let card_title = jstr(card.get("title_tr"));
            let status_tr = jstr(card.get("status_tr"));
            let severity = jstr(card.get("severity"));
            let fault_count_card = card
                .get("fault_count")
                .and_then(Json::as_f64)
                .unwrap_or(0.0);
            cards_html.push_str(&format!(
                "<section class=\"card {}\"><h3>{} <span class=\"pill\">{}</span></h3>",
                escape_html(&severity),
                escape_html(&card_title),
                escape_html(&status_tr)
            ));
            if let Some(note) = card.get("note_tr").and_then(Json::as_str) {
                if !note.trim().is_empty() {
                    cards_html.push_str(&format!(
                        "<p class=\"small\">{}</p>",
                        escape_html(note)
                    ));
                }
            }
            if fault_count_card == 0.0 {
                cards_html.push_str("<p class=\"okline\">Arıza kaydı yok.</p>");
            } else if let Some(dtcs) = card.get("dtcs").and_then(Json::as_array) {
                for item in dtcs {
                    let code = jstr(item.get("code"));
                    let desc_tr = jstr(item.get("description_tr"));
                    let desc_en = jstr(item.get("description_en"));
                    cards_html.push_str(&format!(
                        "<div class=\"dtc\"><b>{}</b> — {} <span class=\"small\">({})</span>",
                        escape_html(&code),
                        escape_html(&desc_tr),
                        escape_html(&desc_en)
                    ));
                    if let Some(frames) = item.get("freeze_frame").and_then(Json::as_array) {
                        if !frames.is_empty() {
                            cards_html.push_str(
                                "<table class=\"ff\"><tr><th>Arıza Anı Değeri</th><th>Değer</th><th>Birim</th></tr>",
                            );
                            for frame in frames {
                                let name = jstr(frame.get("name"));
                                let text = jstr(frame.get("text"));
                                let unit = jstr(frame.get("unit"));
                                cards_html.push_str(&format!(
                                    "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                                    escape_html(&name),
                                    escape_html(&text),
                                    escape_html(&unit)
                                ));
                            }
                            cards_html.push_str("</table>");
                        }
                    }
                    cards_html.push_str("</div>");
                }
            }
            cards_html.push_str("</section>");
        }
    }
    let html = format!(
        "<!DOCTYPE html>\n<html lang=\"tr\"><head><meta charset=\"utf-8\">\
<title>OpenLaunch Usta — Müşteri Raporu — {title_esc}</title>\
<style>\
body{{font-family:system-ui,-apple-system,'Segoe UI',sans-serif;margin:22px;background:#f6f8fb;color:#111827;}}\
.wrap{{max-width:980px;margin:0 auto;background:#fff;border-radius:16px;padding:24px 28px;box-shadow:0 8px 30px rgba(0,0,0,.08);}}\
h1{{margin:0 0 4px;font-size:28px;color:#0b4f6c;}} h2{{margin-top:26px;font-size:20px;border-bottom:2px solid #e5e7eb;padding-bottom:6px;}}\
h3{{margin:0 0 6px;font-size:17px;display:flex;gap:10px;align-items:center;flex-wrap:wrap;}}\
.meta{{color:#4b5563;font-size:14px;margin-bottom:14px;}}\
.banner{{background:#fff7e6;border:2px solid #f59e0b;padding:10px 14px;border-radius:10px;margin:14px 0;font-weight:600;}}\
.grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(220px,1fr));gap:10px;margin:12px 0;}}\
.box{{background:#f3f6fa;border-radius:10px;padding:10px 12px;font-size:14px;}} .box b{{display:block;color:#374151;font-size:12px;text-transform:uppercase;letter-spacing:.04em;}}\
.card{{border:1px solid #e5e7eb;border-left:6px solid #94a3b8;border-radius:10px;padding:12px 14px;margin:10px 0;}}\
.card.fault{{border-left-color:#dc2626;background:#fff8f8;}} .card.ok{{border-left-color:#16a34a;background:#f7fdf9;}} .card.offline{{border-left-color:#9ca3af;background:#f9fafb;}}\
.pill{{font-size:12px;padding:2px 9px;border-radius:999px;background:#e5e7eb;color:#374151;font-weight:600;}}\
.dtc{{margin:8px 0 10px;padding:8px 10px;background:#fff;border:1px solid #e5e7eb;border-radius:8px;}} .small{{color:#6b7280;font-size:12px;}} .okline{{color:#15803d;font-size:14px;}}\
table.ff{{border-collapse:collapse;margin-top:6px;font-size:13px;width:100%;}} table.ff th,table.ff td{{border:1px solid #e5e7eb;padding:4px 8px;text-align:left;}} table.ff th{{background:#f3f4f6;}}\
.footer{{margin-top:24px;color:#6b7280;font-size:12px;border-top:1px solid #e5e7eb;padding-top:10px;}}\
@media print{{body{{background:#fff;margin:8mm;}} .wrap{{box-shadow:none;padding:0;}}}}\
</style></head><body><div class=\"wrap\">\
<h1>OpenLaunch Usta — Müşteri Raporu</h1>\
<div class=\"meta\">Rapor zamanı: {generated} &nbsp;•&nbsp; Güvenlik Modu: {mode_label_esc} &nbsp;•&nbsp; OpenLaunch-TR</div>\
<div class=\"banner\">Aday veri uyarısı: Bu rapordaki kayıtlar <b>vehicle_verified:false</b> olup gerçek araç/ECU üzerinde doğrulanmamıştır. Kesin teşhis için usta kontrolü gerekir.</div>\
<div class=\"grid\">\
<div class=\"box\"><b>Araç</b>{title_esc} ({year})</div>\
<div class=\"box\"><b>VIN</b><code>{vin_esc}</code></div>\
<div class=\"box\"><b>Yakıt</b>{fuel_esc}</div>\
<div class=\"box\"><b>Genel Durum</b>{overall_esc} — {fault_count:.0} arıza</div>\
<div class=\"box\"><b>Modül Durumu</b>{modules_online:.0} / {modules_total:.0} çevrimiçi</div>\
<div class=\"box\"><b>Akü Voltajı</b>{voltage:.1} V</div>\
<div class=\"box\"><b>Motor Devri</b>{rpm:.0} dev/dk</div>\
</div>\
<h2>Sistem Kontrol Kartları</h2>{cards_html}\
<h2>Güvenlik / Kablo Uyarısı</h2><p>{security_text_esc}</p>\
<p class=\"small\">MES A1-A6 renkli kablo seti: A1 Yeşil (ABS/EPS), A2 Kırmızı (Airbag), A3 Sarı (B-CAN gövde/gösterge/PROXI), A4 Mor (TPMS/EPB), A5 Mavi (ikincil MS/BH-CAN), A6 Gri (ikincil HS-CAN). 2018+ FCA araçlarda 12+8 SGW adaptörü gerekir.</p>\
<div class=\"footer\">OpenLaunch Usta ({version}) — {brand_esc} / {profile_esc} profili — Tüm veriler adaydır (vehicle_verified:false).</div>\
</div></body></html>\n",
        title_esc = escape_html(&title),
        generated = escape_html(&generated),
        mode_label_esc = escape_html(mode_label),
        year = year as u64,
        vin_esc = escape_html(&vin),
        fuel_esc = escape_html(&fuel),
        overall_esc = escape_html(&overall_tr),
        fault_count = fault_count,
        modules_online = modules_online,
        modules_total = modules_total,
        voltage = voltage,
        rpm = rpm,
        cards_html = cards_html,
        security_text_esc = escape_html(&security_text),
        version = env!("CARGO_PKG_VERSION"),
        brand_esc = escape_html(selection.brand_id()),
        profile_esc = escape_html(selection.profile_id()),
    );
    html
}

// ---------------------------------------------------------------------------
// Unit tests for pure helpers
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_grid_has_at_least_35_unique_brands_and_popular_first() {
        assert!(BRAND_META.len() >= 35, "brand grid needs 35+ brands");
        let mut seen = std::collections::BTreeSet::new();
        for brand in BRAND_META {
            assert!(seen.insert(brand.id), "duplicate brand id {}", brand.id);
            assert!(!brand.name_tr.trim().is_empty());
            assert!(!brand.models.is_empty());
            assert!(
                by_id(brand.profile_id).is_some(),
                "missing builtin profile for {}",
                brand.id
            );
        }
        assert!(find_brand("fiat").is_some_and(|b| b.popular));
        assert!(find_brand("renault").is_some_and(|b| b.popular));
    }

    #[test]
    fn demo_presets_cover_required_models() {
        assert!(DEMO_PRESETS.len() >= 11);
        for preset in DEMO_PRESETS {
            assert!(find_brand(preset.brand).is_some(), "{}", preset.brand);
            assert!(find_preset(preset.id).is_some());
            assert!(!preset.fuel_tr.is_empty());
        }
        assert!(find_preset("fiat-egea").is_some());
        assert!(find_preset("renault-clio").is_some());
        assert!(find_preset("renault-megane").is_some());
        assert!(find_preset("vw-passat").is_some());
        assert!(find_preset("vw-golf").is_some());
        assert!(find_preset("ford-focus").is_some());
        assert!(find_preset("ford-transit").is_some());
        assert!(find_preset("opel-astra").is_some());
        assert!(find_preset("opel-corsa").is_some());
        assert!(find_preset("hyundai-i20").is_some());
        assert!(find_preset("hyundai-tucson").is_some());
    }

    #[test]
    fn mes_a1_a6_colors_are_complete() {
        let mes = mes_json();
        let cables = mes.get("cables").and_then(Json::as_array).unwrap();
        assert_eq!(cables.len(), 6);
        let codes: Vec<&str> = cables
            .iter()
            .map(|c| c.get("code").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(codes, vec!["A1", "A2", "A3", "A4", "A5", "A6"]);
        let colors: Vec<&str> = cables
            .iter()
            .map(|c| c.get("color").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(
            colors,
            vec!["Yeşil", "Kırmızı", "Sarı", "Mor", "Mavi", "Gri"]
        );
        assert_eq!(mes.get("vehicle_verified"), None);
    }

    #[test]
    fn service_cards_include_required_launch_cards_in_order() {
        let cards = service_cards_json(true);
        let arr = cards.as_array().unwrap();
        let ids: Vec<&str> = arr
            .iter()
            .map(|c| c.get("id").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(
            ids,
            vec![
                "oil-reset",
                "dpf-regen",
                "epb-retract",
                "battery-registration",
                "injector-coding",
                "throttle-relearn",
                "steering-angle-calibration",
                "abs-brake-bleed",
                "gearbox-adaptation",
                "proxy-alignment",
            ]
        );
        for card in arr {
            assert!(card.get("title_tr").and_then(Json::as_str).is_some());
            assert!(card.get("routine_id").and_then(Json::as_str).is_some());
        }
    }

    #[test]
    fn preflight_validation_enforces_koeo_voltage_and_candidate_ack() {
        let good = json::parse(
            r#"{"preflight":{"kontak_acik":true,"motor_kapali":true,"aku_voltaji":12.6,"kablo_rengi":"A3 Sarı","aday_onay":true}}"#,
        )
        .unwrap();
        assert!(validate_preflight(&good, true).is_ok());
        let low = json::parse(
            r#"{"preflight":{"kontak_acik":true,"motor_kapali":true,"aku_voltaji":11.7,"kablo_rengi":"A3 Sarı","aday_onay":true}}"#,
        )
        .unwrap();
        assert!(validate_preflight(&low, true).unwrap_err().contains("11.8"));
        let no_ack = json::parse(
            r#"{"preflight":{"kontak_acik":true,"motor_kapali":false,"aku_voltaji":12.6,"kablo_rengi":"","aday_onay":false}}"#,
        )
        .unwrap();
        let err = validate_preflight(&no_ack, true).unwrap_err();
        assert!(err.contains("Motor Kapalı"));
        assert!(err.contains("Aday"));
        assert!(err.contains("Kablo"));
    }

    #[test]
    fn mode_display_labels_and_report_escaping() {
        assert_eq!(mode_label_tr(SafetyMode::Simulation), "Simülasyon");
        assert_eq!(mode_label_tr(SafetyMode::RealReadOnly), "Salt Okunur");
        assert_eq!(mode_label_tr(SafetyMode::RealClearDtc), "Arıza Silme");
        assert_eq!(mode_label_tr(SafetyMode::RealWrite), "Servis Yazma");
        assert_eq!(
            escape_html("<b>x & \"y\"</b>"),
            "&lt;b&gt;x &amp; &quot;y&quot;&lt;/b&gt;"
        );
        let formatted = format_utc(0);
        assert_eq!(formatted, "1970-01-01 00:00:00 UTC");
    }

}
