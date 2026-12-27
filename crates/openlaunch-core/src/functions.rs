//! Guided service-function catalog (Launch-style "special functions").
//!
//! Each function maps a workshop-friendly action to a UDS RoutineControl
//! (`0x31`) routine id, a preferred ECU role and brand availability. The
//! catalog is simulator-first: the in-memory ECU answers every routine in
//! [`crate::sim::ROUTINES`], and real-vehicle mode stays read-only because
//! RoutineControl is still blocked by the core [`crate::transport::SafetyMode`]
//! gate before any frame reaches the transport.

use crate::brands::BrandProfile;
use crate::json::Json;
use crate::sim::SESSION_EXTENDED;
use crate::transport::{Error, Result, SafetyMode, Transport};
use crate::uds::UdsClient;
use crate::unified_db::{
    classify_routine_category, ProxiRow, RoutineCategory, RoutineRow, UnifiedDb,
};
use crate::write_preflight::{
    enforce_profile_preflight, PreflightProfile, ProfilePreflight,
};

/// Logical ECU role used to pick the default module from a brand pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EcuRole {
    Engine,
    Abs,
    Body,
    Gearbox,
}

impl EcuRole {
    pub fn as_str(self) -> &'static str {
        match self {
            EcuRole::Engine => "engine",
            EcuRole::Abs => "abs",
            EcuRole::Body => "body",
            EcuRole::Gearbox => "gearbox",
        }
    }

    fn matches_name(self, name: &str) -> bool {
        let n = name.to_ascii_lowercase();
        match self {
            EcuRole::Engine => {
                n.contains("engine") || n.contains("pcm") || n.contains("dme") || n.contains("ecm")
            }
            EcuRole::Abs => n.contains("abs") || n.contains("dsc") || n.contains("esp"),
            EcuRole::Body => {
                n.contains("body")
                    || n.contains("bcm")
                    || n.contains("uch")
                    || n.contains("cas")
                    || n.contains("sam")
            }
            EcuRole::Gearbox => {
                n.contains("gearbox") || n.contains("transmission") || n.contains("tcm")
            }
        }
    }
}

/// Resolve the default ECU index in a brand pack for a service-function role.
pub fn resolve_ecu_index(brand: &BrandProfile, role: EcuRole) -> Option<usize> {
    brand.ecus.iter().position(|e| role.matches_name(e.name))
}

/// One guided service function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceFunction {
    /// CLI / catalog identifier (kebab-case).
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub routine_id: u16,
    pub role: EcuRole,
    /// Brand ids where the function is offered.
    pub brands: &'static [&'static str],
    /// Whether the simulator/OEM flow normally needs SecurityAccess.
    pub requires_security: bool,
    /// Workshop safety / precondition note.
    pub notes: &'static str,
}

const ALL_BRANDS: &[&str] = &[
    "renault", "fiat", "ford", "vag", "hyundai", "kia", "toyota", "opel", "bmw", "mercedes",
];
const BODY_BRANDS: &[&str] = &[
    "renault", "fiat", "ford", "hyundai", "kia", "toyota", "opel", "bmw", "mercedes",
];
const SCR_BRANDS: &[&str] = &[
    "fiat", "ford", "vag", "hyundai", "kia", "opel", "bmw", "mercedes",
];
const GEARBOX_BRANDS: &[&str] = &["vag"];
const AIR_SUSPENSION_BRANDS: &[&str] = &["vag", "bmw", "mercedes"];
const PROXY_BRANDS: &[&str] = &["fiat", "opel"];
const BSI_BRANDS: &[&str] = &["renault"];

/// Guided service-function catalog covering the common workshop functions
/// of a Launch-class scan tool (simulator-first).
pub static SERVICE_FUNCTIONS: &[ServiceFunction] = &[
    ServiceFunction {
        id: "oil-reset",
        name: "Oil service reset",
        description: "Reset oil life / service interval reminder after an oil and filter change.",
        routine_id: crate::sim::ROUTINE_OIL_RESET,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Ignition on, engine off. Perform after the oil change is complete.",
    },
    ServiceFunction {
        id: "dpf-regen",
        name: "DPF regeneration",
        description: "Start a standstill forced DPF regeneration (service regeneration).",
        routine_id: crate::sim::ROUTINE_DPF_REGEN,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Park outdoors on level ground, handbrake on, exhaust clear, fuel and coolant sufficient.",
    },
    ServiceFunction {
        id: "dpf-replacement-reset",
        name: "DPF replacement reset",
        description: "Reset learned DPF ash / differential-pressure values after replacement.",
        routine_id: crate::sim::ROUTINE_DPF_REPLACEMENT_RESET,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Only after a new DPF is fitted; do not run on a used filter.",
    },
    ServiceFunction {
        id: "epb-retract",
        name: "EPB service mode (retract)",
        description: "Retract the electronic parking brake calipers for pad/brake service.",
        routine_id: crate::sim::ROUTINE_EPB_RETRACT,
        role: EcuRole::Abs,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Park on level ground, transmission in P/N, chock the wheels before retracting.",
    },
    ServiceFunction {
        id: "epb-calibration",
        name: "EPB calibration",
        description: "Calibrate electronic parking brake force / travel after service.",
        routine_id: crate::sim::ROUTINE_EPB_CALIBRATION,
        role: EcuRole::Abs,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Complete after pads/calipers are installed and the EPB is released.",
    },
    ServiceFunction {
        id: "battery-registration",
        name: "Battery registration / BMS reset",
        description: "Register a new battery (capacity/type/age) with the BMS or charging system.",
        routine_id: crate::sim::ROUTINE_BATTERY_REGISTRATION,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Ignition on, engine off. Use after fitting the replacement battery.",
    },
    ServiceFunction {
        id: "throttle-relearn",
        name: "Electronic throttle relearn",
        description: "Relearn throttle valve adaptation values after cleaning or replacement.",
        routine_id: crate::sim::ROUTINE_THROTTLE_RELEARN,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Battery voltage stable, all consumers off, do not touch the accelerator pedal.",
    },
    ServiceFunction {
        id: "steering-angle-calibration",
        name: "Steering angle sensor calibration",
        description: "Calibrate the steering angle sensor zero point (SAS / ESP).",
        routine_id: crate::sim::ROUTINE_STEERING_ANGLE_CALIBRATION,
        role: EcuRole::Abs,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Wheels straight ahead, vehicle on level ground, engine running if required by OEM.",
    },
    ServiceFunction {
        id: "abs-brake-bleed",
        name: "ABS brake bleed",
        description: "Run the ABS hydraulic pump/valve bleed sequence.",
        routine_id: crate::sim::ROUTINE_ABS_BRAKE_BLEED,
        role: EcuRole::Abs,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Keep the brake fluid reservoir topped up and bleed at the calipers as instructed.",
    },
    ServiceFunction {
        id: "tpms-reset",
        name: "TPMS reset / learn",
        description: "Reset or relearn tire pressure monitoring sensors.",
        routine_id: crate::sim::ROUTINE_TPMS_RESET,
        role: EcuRole::Abs,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Inflate all tires to the placard pressure before running the learn procedure.",
    },
    ServiceFunction {
        id: "injector-coding",
        name: "Injector coding",
        description: "Write injector classification/trim codes and reset learned injector values.",
        routine_id: crate::sim::ROUTINE_INJECTOR_CODING,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Record the injector codes fitted to each cylinder before running.",
    },
    ServiceFunction {
        id: "gearbox-adaptation",
        name: "Gearbox adaptation reset",
        description: "Reset automatic/DSG transmission learned adaptation values.",
        routine_id: crate::sim::ROUTINE_GEARBOX_ADAPTATION,
        role: EcuRole::Gearbox,
        brands: GEARBOX_BRANDS,
        requires_security: true,
        notes: "Transmission at operating temperature, selector in P, engine idling.",
    },
    ServiceFunction {
        id: "ac-calibration",
        name: "A/C actuator calibration",
        description: "Calibrate HVAC blend/flap actuators and compressor control.",
        routine_id: crate::sim::ROUTINE_AC_CALIBRATION,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Ignition on, engine off, do not operate HVAC controls during calibration.",
    },
    ServiceFunction {
        id: "ckp-learn",
        name: "Crankshaft position sensor learn",
        description: "Relearn the crankshaft/camshaft correlation after timing or sensor work.",
        routine_id: crate::sim::ROUTINE_CKP_LEARN,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Engine at operating temperature and idling unless OEM states otherwise.",
    },
    ServiceFunction {
        id: "nox-reset",
        name: "NOx sensor / SCR reset",
        description: "Reset learned NOx sensor / SCR adaptation values after replacement.",
        routine_id: crate::sim::ROUTINE_NOX_RESET,
        role: EcuRole::Engine,
        brands: SCR_BRANDS,
        requires_security: true,
        notes: "Diesel engine off, ignition on. Only after the sensor/SCR work is finished.",
    },
    ServiceFunction {
        id: "adblue-reset",
        name: "AdBlue / DEF reset",
        description: "Reset DEF level/quality adaptation and derate counters after service.",
        routine_id: crate::sim::ROUTINE_ADBLUE_RESET,
        role: EcuRole::Engine,
        brands: SCR_BRANDS,
        requires_security: true,
        notes: "Refill DEF to a known level before resetting learned values.",
    },
    ServiceFunction {
        id: "fuel-filter-reset",
        name: "Fuel filter / water-in-fuel reset",
        description: "Reset the fuel filter service counter and water-in-fuel warning.",
        routine_id: crate::sim::ROUTINE_FUEL_FILTER_RESET,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        requires_security: true,
        notes: "Perform after draining water or replacing the fuel filter element.",
    },
    ServiceFunction {
        id: "air-suspension-calibration",
        name: "Air suspension calibration",
        description: "Calibrate ride height sensors and level control reference values.",
        routine_id: crate::sim::ROUTINE_AIR_SUSPENSION_CALIBRATION,
        role: EcuRole::Abs,
        brands: AIR_SUSPENSION_BRANDS,
        requires_security: true,
        notes: "Vehicle on level ground, unladen, suspension at normal ride height.",
    },
    ServiceFunction {
        id: "window-normalization",
        name: "Power window normalization",
        description: "Relearn power window upper/lower stops and pinch protection.",
        routine_id: crate::sim::ROUTINE_WINDOW_NORMALIZATION,
        role: EcuRole::Body,
        brands: BODY_BRANDS,
        requires_security: true,
        notes: "Close all doors; keep hands clear of the window during travel.",
    },
    ServiceFunction {
        id: "proxy-alignment",
        name: "Proxy alignment (Stellantis)",
        description: "Align body computer with fitted modules and clear configuration mismatch DTCs.",
        routine_id: crate::sim::ROUTINE_PROXY_ALIGNMENT,
        role: EcuRole::Body,
        brands: PROXY_BRANDS,
        requires_security: true,
        notes: "Battery voltage stable; all added/removed modules must be connected.",
    },
    ServiceFunction {
        id: "bsi-reset",
        name: "BSI reset (Renault)",
        description: "Reboot the Body Control Unit (UCH/BSI) and reload configuration.",
        routine_id: crate::sim::ROUTINE_BSI_RESET,
        role: EcuRole::Body,
        brands: BSI_BRANDS,
        requires_security: true,
        notes: "Ignition off before starting; interior lights may stay on during reboot.",
    },
];

/// Find a service function by catalog id (case-insensitive).
pub fn by_id(id: &str) -> Option<&'static ServiceFunction> {
    SERVICE_FUNCTIONS
        .iter()
        .find(|f| f.id.eq_ignore_ascii_case(id))
}

/// Service functions offered for a brand id, in catalog order.
pub fn for_brand(brand_id: &str) -> Vec<&'static ServiceFunction> {
    SERVICE_FUNCTIONS
        .iter()
        .filter(|f| f.brands.iter().any(|b| b.eq_ignore_ascii_case(brand_id)))
        .collect()
}

/// Action for a guided service function, mapped to a RoutineControl
/// subfunction (`0x01` start, `0x02` stop, `0x03` results/status).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionAction {
    /// Full guided run: start, poll, finalize in the simulator and report the
    /// completed result.
    Run,
    Start,
    Stop,
    Status,
}

impl FunctionAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "run" | "execute" | "apply" => Some(FunctionAction::Run),
            "start" => Some(FunctionAction::Start),
            "stop" | "finish" => Some(FunctionAction::Stop),
            "status" | "results" | "poll" => Some(FunctionAction::Status),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            FunctionAction::Run => "run",
            FunctionAction::Start => "start",
            FunctionAction::Stop => "stop",
            FunctionAction::Status => "status",
        }
    }
}

/// One RoutineControl exchange inside a guided function run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionStage {
    pub action: &'static str,
    pub record: Vec<u8>,
    pub status: u8,
}

/// Result of executing one guided function action.
#[derive(Clone, Debug, PartialEq)]
pub struct FunctionRun {
    pub function_id: &'static str,
    pub function_name: &'static str,
    pub routine_id: u16,
    pub ecu_index: usize,
    pub ecu_name: &'static str,
    pub action: FunctionAction,
    /// Routine status/result bytes returned after the `0x71 <sub> <rid>` echo.
    pub record: Vec<u8>,
    /// First status byte (0 idle, 1 running, 2 completed in the simulator).
    pub status: u8,
    /// All RoutineControl exchanges (one for start/stop/status, several for a
    /// full guided `run`).
    pub stages: Vec<FunctionStage>,
    /// RealWrite profile preflight report (None in simulation).
    pub preflight: Option<ProfilePreflight>,
}

/// Execute a guided function action against `brand`.
///
/// In simulation mode the runner performs the usual extended-session +
/// SecurityAccess level 1 unlock first, then sends RoutineControl. In real
/// mode it requires [`SafetyMode::RealWrite`] and validates the profile
/// preflight before the first active frame; [`SafetyMode::RealReadOnly`] and
/// [`SafetyMode::RealClearDtc`] are rejected before touching the bus.
pub fn run_function<T: Transport>(
    client: &mut UdsClient<T>,
    brand: &'static BrandProfile,
    function: &'static ServiceFunction,
    action: FunctionAction,
    ecu_index_override: Option<usize>,
) -> Result<FunctionRun> {
    ensure_routine_mode_allowed(client.mode())?;
    let ecu_index = match ecu_index_override {
        Some(i) => {
            if i >= brand.ecus.len() {
                return Err(Error::Protocol(format!(
                    "ecu_index {i} out of range for brand {}",
                    brand.id
                )));
            }
            i
        }
        None => resolve_ecu_index(brand, function.role).ok_or_else(|| {
            Error::Protocol(format!(
                "brand {} has no {} ECU in its profile for function '{}'",
                brand.id,
                function.role.as_str(),
                function.id
            ))
        })?,
    };
    let ecu = &brand.ecus[ecu_index];
    let profile = builtin_function_category(function.id)
        .map(RoutineCategory::preflight_profile)
        .unwrap_or(PreflightProfile::KoeoStandard);
    let preflight = if client.mode() == SafetyMode::RealWrite {
        Some(enforce_profile_preflight(
            client,
            profile,
            ecu.request_id,
        )?)
    } else {
        None
    };
    if matches!(client.mode(), SafetyMode::Simulation | SafetyMode::RealWrite) {
        client.diagnostic_session_control(ecu.request_id, SESSION_EXTENDED)?;
        client.security_access_auto(ecu.request_id, 0x01)?;
    }
    let stages = execute_routine_stages(client, ecu.request_id, function.routine_id, action)?;
    let last = stages
        .last()
        .cloned()
        .unwrap_or(FunctionStage { action: "status", record: Vec::new(), status: 0 });
    Ok(FunctionRun {
        function_id: function.id,
        function_name: function.name,
        routine_id: function.routine_id,
        ecu_index,
        ecu_name: ecu.name,
        action,
        record: last.record.clone(),
        status: last.status,
        stages,
        preflight,
    })
}

fn execute_routine_stages<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    routine_id: u16,
    action: FunctionAction,
) -> Result<Vec<FunctionStage>> {
    let mut stages = Vec::new();
    let mut exchange = |client: &mut UdsClient<T>, stage: &'static str, sub: u8| -> Result<u8> {
        let record = match sub {
            0x01 => client.start_routine(request_id, routine_id)?,
            0x02 => client.stop_routine(request_id, routine_id)?,
            _ => client.routine_results(request_id, routine_id)?,
        };
        let status = record.first().copied().unwrap_or(0);
        stages.push(FunctionStage {
            action: stage,
            record,
            status,
        });
        Ok(status)
    };
    match action {
        FunctionAction::Start => {
            exchange(client, "start", 0x01)?;
        }
        FunctionAction::Stop => {
            exchange(client, "stop", 0x02)?;
        }
        FunctionAction::Status => {
            exchange(client, "status", 0x03)?;
        }
        FunctionAction::Run => {
            // Guided flow: start the routine, poll its status, and finalize a
            // still-running routine via stop before reporting the result.
            exchange(client, "start", 0x01)?;
            let status = exchange(client, "status", 0x03)?;
            if status == 1 {
                exchange(client, "stop", 0x02)?;
                exchange(client, "status", 0x03)?;
            }
        }
    }
    drop(exchange);
    Ok(stages)
}

/// Gate for routine execution. Simulation stays safe/testable; any real tier
/// must be `RealWrite` (which is only reachable via `--allow-write` or the
/// explicit `real-write` mode name). `RealReadOnly` / `RealClearDtc` are
/// blocked before a transport frame is produced.
pub fn ensure_routine_mode_allowed(mode: SafetyMode) -> Result<()> {
    match mode {
        SafetyMode::Simulation | SafetyMode::RealWrite => Ok(()),
        SafetyMode::RealReadOnly | SafetyMode::RealClearDtc => Err(Error::Blocked(format!(
            "routine execution is blocked in {} mode (requires --allow-write/RealWrite + PreflightProfile + IoControlGuard; use --dry-run to preview)",
            mode.as_str()
        ))),
    }
}

/// Dry-run payload preview for a RoutineControl action (no transport calls).
pub fn routine_action_frames(routine_id: u16, action: FunctionAction) -> Vec<Vec<u8>> {
    let [hi, lo] = routine_id.to_be_bytes();
    let frame = |sub: u8| vec![0x31, sub, hi, lo];
    match action {
        FunctionAction::Start => vec![frame(0x01)],
        FunctionAction::Stop => vec![frame(0x02)],
        FunctionAction::Status => vec![frame(0x03)],
        FunctionAction::Run => vec![
            frame(0x01),
            frame(0x03),
            frame(0x02),
            frame(0x03),
        ],
    }
}

// ---------------------------------------------------------------------------
// WP28 DB-backed routine catalog (unified SQLite `routines` + `proxi_coding`)
// ---------------------------------------------------------------------------

/// Source label for DB-backed catalog entries.
pub const CATALOG_SOURCE_UNIFIED_DB: &str = "unified_db";
/// Source label when the database is unavailable and the in-memory simulator
/// catalog is used explicitly as a safe fallback.
pub const CATALOG_SOURCE_BUILTIN: &str = "builtin_simulator";

/// One routine resolved from `openlaunch_unified.sqlite` (or the explicit
/// builtin-simulator fallback). Every entry keeps `vehicle_verified: false`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbRoutine {
    pub routine_id: Option<u16>,
    pub routine_id_raw: Option<String>,
    pub identifier: String,
    pub kind: String,
    pub name: String,
    pub description: Option<String>,
    pub ecu: Option<String>,
    pub brand: String,
    pub options: Option<String>,
    pub procedure: Option<String>,
    pub category: Option<RoutineCategory>,
    pub preconditions: Vec<String>,
    pub preflight_profile: PreflightProfile,
    pub service_id: String,
    pub executable: bool,
    pub source: String,
    pub confidence: String,
    pub catalog_source: &'static str,
    pub vehicle_verified: bool,
}

impl DbRoutine {
    pub fn to_json(&self) -> Json {
        let pre: Vec<Json> = self
            .preconditions
            .iter()
            .map(|p| Json::String(p.clone()))
            .collect();
        let opt = |v: &Option<String>| v.as_ref().map_or(Json::Null, |s| Json::String(s.clone()));
        Json::Object(vec![
            ("id".into(), Json::String(self.identifier.clone())),
            ("identifier".into(), Json::String(self.identifier.clone())),
            ("kind".into(), Json::String(self.kind.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("description".into(), opt(&self.description)),
            ("ecu".into(), opt(&self.ecu)),
            ("brand".into(), Json::String(self.brand.clone())),
            ("service_id".into(), Json::String(self.service_id.clone())),
            (
                "routine_id".into(),
                match self.routine_id {
                    Some(v) => Json::String(format!("0x{v:04X}")),
                    None => Json::Null,
                },
            ),
            ("routine_id_raw".into(), opt(&self.routine_id_raw)),
            ("category".into(), self.category.map_or(Json::Null, |c| Json::String(c.as_str().into()))),
            ("category_label".into(), self.category.map_or(Json::Null, |c| Json::String(c.label().into()))),
            ("preconditions".into(), Json::Array(pre)),
            (
                "preflight_profile".into(),
                Json::String(self.preflight_profile.as_str().into()),
            ),
            ("executable".into(), Json::Bool(self.executable)),
            ("options".into(), opt(&self.options)),
            ("procedure".into(), opt(&self.procedure)),
            ("source".into(), Json::String(self.source.clone())),
            ("confidence".into(), Json::String(self.confidence.clone())),
            (
                "catalog_source".into(),
                Json::String(self.catalog_source.into()),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
            (
                "vehicle_verified_badge".into(),
                Json::String("UNVERIFIED (vehicle_verified:false)".into()),
            ),
        ])
    }
}

/// Catalog result with explicit provenance and fallback semantics.
#[derive(Clone, Debug)]
pub struct RoutineCatalog {
    pub catalog_source: &'static str,
    pub fallback_reason: Option<String>,
    pub routines: Vec<DbRoutine>,
}

fn parse_hex_u16_text(raw: &str) -> Option<u16> {
    let trimmed = raw.trim();
    let digits = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if digits.is_empty()
        || digits.len() > 4
        || !digits.chars().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    u16::from_str_radix(digits, 16).ok()
}

fn row_routine_id(row: &RoutineRow) -> Option<u16> {
    if let Some(raw) = row.routine_id.as_deref() {
        let t = raw.trim();
        if t.starts_with("0x") || t.starts_with("0X") {
            return parse_hex_u16_text(t);
        }
    }
    if row.identifier.starts_with("0x") || row.identifier.starts_with("0X") {
        return parse_hex_u16_text(&row.identifier);
    }
    let kind = row.kind.to_ascii_lowercase();
    if matches!(
        kind.as_str(),
        "psa_re_routine"
            | "uds_routine"
            | "uds_generic_routine"
            | "service_routine"
            | "manual_service_procedure"
            | "renault_studio_routine"
            | "test_routine"
    ) {
        if let Some(id) = row.routine_id.as_deref().and_then(parse_hex_u16_text) {
            return Some(id);
        }
        if let Some(id) = parse_hex_u16_text(&row.identifier) {
            return Some(id);
        }
    }
    if let Some(raw) = row.routine_id.as_deref() {
        if raw
            .chars()
            .any(|c| c.is_ascii_hexdigit() && !c.is_ascii_digit())
        {
            return parse_hex_u16_text(raw);
        }
    }
    None
}

fn kind_is_routine_executable(kind: &str) -> bool {
    let lower = kind.to_ascii_lowercase();
    !(lower.contains("actuationtest")
        || lower.contains("actuator_test")
        || lower.contains("addfunction")
        || lower.contains("ioctl")
        || lower.contains("bmw_sgbd")
        || lower.contains("zoeweb"))
}

impl DbRoutine {
    pub fn from_row(row: RoutineRow) -> Self {
        let name = row
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| row.identifier.clone());
        let description = row.description.clone();
        let options = row.options.clone();
        let procedure = row.procedure.clone();
        let category = classify_routine_category(
            &row.kind,
            &row.identifier,
            &name,
            description.as_deref().unwrap_or(""),
            options.as_deref().unwrap_or(""),
            procedure.as_deref().unwrap_or(""),
            "",
        );
        let preflight_profile = category
            .map(RoutineCategory::preflight_profile)
            .unwrap_or(PreflightProfile::KoeoStandard);
        let preconditions: Vec<String> = match category {
            Some(cat) => cat.preconditions().iter().map(|s| (*s).to_string()).collect(),
            None => vec![
                "Ignition on, engine off (KOEO) unless OEM procedure states otherwise".into(),
                "Battery voltage >= 11.8 V; confirm routine preconditions on vehicle".into(),
                "Catalog entry is unverified (vehicle_verified:false); confirm ECU/RID on vehicle"
                    .into(),
            ],
        };
        let routine_id = row_routine_id(&row);
        let lower_kind = row.kind.to_ascii_lowercase();
        let service_id = if lower_kind.contains("ioctl")
            || lower_kind.contains("actuation")
            || lower_kind.contains("actuator_test")
        {
            "0x2F/0x30".to_string()
        } else if routine_id.is_some() {
            "0x31".to_string()
        } else {
            "unknown".to_string()
        };
        let executable = routine_id.is_some() && kind_is_routine_executable(&row.kind);
        DbRoutine {
            routine_id,
            routine_id_raw: row.routine_id,
            identifier: row.identifier,
            kind: row.kind,
            name,
            description,
            ecu: row.ecu,
            brand: row.brand,
            options,
            procedure,
            category,
            preconditions,
            preflight_profile,
            service_id,
            executable,
            source: row.source,
            confidence: row.confidence,
            catalog_source: CATALOG_SOURCE_UNIFIED_DB,
            vehicle_verified: false,
        }
    }

    pub fn to_preview_json(
        &self,
        action: FunctionAction,
        dry_run: bool,
        allow_write: bool,
        mode: SafetyMode,
    ) -> Json {
        let frames: Vec<Json> = match (self.routine_id, self.executable) {
            (Some(rid), true) => routine_action_frames(rid, action)
                .into_iter()
                .map(|f| Json::String(f.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")))
                .collect(),
            _ => Vec::new(),
        };
        let pre: Vec<Json> = self
            .preconditions
            .iter()
            .map(|p| Json::String(p.clone()))
            .collect();
        let fields = vec![
            ("routine".into(), self.to_json()),
            ("action".into(), Json::String(action.as_str().into())),
            ("dry_run".into(), Json::Bool(dry_run)),
            ("executed".into(), Json::Bool(false)),
            ("sent".into(), Json::Bool(false)),
            (
                "allow_write_required".into(),
                Json::Bool(mode.is_real()),
            ),
            ("allow_write".into(), Json::Bool(allow_write)),
            ("mode".into(), Json::String(mode.as_str().into())),
            (
                "preflight_profile".into(),
                Json::String(self.preflight_profile.as_str().into()),
            ),
            ("preconditions".into(), Json::Array(pre)),
            ("planned_frames".into(), Json::Array(frames)),
            ("vehicle_verified".into(), Json::Bool(false)),
        ];
        Json::Object(fields)
    }
}

fn builtin_function_category(id: &str) -> Option<RoutineCategory> {
    match id {
        "oil-reset" => Some(RoutineCategory::Oil),
        "dpf-regen" | "dpf-replacement-reset" => Some(RoutineCategory::Dpf),
        "epb-retract" | "epb-calibration" => Some(RoutineCategory::Epb),
        "injector-coding" => Some(RoutineCategory::Injector),
        "battery-registration" => Some(RoutineCategory::Bms),
        "steering-angle-calibration" => Some(RoutineCategory::Sas),
        "throttle-relearn" => Some(RoutineCategory::Tba),
        "abs-brake-bleed" => Some(RoutineCategory::Bleed),
        _ => None,
    }
}

fn builtin_catalog_routines(
    brand_id: &str,
    category: Option<&str>,
) -> Result<Vec<DbRoutine>> {
    let parsed_category = match category {
        Some(raw) if !raw.trim().is_empty() => {
            Some(RoutineCategory::parse(raw).ok_or_else(|| {
                Error::Protocol(format!(
                    "unknown routine category '{raw}' (try: {})",
                    crate::unified_db::ROUTINE_CATEGORIES.join("|")
                ))
            })?)
        }
        _ => None,
    };
    let mut out = Vec::new();
    for f in for_brand(brand_id) {
        let cat = builtin_function_category(f.id);
        if let Some(wanted) = parsed_category {
            if cat != Some(wanted) {
                continue;
            }
        }
        let preconditions: Vec<String> = match cat {
            Some(c) => c.preconditions().iter().map(|s| (*s).to_string()).collect(),
            None => vec![f.notes.to_string()],
        };
        let preflight_profile = cat
            .map(RoutineCategory::preflight_profile)
            .unwrap_or(PreflightProfile::KoeoStandard);
        out.push(DbRoutine {
            routine_id: Some(f.routine_id),
            routine_id_raw: Some(format!("0x{:04X}", f.routine_id)),
            identifier: f.id.to_string(),
            kind: "builtin_simulator_function".to_string(),
            name: f.name.to_string(),
            description: Some(f.description.to_string()),
            ecu: Some(f.role.as_str().to_string()),
            brand: brand_id.to_string(),
            options: None,
            procedure: None,
            category: cat,
            preconditions,
            preflight_profile,
            service_id: "0x31".to_string(),
            executable: true,
            source: "simulator:catalog".to_string(),
            confidence: "simulator".to_string(),
            catalog_source: CATALOG_SOURCE_BUILTIN,
            vehicle_verified: false,
        });
    }
    Ok(out)
}

/// DB-backed routines for a brand/category. Always reads `routines` through
/// [`UnifiedDb::routines_by_category`], which excludes synthetic placeholder
/// rows. Missing DB returns no routines (use [`catalog_for_brand`] for
/// explicit fallback semantics).
pub fn db_routines_for(
    db: &UnifiedDb,
    brand_id: &str,
    category: Option<&str>,
) -> Result<Vec<DbRoutine>> {
    let rows = db.routines_by_category(Some(brand_id), category)?;
    Ok(rows.into_iter().map(DbRoutine::from_row).collect())
}

/// Catalog query with explicit fallback: `Some(db)` -> DB-backed
/// [`CATALOG_SOURCE_UNIFIED_DB`]; `None` -> builtin simulator catalog marked
/// [`CATALOG_SOURCE_BUILTIN`] with a `fallback_reason`.
pub fn catalog_for_brand(
    db: Option<&UnifiedDb>,
    brand_id: &str,
    category: Option<&str>,
) -> Result<RoutineCatalog> {
    if let Some(db) = db {
        let routines = db_routines_for(db, brand_id, category)?;
        return Ok(RoutineCatalog {
            catalog_source: CATALOG_SOURCE_UNIFIED_DB,
            fallback_reason: None,
            routines,
        });
    }
    let routines = builtin_catalog_routines(brand_id, category)?;
    Ok(RoutineCatalog {
        catalog_source: CATALOG_SOURCE_BUILTIN,
        fallback_reason: Some(
            "unified SQLite database not available/found; using builtin simulator catalog"
                .to_string(),
        ),
        routines,
    })
}

/// Find one DB routine for a brand by identifier, raw routine id or parsed
/// 0x31 routine id (case-insensitive).
pub fn find_db_routine(
    db: &UnifiedDb,
    brand_id: &str,
    query: &str,
) -> Result<Option<DbRoutine>> {
    let needle = query.trim();
    if needle.is_empty() {
        return Ok(None);
    }
    let needle_hex = parse_hex_u16_text(needle);
    let lower = needle.to_ascii_lowercase();
    let routines = db_routines_for(db, brand_id, None)?;
    Ok(routines.into_iter().find(|r| {
        r.identifier.eq_ignore_ascii_case(needle)
            || r
                .routine_id_raw
                .as_deref()
                .is_some_and(|raw| raw.eq_ignore_ascii_case(needle))
            || (needle_hex.is_some() && r.routine_id == needle_hex)
            || (r.routine_id.map(|id| format!("{id:04x}")) == Some(lower.clone()))
    }))
}

/// `proxi_coding` rows for a brand/category (DB bridge for functions.rs).
/// Synthetic placeholder rows are excluded by `UnifiedDb::proxi_for_brand`.
pub fn db_proxi_for_brand(
    db: &UnifiedDb,
    brand_id: &str,
    byte: Option<u8>,
) -> Result<Vec<ProxiRow>> {
    db.proxi_for_brand(byte, Some(brand_id))
}

/// Run one DB-backed routine through RoutineControl (`0x31`) with the same
/// safety gate as [`run_function`]: RealWrite requires profile preflight;
/// RealReadOnly/RealClearDtc are blocked before any transport frame.
#[allow(clippy::too_many_arguments)]
pub fn run_db_routine<T: Transport>(
    client: &mut UdsClient<T>,
    brand: &'static BrandProfile,
    routine: &DbRoutine,
    action: FunctionAction,
    ecu_index_override: Option<usize>,
    profile_override: Option<PreflightProfile>,
) -> Result<DbRoutineRun> {
    ensure_routine_mode_allowed(client.mode())?;
    let routine_id = routine.routine_id.ok_or_else(|| {
        Error::Protocol(format!(
            "routine '{}' ({}) has no executable 0x31 routine id",
            routine.identifier, routine.kind
        ))
    })?;
    if !routine.executable {
        return Err(Error::Protocol(format!(
            "routine '{}' ({}) is catalogued as {} and has no executable 0x31 action; use routines-db to inspect it",
            routine.identifier, routine.kind, routine.service_id
        )));
    }
    let ecu_index = match ecu_index_override {
        Some(i) => {
            if i >= brand.ecus.len() {
                return Err(Error::Protocol(format!(
                    "ecu_index {i} out of range for brand {}",
                    brand.id
                )));
            }
            i
        }
        None => {
            let role = match routine.category {
                Some(RoutineCategory::Epb)
                | Some(RoutineCategory::Sas)
                | Some(RoutineCategory::Bleed) => EcuRole::Abs,
                _ => EcuRole::Engine,
            };
            resolve_ecu_index(brand, role).unwrap_or(0)
        }
    };
    let ecu = &brand.ecus[ecu_index];
    let profile = profile_override.unwrap_or(routine.preflight_profile);
    let preflight = if client.mode() == SafetyMode::RealWrite {
        Some(enforce_profile_preflight(
            client,
            profile,
            ecu.request_id,
        )?)
    } else {
        None
    };
    if matches!(client.mode(), SafetyMode::Simulation | SafetyMode::RealWrite) {
        client.diagnostic_session_control(ecu.request_id, SESSION_EXTENDED)?;
        client.security_access_auto(ecu.request_id, 0x01)?;
    }
    let stages = execute_routine_stages(client, ecu.request_id, routine_id, action)?;
    let last = stages
        .last()
        .cloned()
        .unwrap_or(FunctionStage { action: "status", record: Vec::new(), status: 0 });
    Ok(DbRoutineRun {
        routine_id,
        identifier: routine.identifier.clone(),
        name: routine.name.clone(),
        brand: routine.brand.clone(),
        ecu_index,
        ecu_name: ecu.name.to_string(),
        action,
        status: last.status,
        record: last.record.clone(),
        stages,
        preflight,
        dry_run: false,
        sent: true,
        vehicle_verified: false,
    })
}

/// Result of a gated DB routine execution.
#[derive(Clone, Debug, PartialEq)]
pub struct DbRoutineRun {
    pub routine_id: u16,
    pub identifier: String,
    pub name: String,
    pub brand: String,
    pub ecu_index: usize,
    pub ecu_name: String,
    pub action: FunctionAction,
    pub status: u8,
    pub record: Vec<u8>,
    pub stages: Vec<FunctionStage>,
    pub preflight: Option<ProfilePreflight>,
    pub dry_run: bool,
    pub sent: bool,
    pub vehicle_verified: bool,
}

impl DbRoutineRun {
    pub fn to_json(&self) -> Json {
        let stages: Vec<Json> = self
            .stages
            .iter()
            .map(|s| {
                Json::Object(vec![
                    ("action".into(), Json::String(s.action.into())),
                    ("status".into(), Json::Number(f64::from(s.status))),
                    (
                        "record".into(),
                        Json::String(
                            s.record
                                .iter()
                                .map(|b| format!("{b:02X}"))
                                .collect::<Vec<_>>()
                                .join(" "),
                        ),
                    ),
                ])
            })
            .collect();
        Json::Object(vec![
            ("identifier".into(), Json::String(self.identifier.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("brand".into(), Json::String(self.brand.clone())),
            (
                "routine_id".into(),
                Json::String(format!("0x{:04X}", self.routine_id)),
            ),
            ("action".into(), Json::String(self.action.as_str().into())),
            ("ecu_index".into(), Json::Number(self.ecu_index as f64)),
            ("ecu_name".into(), Json::String(self.ecu_name.clone())),
            ("status".into(), Json::Number(f64::from(self.status))),
            (
                "status_name".into(),
                Json::String(crate::sim::routine_status_name(self.status).into()),
            ),
            (
                "record".into(),
                Json::String(
                    self.record
                        .iter()
                        .map(|b| format!("{b:02X}"))
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
            ),
            ("stages".into(), Json::Array(stages)),
            (
                "preflight".into(),
                self.preflight
                    .as_ref()
                    .map_or(Json::Null, ProfilePreflight::to_json),
            ),
            ("dry_run".into(), Json::Bool(self.dry_run)),
            ("sent".into(), Json::Bool(self.sent)),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::{by_id as brand_by_id, BRANDS};
    use crate::sim::{routine_name, routine_status_name, MockTransport, ROUTINES};
    use crate::transport::SafetyMode;

    #[test]
    fn catalog_ids_routines_and_brands_are_consistent() {
        let mut ids = std::collections::BTreeSet::new();
        let mut rids = std::collections::BTreeSet::new();
        for f in SERVICE_FUNCTIONS {
            assert!(ids.insert(f.id), "duplicate function id {}", f.id);
            assert!(rids.insert(f.routine_id), "duplicate routine id for {}", f.id);
            assert!(
                routine_name(f.routine_id).is_some(),
                "routine 0x{:04X} ({}) missing from simulator",
                f.routine_id,
                f.id
            );
            assert!(!f.name.is_empty() && !f.description.is_empty() && !f.notes.is_empty());
            assert!(!f.brands.is_empty(), "{} has no brands", f.id);
            for b in f.brands {
                assert!(brand_by_id(b).is_some(), "{} references unknown brand {b}", f.id);
            }
        }
        // Every catalog function must have exactly one routine table entry.
        assert_eq!(SERVICE_FUNCTIONS.len(), ROUTINES.len());
    }

    #[test]
    fn brand_availability_and_ecu_roles_resolve() {
        let renault = brand_by_id("renault").unwrap();
        let fiat = brand_by_id("fiat").unwrap();
        let vag = brand_by_id("vag").unwrap();
        let bmw = brand_by_id("bmw").unwrap();

        assert!(by_id("OIL-RESET").is_some());
        assert!(by_id("no-such-function").is_none());
        assert!(for_brand("renault").iter().any(|f| f.id == "bsi-reset"));
        assert!(!for_brand("fiat").iter().any(|f| f.id == "bsi-reset"));
        assert!(for_brand("fiat").iter().any(|f| f.id == "proxy-alignment"));
        assert!(!for_brand("renault").iter().any(|f| f.id == "proxy-alignment"));
        assert!(for_brand("vag").iter().any(|f| f.id == "gearbox-adaptation"));
        assert!(!for_brand("renault").iter().any(|f| f.id == "gearbox-adaptation"));
        assert!(!for_brand("vag").iter().any(|f| f.id == "window-normalization"));

        assert_eq!(resolve_ecu_index(renault, EcuRole::Engine), Some(0));
        assert_eq!(resolve_ecu_index(renault, EcuRole::Abs), Some(1));
        assert_eq!(resolve_ecu_index(renault, EcuRole::Body), Some(2));
        assert_eq!(resolve_ecu_index(fiat, EcuRole::Body), Some(2));
        assert_eq!(resolve_ecu_index(vag, EcuRole::Gearbox), Some(1));
        assert_eq!(resolve_ecu_index(vag, EcuRole::Abs), Some(2));
        assert_eq!(resolve_ecu_index(vag, EcuRole::Body), None);
        let bmw_body = resolve_ecu_index(bmw, EcuRole::Body).unwrap();
        assert_eq!(bmw.ecus[bmw_body].name, "Body (CAS)");

        for brand in BRANDS {
            for f in for_brand(brand.id) {
                assert!(
                    resolve_ecu_index(brand, f.role).is_some(),
                    "brand {} function {} role {} has no matching ECU",
                    brand.id,
                    f.id,
                    f.role.as_str()
                );
            }
        }
    }

    #[test]
    fn guided_function_start_status_stop_in_simulator() {
        let brand = brand_by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let f = by_id("steering-angle-calibration").unwrap();

        let started = run_function(&mut client, brand, f, FunctionAction::Start, None).unwrap();
        assert_eq!(started.function_id, "steering-angle-calibration");
        assert_eq!(started.ecu_index, 1);
        assert_eq!(started.ecu_name, "ABS");
        assert_eq!(started.record, vec![1]);
        assert_eq!(started.status, 1);

        let status = run_function(&mut client, brand, f, FunctionAction::Status, None).unwrap();
        assert_eq!(status.record, vec![1]);
        let stopped = run_function(&mut client, brand, f, FunctionAction::Stop, None).unwrap();
        assert_eq!(stopped.status, 2);
        let status = run_function(&mut client, brand, f, FunctionAction::Status, None).unwrap();
        assert_eq!(status.status, 2);
        assert_eq!(routine_status_name(2), "completed");

        // Manual ECU override is honoured.
        let oil = by_id("oil-reset").unwrap();
        let run = run_function(&mut client, brand, oil, FunctionAction::Start, Some(2)).unwrap();
        assert_eq!(run.ecu_index, 2);
        assert_eq!(run.ecu_name, "Body (UCH)");
        assert_eq!(routine_status_name(run.status), "running");
        assert!(run_function(&mut client, brand, oil, FunctionAction::Start, Some(99)).is_err());
    }

    #[test]
    fn guided_function_gearbox_and_actions_parse() {
        let brand = brand_by_id("vag").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let f = by_id("gearbox-adaptation").unwrap();
        let run = run_function(&mut client, brand, f, FunctionAction::Start, None).unwrap();
        assert_eq!(run.ecu_index, 1);
        assert_eq!(run.ecu_name, "Gearbox");

        assert_eq!(FunctionAction::parse("START"), Some(FunctionAction::Start));
        assert_eq!(FunctionAction::parse("run"), Some(FunctionAction::Run));
        assert_eq!(FunctionAction::parse("poll"), Some(FunctionAction::Status));
        assert_eq!(FunctionAction::parse("finish"), Some(FunctionAction::Stop));
        assert_eq!(FunctionAction::parse("nope"), None);
    }

    #[test]
    fn guided_function_run_completes_on_simulator() {
        let brand = brand_by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let f = by_id("oil-reset").unwrap();
        let run = run_function(&mut client, brand, f, FunctionAction::Run, None).unwrap();
        assert_eq!(run.action, FunctionAction::Run);
        assert_eq!(run.status, 2);
        assert_eq!(run.record, vec![2]);
        let actions: Vec<&str> = run.stages.iter().map(|s| s.action).collect();
        assert_eq!(actions, vec!["start", "status", "stop", "status"]);
        let statuses: Vec<u8> = run.stages.iter().map(|s| s.status).collect();
        assert_eq!(statuses, vec![1, 1, 2, 2]);

        // A full run is still blocked in real-vehicle read-only mode.
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::RealReadOnly);
        assert!(matches!(
            run_function(&mut client, brand, f, FunctionAction::Run, None),
            Err(Error::Blocked(_))
        ));
    }

    fn wp28_fixture_db(tag: &str) -> (std::path::PathBuf, crate::unified_db::UnifiedDb) {
        use std::fs;
        let dir = std::path::PathBuf::from("/tmp/opencode");
        fs::create_dir_all(&dir).expect("create /tmp/opencode");
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = dir.join(format!(
            "openlaunch_wp28_functions_{tag}_{}_{nanos}.sqlite",
            std::process::id()
        ));
        let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/unified_mini.sqlite");
        fs::copy(fixture, &path).expect("copy mini fixture");
        {
            let conn = rusqlite::Connection::open(&path).expect("open fixture writable");
            conn.execute_batch(
                "INSERT INTO routines(kind, identifier, name, description, ecu, routine_id, options, procedure, brand, source, confidence, tier) VALUES \
                 ('psa_re_routine','4059','Forced regeneration of the particle filter','DPF forced regeneration stationary','CMM/SID208','0x4059',NULL,NULL,'fiat','fixture-wp28','imported_unverified','psa_re'), \
                 ('psa_re_routine','7001','Oil service reset','Oil counter reset','CMM/SID208','0x7001',NULL,NULL,'fiat','fixture-wp28','imported_unverified',NULL), \
                 ('actuator_test','0301','Zzquarantine throttle placeholder','synthetic placeholder','0x12','0x0301',NULL,NULL,'fiat','data/global/erdesigns-delphi-obd/catalogs/fiat.json','imported_unverified','synthetic_placeholder'); \
                 INSERT INTO proxi_coding(kind, identifier, brand, feature, source, confidence, tier) VALUES \
                 ('proxi_byte','ZZQ_PROXI','fiat','quarantined proxi','fixture-wp28','imported_unverified','synthetic_placeholder'), \
                 ('proxi_byte','NORMAL_PROXI','fiat','Normal proxi byte','fixture-wp28','imported_unverified',NULL);",
            )
            .expect("insert routine fixture rows");
        }
        let db = UnifiedDb::open_read_only(&path).expect("open fixture read-only");
        (path, db)
    }

    #[test]
    fn wp28_db_catalog_queries_and_explicit_fallback() {
        let (path, db) = wp28_fixture_db("catalog");
        let dpf = catalog_for_brand(Some(&db), "fiat", Some("dpf")).expect("dpf catalog");
        assert_eq!(dpf.catalog_source, CATALOG_SOURCE_UNIFIED_DB);
        assert!(dpf.fallback_reason.is_none());
        assert_eq!(dpf.routines.len(), 1);
        let r = &dpf.routines[0];
        assert_eq!(r.identifier, "4059");
        assert_eq!(r.routine_id, Some(0x4059));
        assert_eq!(r.service_id, "0x31");
        assert_eq!(r.category, Some(RoutineCategory::Dpf));
        assert_eq!(r.preflight_profile, PreflightProfile::KoerStationary);
        assert!(r.executable);
        assert!(!r.vehicle_verified);
        assert!(r.preconditions.iter().any(|p| p.contains("RPM > 400")));
        assert!(json_to_string(&r.to_json()).contains("\"vehicle_verified\":false"));
        assert!(json_to_string(&r.to_json()).contains("UNVERIFIED (vehicle_verified:false)"));

        // Synthetic placeholder actuator row never appears in any category.
        let all = catalog_for_brand(Some(&db), "fiat", None).expect("all fiat");
        assert!(all.routines.iter().all(|x| x.identifier != "0301"));
        let actuators = catalog_for_brand(Some(&db), "fiat", Some("actuator"))
            .expect("actuator catalog");
        assert!(actuators.routines.iter().all(|x| x.identifier != "0301"));

        // proxi_coding bridge excludes synthetic placeholder rows too.
        let proxi = db_proxi_for_brand(&db, "fiat", None).expect("proxi rows");
        assert!(proxi.iter().any(|p| p.identifier == "NORMAL_PROXI"));
        assert!(proxi.iter().all(|p| p.identifier != "ZZQ_PROXI"));

        // Explicit builtin fallback is labelled and carries a reason.
        let fallback = catalog_for_brand(None, "fiat", None).expect("fallback catalog");
        assert_eq!(fallback.catalog_source, CATALOG_SOURCE_BUILTIN);
        assert!(fallback.fallback_reason.is_some());
        assert!(!fallback.routines.is_empty());
        assert!(fallback.routines.iter().all(|x| !x.vehicle_verified));

        // Missing DB routine lookup by identifier or routine id.
        let found = find_db_routine(&db, "fiat", "4059").unwrap().unwrap();
        assert_eq!(found.routine_id, Some(0x4059));
        assert!(find_db_routine(&db, "fiat", "no-such").unwrap().is_none());
        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    fn json_to_string(value: &Json) -> String {
        crate::json::stringify(value)
    }

    #[test]
    fn wp28_routine_gate_preview_and_real_write_preflight() {
        use crate::write_preflight::test_support::ScriptedProfileTransport;
        let (path, db) = wp28_fixture_db("gate");
        let routine = find_db_routine(&db, "fiat", "4059").unwrap().unwrap();
        drop(db);

        // Dry-run frames are pure and exact.
        assert_eq!(
            routine_action_frames(0x4059, FunctionAction::Start),
            vec![vec![0x31, 0x01, 0x40, 0x59]]
        );
        let preview = routine.to_preview_json(
            FunctionAction::Start,
            true,
            false,
            SafetyMode::RealReadOnly,
        );
        let preview_text = json_to_string(&preview);
        assert!(preview_text.contains("\"dry_run\":true"), "{preview_text}");
        assert!(preview_text.contains("\"planned_frames\":[\"31 01 40 59\"]"), "{preview_text}");
        assert!(preview_text.contains("\"vehicle_verified\":false"), "{preview_text}");

        // RealReadOnly / RealClearDtc cannot execute and never touch transport.
        for mode in [SafetyMode::RealReadOnly, SafetyMode::RealClearDtc] {
            assert!(matches!(
                ensure_routine_mode_allowed(mode),
                Err(Error::Blocked(_))
            ));
        }
        let brand = brand_by_id("fiat").unwrap();
        let mut transport = ScriptedProfileTransport::new(
            brand.ecus[0].request_id,
            brand.ecus[0].response_id,
        );
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
            let err = run_db_routine(
                &mut client,
                brand,
                &routine,
                FunctionAction::Start,
                None,
                None,
            )
            .unwrap_err();
            assert!(matches!(err, Error::Blocked(_)), "{err:?}");
        }
        assert!(transport.sent.is_empty(), "RealReadOnly must send zero frames");

        // RealWrite runs the DPF profile preflight first and then 0x31.
        let mut transport = ScriptedProfileTransport::new(
            brand.ecus[0].request_id,
            brand.ecus[0].response_id,
        );
        transport.set_voltage(13.0);
        transport.set_rpm(800.0);
        transport.set_coolant_c(85.0);
        let run = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            client.set_key_deriver(Box::new(crate::sim::sim_key_for_seed));
            run_db_routine(
                &mut client,
                brand,
                &routine,
                FunctionAction::Start,
                None,
                None,
            )
            .unwrap()
        };
        assert_eq!(run.routine_id, 0x4059);
        assert_eq!(run.status, 1);
        let preflight = run.preflight.expect("profile preflight report");
        assert_eq!(preflight.profile, PreflightProfile::KoerStationary);
        assert!(!preflight.vehicle_verified);
        assert!(!run.vehicle_verified);
        assert!(transport.sent.iter().any(|p| p == &vec![0x01, 0x42]));
        assert!(transport.sent.iter().any(|p| p == &vec![0x01, 0x0C]));
        assert!(transport
            .sent
            .iter()
            .any(|p| p == &vec![0x31, 0x01, 0x40, 0x59]));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn guided_function_is_blocked_in_real_mode() {
        let brand = brand_by_id("fiat").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::RealReadOnly);
        let f = by_id("dpf-regen").unwrap();
        match run_function(&mut client, brand, f, FunctionAction::Start, None) {
            Err(Error::Blocked(_)) => {}
            other => panic!("expected Blocked, got {other:?}"),
        }
        // Still nothing changed; reads remain available.
        assert_eq!(client.read_vin(brand.ecus[0].request_id).unwrap(), brand.vin);
    }
}
