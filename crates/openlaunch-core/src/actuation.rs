//! Guided actuation tests (bi-directional controls) using UDS
//! InputOutputControlByIdentifier (`0x2F`).
//!
//! Actuation tests are the "active test" / "component test" feature of a
//! Launch-class scan tool: energize a relay, sweep a fan or window motor,
//! then release control back to the ECU. The simulator implements all
//! actuators in this catalog; real-vehicle mode stays read-only because
//! service `0x2F` is blocked by the core [`SafetyMode`] gate.

use crate::brands::BrandProfile;
use crate::functions::{resolve_ecu_index, EcuRole};
use crate::json::Json;
use crate::sim::SESSION_EXTENDED;
use crate::transport::{Error, Result, SafetyMode, Transport};
use crate::uds::UdsClient;
use crate::unified_db::{classify_routine_category, ActuationRow, RoutineCategory, UnifiedDb};
use crate::write_preflight::{
    enforce_profile_preflight, PreflightProfile, ProfilePreflight,
};

/// Source label for DB-backed actuator rows.
pub const ACTUATOR_SOURCE_UNIFIED_DB: &str = "unified_db";
/// Source label for the explicit simulator fallback catalog.
pub const ACTUATOR_SOURCE_BUILTIN: &str = "builtin_simulator";

/// Value encoding accepted by an actuator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActuatorKind {
    /// On/off relay, lamp, lock or clutch (0 or 1).
    Toggle,
    /// 0..=100 percent (fan, wiper, window motor).
    Percent,
}

impl ActuatorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ActuatorKind::Toggle => "toggle",
            ActuatorKind::Percent => "percent",
        }
    }
}

/// One guided actuation test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Actuator {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// UDS InputOutputControlByIdentifier DID.
    pub did: u16,
    pub kind: ActuatorKind,
    pub role: EcuRole,
    /// Brand ids where the actuator is offered (subject to the ECU role
    /// resolving in the brand pack).
    pub brands: &'static [&'static str],
    pub notes: &'static str,
}

const ALL_BRANDS: &[&str] = &[
    "renault", "fiat", "ford", "vag", "hyundai", "kia", "toyota", "opel", "bmw", "mercedes",
];

/// Actuation test catalog (simulator-first).
pub static ACTUATORS: &[Actuator] = &[
    Actuator {
        id: "fuel-pump",
        name: "Fuel pump relay",
        description: "Energize the fuel pump relay to verify supply and listen for pump prime.",
        did: crate::sim::IO_FUEL_PUMP,
        kind: ActuatorKind::Toggle,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        notes: "Keep ignition on; do not run dry. Fuel pump may be audible with the engine off.",
    },
    Actuator {
        id: "cooling-fan",
        name: "Cooling fan speed",
        description: "Command the electric cooling fan to a percentage of maximum speed.",
        did: crate::sim::IO_COOLING_FAN,
        kind: ActuatorKind::Percent,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        notes: "Keep hands and tools clear of the fan blades while active.",
    },
    Actuator {
        id: "ac-clutch",
        name: "A/C compressor clutch",
        description: "Engage the A/C compressor clutch to verify clutch and relay operation.",
        did: crate::sim::IO_AC_CLUTCH,
        kind: ActuatorKind::Toggle,
        role: EcuRole::Engine,
        brands: ALL_BRANDS,
        notes: "Engine idling with A/C request on; watch for abnormal noise.",
    },
    Actuator {
        id: "horn",
        name: "Horn",
        description: "Sound the horn to test the relay, wiring and horn element.",
        did: crate::sim::IO_HORN,
        kind: ActuatorKind::Toggle,
        role: EcuRole::Body,
        brands: ALL_BRANDS,
        notes: "Short bursts only; avoid disturbing the workshop.",
    },
    Actuator {
        id: "headlamp-low",
        name: "Low beam headlamp",
        description: "Switch the low beam headlamp relay/control on or off.",
        did: crate::sim::IO_HEADLAMP_LOW,
        kind: ActuatorKind::Toggle,
        role: EcuRole::Body,
        brands: ALL_BRANDS,
        notes: "Verify both lamps and the dashboard illumination.",
    },
    Actuator {
        id: "turn-signal-left",
        name: "Left turn signal",
        description: "Activate the left indicator circuit for lamp/relay testing.",
        did: crate::sim::IO_TURN_SIGNAL_LEFT,
        kind: ActuatorKind::Toggle,
        role: EcuRole::Body,
        brands: ALL_BRANDS,
        notes: "Check front, rear and mirror repeaters.",
    },
    Actuator {
        id: "wiper",
        name: "Wiper speed",
        description: "Command the windshield wiper motor to a percentage of maximum speed.",
        did: crate::sim::IO_WIPER,
        kind: ActuatorKind::Percent,
        role: EcuRole::Body,
        brands: ALL_BRANDS,
        notes: "Keep the windshield wet to avoid scratching the glass.",
    },
    Actuator {
        id: "brake-lamp",
        name: "Brake lamps",
        description: "Energize the brake lamp circuit without pressing the pedal.",
        did: crate::sim::IO_BRAKE_LAMP,
        kind: ActuatorKind::Toggle,
        role: EcuRole::Body,
        brands: ALL_BRANDS,
        notes: "Check all three brake lamps and the high-mount lamp.",
    },
    Actuator {
        id: "door-lock",
        name: "Door lock actuators",
        description: "Lock or unlock the central locking actuators for a functional check.",
        did: crate::sim::IO_DOOR_LOCK,
        kind: ActuatorKind::Toggle,
        role: EcuRole::Body,
        brands: ALL_BRANDS,
        notes: "Keep doors clear of people and obstacles during actuation.",
    },
    Actuator {
        id: "window-front",
        name: "Front window motors",
        description: "Drive the front power windows to a percentage of travel for testing.",
        did: crate::sim::IO_WINDOW_FRONT,
        kind: ActuatorKind::Percent,
        role: EcuRole::Body,
        brands: ALL_BRANDS,
        notes: "Keep hands clear of the window travel path.",
    },
];

/// Find an actuator by catalog id (case-insensitive).
pub fn by_id(id: &str) -> Option<&'static Actuator> {
    ACTUATORS
        .iter()
        .find(|a| a.id.eq_ignore_ascii_case(id))
}

/// Actuators offered for a brand whose required ECU role resolves in the
/// brand pack.
pub fn for_brand(brand: &BrandProfile) -> Vec<&'static Actuator> {
    ACTUATORS
        .iter()
        .filter(|a| {
            a.brands.iter().any(|b| b.eq_ignore_ascii_case(brand.id))
                && resolve_ecu_index(brand, a.role).is_some()
        })
        .collect()
}

/// RAII guard around `0x2F` InputOutputControlByIdentifier. `short_term_adjust`
/// (0x03) or `freeze` (0x02) arms the guard; on `Drop` it best-effort sends
/// `2F <did_hi> <did_lo> 0x00` (ReturnControlToECU) so an actuator is released
/// even on timeout, error or panic. Callers may also call [`Self::release`]
/// explicitly to receive the ECU response.
pub struct IoControlGuard<'g, 't, T: Transport> {
    client: &'g mut UdsClient<'t, T>,
    request_id: u32,
    did: u16,
    active: bool,
    returned: bool,
}

impl<'g, 't, T: Transport> IoControlGuard<'g, 't, T> {
    pub fn new(client: &'g mut UdsClient<'t, T>, request_id: u32, did: u16) -> Self {
        IoControlGuard {
            client,
            request_id,
            did,
            active: false,
            returned: false,
        }
    }

    pub fn did(&self) -> u16 {
        self.did
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn has_returned_control(&self) -> bool {
        self.returned
    }

    /// Send `0x2F <did> 0x03 <state>` (shortTermAdjustment) and arm the guard
    /// for automatic `0x00` ReturnControlToECU on drop.
    pub fn short_term_adjust(&mut self, state: &[u8]) -> Result<Vec<u8>> {
        let record = self
            .client
            .input_output_control(self.request_id, self.did, 0x03, state)?;
        self.active = true;
        self.returned = false;
        Ok(record)
    }

    /// Send an arbitrary `0x2F` control parameter through the guard. 0x02
    /// (freeze) and 0x03 (shortTermAdjustment) arm the auto-return; 0x00
    /// explicitly returns control and disarms it.
    pub fn send(&mut self, control: u8, state: &[u8]) -> Result<Vec<u8>> {
        let record = self
            .client
            .input_output_control(self.request_id, self.did, control, state)?;
        match control {
            0x02 | 0x03 => {
                self.active = true;
                self.returned = false;
            }
            0x00 => {
                self.active = false;
                self.returned = true;
            }
            _ => {}
        }
        Ok(record)
    }

    /// Explicitly send ReturnControlToECU (`0x2F <did> 0x00`) and disarm the
    /// guard so `Drop` does not send a duplicate frame.
    pub fn release(mut self) -> Result<Vec<u8>> {
        self.active = false;
        let record = self
            .client
            .input_output_control(self.request_id, self.did, 0x00, &[])?;
        self.returned = true;
        Ok(record)
    }
}

impl<T: Transport> Drop for IoControlGuard<'_, '_, T> {
    fn drop(&mut self) {
        if self.active {
            self.active = false;
            let _ = self
                .client
                .input_output_control(self.request_id, self.did, 0x00, &[]);
            self.returned = true;
        }
    }
}

/// Result of one actuation command.
#[derive(Clone, Debug, PartialEq)]
pub struct ActuationRun {
    pub actuator_id: &'static str,
    pub actuator_name: &'static str,
    pub did: u16,
    pub ecu_index: usize,
    pub ecu_name: &'static str,
    /// Command as requested (`on`, `off`, `50`, `release`, `reset`, `freeze`).
    pub command: String,
    /// Effective IO-control parameter echoed by the ECU (0x00..0x03).
    pub control: u8,
    /// Current actuator state returned by the ECU.
    pub state: Vec<u8>,
    /// Full response bytes after the `6F <did>` echo.
    pub record: Vec<u8>,
    /// RealWrite profile preflight report (None in simulation).
    pub preflight: Option<ProfilePreflight>,
    pub dry_run: bool,
    pub sent: bool,
    pub vehicle_verified: bool,
}

fn parse_command(
    actuator: &'static Actuator,
    raw: &str,
) -> Result<(String, u8, Vec<u8>)> {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "release" | "return" => return Ok((lower, 0x00, Vec::new())),
        "reset" => return Ok((lower, 0x01, Vec::new())),
        "freeze" => return Ok((lower, 0x02, Vec::new())),
        _ => {}
    }
    let value: u8 = match (actuator.kind, lower.as_str()) {
        (ActuatorKind::Toggle, "on") => 1,
        (ActuatorKind::Toggle, "off") => 0,
        (ActuatorKind::Percent, "on") | (ActuatorKind::Percent, "max") => 100,
        (ActuatorKind::Percent, "off") | (ActuatorKind::Percent, "min") => 0,
        _ => {
            let parsed = lower.parse::<u16>().map_err(|_| {
                Error::Protocol(format!(
                    "bad actuator value '{raw}' for {} (expected on|off|release|reset|freeze{})",
                    actuator.id,
                    if actuator.kind == ActuatorKind::Percent {
                        "|0..100"
                    } else {
                        ""
                    }
                ))
            })?;
            let max = if actuator.kind == ActuatorKind::Toggle { 1 } else { 100 };
            if parsed > max {
                return Err(Error::Protocol(format!(
                    "actuator value {parsed} out of range 0..={max} for {}",
                    actuator.id
                )));
            }
            parsed as u8
        }
    };
    Ok((lower, 0x03, vec![value]))
}

/// Run an actuation command with full WP28 gating.
///
/// Gate: RealReadOnly / RealClearDtc are blocked before any transport frame;
/// RealWrite requires a successful [`PreflightProfile`] read and wraps the
/// `0x2F` command in [`IoControlGuard`] so `0x00` ReturnControlToECU is sent
/// on exit. Simulation remains available for tests/demos.
pub fn run_actuation<T: Transport>(
    client: &mut UdsClient<T>,
    brand: &'static BrandProfile,
    actuator: &'static Actuator,
    command: &str,
    ecu_index_override: Option<usize>,
) -> Result<ActuationRun> {
    run_actuation_profiled(
        client,
        brand,
        actuator,
        command,
        ecu_index_override,
        None,
    )
}

/// Profile-overridable variant of [`run_actuation`].
pub fn run_actuation_profiled<T: Transport>(
    client: &mut UdsClient<T>,
    brand: &'static BrandProfile,
    actuator: &'static Actuator,
    command: &str,
    ecu_index_override: Option<usize>,
    profile_override: Option<PreflightProfile>,
) -> Result<ActuationRun> {
    if !actuator
        .brands
        .iter()
        .any(|b| b.eq_ignore_ascii_case(brand.id))
    {
        return Err(Error::Protocol(format!(
            "actuator '{}' is not offered for brand '{}'",
            actuator.id, brand.id
        )));
    }
    if matches!(client.mode(), SafetyMode::RealReadOnly | SafetyMode::RealClearDtc) {
        return Err(Error::Blocked(format!(
            "actuation is blocked in {} mode (requires --allow-write/RealWrite + PreflightProfile + IoControlGuard; use --dry-run to preview)",
            client.mode().as_str()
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
        None => resolve_ecu_index(brand, actuator.role).ok_or_else(|| {
            Error::Protocol(format!(
                "brand {} has no {} ECU in its profile for actuator '{}'",
                brand.id,
                actuator.role.as_str(),
                actuator.id
            ))
        })?,
    };
    let ecu = &brand.ecus[ecu_index];
    let (command, control, state) = parse_command(actuator, command)?;
    let profile = profile_override.unwrap_or(PreflightProfile::KoeoStandard);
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
    let record = if client.mode() == SafetyMode::RealWrite {
        let mut guard = IoControlGuard::new(client, ecu.request_id, actuator.did);
        guard.send(control, &state)?
    } else {
        // Simulation keeps the simulator's stateful demo semantics (tests
        // inspect state across consecutive commands); RealWrite always uses
        // the RAII IoControlGuard auto-return.
        client.input_output_control(ecu.request_id, actuator.did, control, &state)?
    };
    let actual_control = record.first().copied().unwrap_or(0);
    let actual_state = record.get(1..).unwrap_or(&[]).to_vec();
    Ok(ActuationRun {
        actuator_id: actuator.id,
        actuator_name: actuator.name,
        did: actuator.did,
        ecu_index,
        ecu_name: ecu.name,
        command,
        control: actual_control,
        state: actual_state,
        record,
        preflight,
        dry_run: false,
        sent: true,
        vehicle_verified: false,
    })
}

/// Pure dry-run preview for an actuation command (no transport calls).
pub fn preview_actuation(
    brand: &'static BrandProfile,
    actuator: &'static Actuator,
    command: &str,
    ecu_index_override: Option<usize>,
    profile_override: Option<PreflightProfile>,
) -> Result<Json> {
    if !actuator
        .brands
        .iter()
        .any(|b| b.eq_ignore_ascii_case(brand.id))
    {
        return Err(Error::Protocol(format!(
            "actuator '{}' is not offered for brand '{}'",
            actuator.id, brand.id
        )));
    }
    let ecu_index = match ecu_index_override {
        Some(i) if i < brand.ecus.len() => i,
        Some(i) => {
            return Err(Error::Protocol(format!(
                "ecu_index {i} out of range for brand {}",
                brand.id
            )))
        }
        None => resolve_ecu_index(brand, actuator.role).ok_or_else(|| {
            Error::Protocol(format!(
                "brand {} has no {} ECU in its profile for actuator '{}'",
                brand.id,
                actuator.role.as_str(),
                actuator.id
            ))
        })?,
    };
    let ecu = &brand.ecus[ecu_index];
    let (command, control, state) = parse_command(actuator, command)?;
    let profile = profile_override.unwrap_or(PreflightProfile::KoeoStandard);
    let mut frame = vec![
        0x2F,
        (actuator.did >> 8) as u8,
        actuator.did as u8,
        control,
    ];
    frame.extend_from_slice(&state);
    let frames: Vec<Json> = if control == 0x00 {
        vec![Json::String(hex_frame(&frame))]
    } else {
        let return_frame = vec![0x2F, (actuator.did >> 8) as u8, actuator.did as u8, 0x00];
        vec![
            Json::String(hex_frame(&frame)),
            Json::String(hex_frame(&return_frame)),
        ]
    };
    Ok(Json::Object(vec![
        ("actuator_id".into(), Json::String(actuator.id.into())),
        ("actuator_name".into(), Json::String(actuator.name.into())),
        ("brand".into(), Json::String(brand.id.into())),
        ("did".into(), Json::String(format!("0x{:04X}", actuator.did))),
        ("ecu_index".into(), Json::Number(ecu_index as f64)),
        ("ecu_name".into(), Json::String(ecu.name.into())),
        ("action".into(), Json::String(command)),
        ("control".into(), Json::String(format!("0x{control:02X}"))),
        (
            "state".into(),
            Json::String(
                state
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
        ),
        ("dry_run".into(), Json::Bool(true)),
        ("executed".into(), Json::Bool(false)),
        ("sent".into(), Json::Bool(false)),
        ("guard".into(), Json::String("IoControlGuard auto 0x2F 0x00".into())),
        (
            "preflight_profile".into(),
            Json::String(profile.as_str().into()),
        ),
        ("planned_frames".into(), Json::Array(frames)),
        ("vehicle_verified".into(), Json::Bool(false)),
    ]))
}

fn hex_frame(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_hex_did(raw: &str) -> Option<u16> {
    let digits = raw
        .trim()
        .strip_prefix("0x")
        .or_else(|| raw.trim().strip_prefix("0X"))
        .unwrap_or(raw.trim());
    if digits.is_empty()
        || digits.len() > 4
        || !digits.chars().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    u16::from_str_radix(digits, 16).ok()
}

/// One DB-backed actuator / IO-control candidate (from `routines`,
/// `dids_pids` or `proxi_coding`) with explicit source labels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbActuator {
    pub row: ActuationRow,
    pub identifier_hex: Option<u16>,
    pub protocol_hint: String,
    pub category: Option<RoutineCategory>,
    pub preconditions: Vec<String>,
    pub preflight_profile: PreflightProfile,
    pub executable: bool,
    pub catalog_source: &'static str,
    pub vehicle_verified: bool,
}

impl DbActuator {
    pub fn from_row(row: ActuationRow) -> Self {
        let identifier_hex = parse_hex_did(&row.identifier);
        let category = classify_routine_category(
            &row.kind,
            &row.identifier,
            row.name.as_deref().unwrap_or(""),
            row.description.as_deref().unwrap_or(""),
            row.options.as_deref().unwrap_or(""),
            row.procedure.as_deref().unwrap_or(""),
            &row.extra,
        )
        .or(Some(RoutineCategory::Actuator));
        let preflight_profile = category
            .map(RoutineCategory::preflight_profile)
            .unwrap_or(PreflightProfile::KoeoStandard);
        let preconditions: Vec<String> = category
            .map(|c| c.preconditions().iter().map(|s| (*s).to_string()).collect())
            .unwrap_or_else(|| {
                vec!["Confirm DID/control parameter on vehicle (vehicle_verified:false)".into()]
            });
        let kind_lower = row.kind.to_ascii_lowercase();
        let protocol_hint = if row.source_table == "dids_pids"
            && (kind_lower.contains("ioctl") || kind_lower.contains("actuat"))
        {
            "ioctl_0x2f_or_0x30".to_string()
        } else if kind_lower.contains("actuationtest")
            || kind_lower.contains("addfunction")
            || row.extra.contains("request_hex")
        {
            "raw_request_hex".to_string()
        } else if kind_lower.contains("actuator_test") {
            "uds_0x2f_candidate".to_string()
        } else {
            "ioctl_reference".to_string()
        };
        let executable = identifier_hex.is_some()
            && matches!(
                protocol_hint.as_str(),
                "ioctl_0x2f_or_0x30" | "uds_0x2f_candidate"
            );
        DbActuator {
            row,
            identifier_hex,
            protocol_hint,
            category,
            preconditions,
            preflight_profile,
            executable,
            catalog_source: ACTUATOR_SOURCE_UNIFIED_DB,
            vehicle_verified: false,
        }
    }

    pub fn to_json(&self) -> Json {
        let pre: Vec<Json> = self
            .preconditions
            .iter()
            .map(|p| Json::String(p.clone()))
            .collect();
        let mut obj = match self.row.to_json() {
            Json::Object(entries) => entries,
            _ => Vec::new(),
        };
        obj.extend([
            (
                "identifier_hex".into(),
                self.identifier_hex
                    .map_or(Json::Null, |v| Json::String(format!("0x{v:04X}"))),
            ),
            (
                "protocol_hint".into(),
                Json::String(self.protocol_hint.clone()),
            ),
            (
                "category".into(),
                self.category
                    .map_or(Json::Null, |c| Json::String(c.as_str().into())),
            ),
            ("preconditions".into(), Json::Array(pre)),
            (
                "preflight_profile".into(),
                Json::String(self.preflight_profile.as_str().into()),
            ),
            ("executable".into(), Json::Bool(self.executable)),
            (
                "catalog_source".into(),
                Json::String(self.catalog_source.into()),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
            (
                "vehicle_verified_badge".into(),
                Json::String("UNVERIFIED (vehicle_verified:false)".into()),
            ),
        ]);
        Json::Object(obj)
    }
}

/// Catalog of DB-backed actuator rows with explicit source/fallback label.
#[derive(Clone, Debug)]
pub struct ActuationCatalog {
    pub catalog_source: &'static str,
    pub fallback_reason: Option<String>,
    pub actuators: Vec<DbActuator>,
}

/// Query DB-backed actuation rows for a brand (optional category filter).
/// Synthetic placeholder rows are excluded by `UnifiedDb::actuation_rows_for`.
pub fn db_actuators_for(
    db: &UnifiedDb,
    brand: Option<&str>,
    category: Option<&str>,
) -> Result<Vec<DbActuator>> {
    let rows = db.actuation_rows_for(brand, category)?;
    Ok(rows.into_iter().map(DbActuator::from_row).collect())
}

fn builtin_actuators_for(
    brand: &'static BrandProfile,
    category: Option<&str>,
) -> Result<Vec<DbActuator>> {
    if let Some(raw) = category {
        if !raw.trim().is_empty() {
            let parsed = RoutineCategory::parse(raw).ok_or_else(|| {
                Error::Protocol(format!(
                    "unknown routine category '{raw}' (try: {})",
                    crate::unified_db::ROUTINE_CATEGORIES.join("|")
                ))
            })?;
            if parsed != RoutineCategory::Actuator {
                return Ok(Vec::new());
            }
        }
    }
    let mut out = Vec::new();
    for a in for_brand(brand) {
        let row = ActuationRow {
            source_table: "builtin_simulator".to_string(),
            kind: "builtin_actuator".to_string(),
            identifier: a.id.to_string(),
            name: Some(a.name.to_string()),
            description: Some(a.description.to_string()),
            brand: brand.id.to_string(),
            ecu: Some(a.role.as_str().to_string()),
            routine_id: None,
            options: None,
            procedure: None,
            extra: format!("{{\"kind\":\"{}\"}}", a.kind.as_str()),
            source: "simulator:catalog".to_string(),
            confidence: "simulator".to_string(),
            vehicle_verified: false,
        };
        let category = RoutineCategory::Actuator;
        out.push(DbActuator {
            row,
            identifier_hex: Some(a.did),
            protocol_hint: "uds_0x2f".to_string(),
            category: Some(category),
            preconditions: category
                .preconditions()
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            preflight_profile: PreflightProfile::KoeoStandard,
            executable: true,
            catalog_source: ACTUATOR_SOURCE_BUILTIN,
            vehicle_verified: false,
        });
    }
    Ok(out)
}

/// DB-backed actuator catalog with explicit fallback to the safe builtin
/// simulator catalog when no database is available.
pub fn catalog_for_brand(
    db: Option<&UnifiedDb>,
    brand: &'static BrandProfile,
    category: Option<&str>,
) -> Result<ActuationCatalog> {
    if let Some(db) = db {
        let actuators = db_actuators_for(db, Some(brand.id), category)?;
        return Ok(ActuationCatalog {
            catalog_source: ACTUATOR_SOURCE_UNIFIED_DB,
            fallback_reason: None,
            actuators,
        });
    }
    Ok(ActuationCatalog {
        catalog_source: ACTUATOR_SOURCE_BUILTIN,
        fallback_reason: Some(
            "unified SQLite database not available/found; using builtin simulator catalog"
                .to_string(),
        ),
        actuators: builtin_actuators_for(brand, category)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::{by_id as brand_by_id, BRANDS};
    use crate::sim::{io_control_meta, MockTransport};
    use crate::transport::Error;

    #[test]
    fn catalog_is_consistent_with_simulator_io_controls() {
        let mut ids = std::collections::BTreeSet::new();
        let mut dids = std::collections::BTreeSet::new();
        for a in ACTUATORS {
            assert!(ids.insert(a.id), "duplicate actuator id {}", a.id);
            assert!(dids.insert(a.did), "duplicate actuator DID for {}", a.id);
            let (name, max) = io_control_meta(a.did).expect("simulator IO DID");
            assert!(!name.is_empty());
            assert_eq!(a.kind == ActuatorKind::Toggle, max == 1, "{}", a.id);
            assert!(!a.description.is_empty() && !a.notes.is_empty());
            assert!(!a.brands.is_empty());
            for b in a.brands {
                assert!(brand_by_id(b).is_some(), "unknown brand {b}");
            }
        }
        assert!(by_id("HORN").is_some());
        assert!(by_id("nope").is_none());
        let renault = brand_by_id("renault").unwrap();
        assert_eq!(for_brand(renault).len(), ACTUATORS.len());
        for brand in BRANDS {
            assert!(!for_brand(brand).is_empty(), "{} has no actuators", brand.id);
            for a in for_brand(brand) {
                assert!(resolve_ecu_index(brand, a.role).is_some());
            }
        }
    }

    #[test]
    fn toggle_and_percent_actuation_in_simulator() {
        let brand = brand_by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);

        let horn = by_id("horn").unwrap();
        let on = run_actuation(&mut client, brand, horn, "on", None).unwrap();
        assert_eq!(on.ecu_index, 2);
        assert_eq!(on.ecu_name, "Body (UCH)");
        assert_eq!(on.control, 0x03);
        assert_eq!(on.state, vec![1]);
        let off = run_actuation(&mut client, brand, horn, "off", None).unwrap();
        assert_eq!(off.state, vec![0]);
        assert!(matches!(
            run_actuation(&mut client, brand, horn, "50", None),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            run_actuation(&mut client, brand, horn, "nope", None),
            Err(Error::Protocol(_))
        ));

        let fan = by_id("cooling-fan").unwrap();
        let half = run_actuation(&mut client, brand, fan, "55", None).unwrap();
        assert_eq!(half.ecu_index, 0);
        assert_eq!(half.state, vec![55]);
        let max = run_actuation(&mut client, brand, fan, "on", None).unwrap();
        assert_eq!(max.state, vec![100]);
        assert!(matches!(
            run_actuation(&mut client, brand, fan, "101", None),
            Err(Error::Protocol(_))
        ));

        let freeze = run_actuation(&mut client, brand, fan, "freeze", None).unwrap();
        assert_eq!(freeze.control, 0x02);
        assert_eq!(freeze.state, vec![100]);
        let reset = run_actuation(&mut client, brand, fan, "reset", None).unwrap();
        assert_eq!(reset.control, 0x01);
        assert_eq!(reset.state, vec![0]);
        let release = run_actuation(&mut client, brand, fan, "release", None).unwrap();
        assert_eq!(release.control, 0x00);
        assert!(release.state.is_empty());

        let src = brand_by_id("renault").unwrap();
        let manual = run_actuation(&mut client, src, horn, "on", Some(0)).unwrap();
        assert_eq!(manual.ecu_index, 0);
        assert!(run_actuation(&mut client, src, horn, "on", Some(99)).is_err());
    }

    fn wp28_actuation_fixture_db(tag: &str) -> (std::path::PathBuf, UnifiedDb) {
        use std::fs;
        let dir = std::path::PathBuf::from("/tmp/opencode");
        fs::create_dir_all(&dir).expect("create /tmp/opencode");
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = dir.join(format!(
            "openlaunch_wp28_actuation_{tag}_{}_{nanos}.sqlite",
            std::process::id()
        ));
        let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/unified_mini.sqlite");
        fs::copy(fixture, &path).expect("copy mini fixture");
        {
            let conn = rusqlite::Connection::open(&path).expect("open fixture writable");
            conn.execute_batch(
                "INSERT INTO routines(kind, identifier, name, description, ecu, routine_id, brand, source, confidence, tier) VALUES \
                 ('actuator_test','F002','Cooling fan test','real actuator test','0x12','0xF002','fiat','fixture-wp28','imported_unverified',NULL), \
                 ('actuator_test','0301','Zzquarantine actuator placeholder','synthetic erdesigns placeholder','0x12','0x0301','fiat','data/global/erdesigns-delphi-obd/catalogs/fiat.json','imported_unverified','synthetic_placeholder'), \
                 ('gds4all_actuationtest','9001#ACT0001','GDS4ALL actuation','raw request test','9001','110','hyundai','fixture-wp28','imported_unverified',NULL); \
                 INSERT INTO dids_pids(kind, identifier, name, description, brand, ecu, source, confidence, tier) VALUES \
                 ('psa_re_ioctl','01','Coolant pump control','real actuator test','fiat','BECH/HEATER_AUX','fixture-wp28','imported_unverified','psa_re'), \
                 ('psa_re_ioctl','0F02','Zzquarantine ioctl','synthetic actuator placeholder','fiat','BECH/HEATER_AUX','fixture-wp28','imported_unverified','synthetic_placeholder');",
            )
            .expect("insert actuation fixture rows");
        }
        let db = UnifiedDb::open_read_only(&path).expect("open fixture read-only");
        (path, db)
    }

    #[test]
    fn wp28_db_actuation_catalog_and_fallback_labels() {
        let (path, db) = wp28_actuation_fixture_db("catalog");
        let rows = db_actuators_for(&db, Some("fiat"), None).expect("db actuators");
        assert!(rows.iter().any(|a| {
            a.row.source_table == "routines" && a.row.identifier == "F002"
        }));
        assert!(rows.iter().any(|a| {
            a.row.source_table == "dids_pids" && a.row.identifier == "01"
        }));
        assert!(
            rows.iter().all(|a| a.row.identifier != "0301" && a.row.identifier != "0F02"),
            "synthetic placeholder leaked: {rows:?}"
        );
        assert!(rows.iter().all(|a| !a.vehicle_verified));
        let text = crate::json::stringify(&rows[0].to_json());
        assert!(text.contains("\"vehicle_verified\":false"), "{text}");
        assert!(text.contains("UNVERIFIED (vehicle_verified:false)"), "{text}");

        let fiat = brand_by_id("fiat").unwrap();
        let fallback = catalog_for_brand(None, fiat, None).expect("fallback catalog");
        assert_eq!(fallback.catalog_source, ACTUATOR_SOURCE_BUILTIN);
        assert!(fallback.fallback_reason.is_some());
        assert!(!fallback.actuators.is_empty());
        assert!(fallback
            .actuators
            .iter()
            .all(|a| a.catalog_source == ACTUATOR_SOURCE_BUILTIN && !a.vehicle_verified));
        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn wp28_io_control_guard_auto_returns_and_realwrite_preflights() {
        use crate::write_preflight::test_support::ScriptedProfileTransport;
        let brand = brand_by_id("fiat").unwrap();
        let horn = by_id("horn").unwrap();
        let req = brand.ecus[0].request_id;
        let resp = brand.ecus[0].response_id;

        // Guard drop sends ReturnControlToECU (0x2F did 0x00) after 0x03.
        let mut transport = ScriptedProfileTransport::new(req, resp);
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            client.diagnostic_session_control(req, SESSION_EXTENDED).unwrap();
            client.security_access_auto(req, 0x01).unwrap();
            let mut guard = IoControlGuard::new(&mut client, req, horn.did);
            let rec = guard.short_term_adjust(&[1]).unwrap();
            assert_eq!(rec, vec![0x03, 0x01]);
            assert!(guard.is_active());
        }
        assert_eq!(
            transport.sent.last(),
            Some(&vec![
                0x2F,
                (horn.did >> 8) as u8,
                horn.did as u8,
                0x00
            ])
        );
        assert!(transport.sent.iter().any(|p| p
            == &vec![0x2F, (horn.did >> 8) as u8, horn.did as u8, 0x03, 0x01]));

        // Explicit release avoids a duplicate auto-return frame.
        let mut transport = ScriptedProfileTransport::new(req, resp);
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            client.diagnostic_session_control(req, SESSION_EXTENDED).unwrap();
            client.security_access_auto(req, 0x01).unwrap();
            let mut guard = IoControlGuard::new(&mut client, req, horn.did);
            guard.short_term_adjust(&[1]).unwrap();
            guard.release().unwrap();
        }
        let returns = transport
            .sent
            .iter()
            .filter(|p| p.len() >= 4 && p[0] == 0x2F && p[3] == 0x00)
            .count();
        assert_eq!(returns, 1);

        // RealReadOnly run_actuation is blocked with zero frames.
        let mut transport = ScriptedProfileTransport::new(req, resp);
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
            assert!(matches!(
                run_actuation(&mut client, brand, horn, "on", None),
                Err(Error::Blocked(_))
            ));
        }
        assert!(transport.sent.is_empty());

        // RealWrite runs PreflightProfile, then 0x2F 0x03 and guard auto 0x00.
        let mut transport = ScriptedProfileTransport::new(req, resp);
        transport.set_voltage(12.6);
        transport.set_rpm(0.0);
        let run = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            client.set_key_deriver(Box::new(crate::sim::sim_key_for_seed));
            // Use the Engine ECU (0x7E0) so the scripted transport on the
            // primary OBD/UDS ids answers both preflight and 0x2F.
            run_actuation(&mut client, brand, horn, "on", Some(0)).unwrap()
        };
        assert_eq!(run.did, horn.did);
        assert_eq!(run.control, 0x03);
        let preflight = run.preflight.expect("preflight report");
        assert_eq!(preflight.profile, PreflightProfile::KoeoStandard);
        assert!(!preflight.vehicle_verified);
        assert!(transport.sent.iter().any(|p| p == &vec![0x01, 0x42]));
        assert!(transport.sent.iter().any(|p| p == &vec![0x01, 0x0C]));
        assert!(transport.sent.iter().any(|p| p
            == &vec![0x2F, (horn.did >> 8) as u8, horn.did as u8, 0x03, 0x01]));
        assert_eq!(
            transport.sent.last(),
            Some(&vec![0x2F, (horn.did >> 8) as u8, horn.did as u8, 0x00])
        );

        // Dry-run preview sends no frames and carries the guard plan.
        let preview = preview_actuation(brand, horn, "on", None, None).unwrap();
        let text = crate::json::stringify(&preview);
        assert!(text.contains("\"dry_run\":true"), "{text}");
        assert!(text.contains("2F F0 04 03 01"), "{text}");
        assert!(text.contains("2F F0 04 00"), "{text}");
        assert!(text.contains("\"vehicle_verified\":false"), "{text}");
    }

    #[test]
    fn actuation_is_blocked_in_real_mode() {
        let brand = brand_by_id("ford").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::RealReadOnly);
        let horn = by_id("horn").unwrap();
        match run_actuation(&mut client, brand, horn, "on", None) {
            Err(Error::Blocked(_)) => {}
            other => panic!("expected Blocked, got {other:?}"),
        }
        assert_eq!(client.read_vin(brand.ecus[0].request_id).unwrap(), brand.vin);
    }
}
