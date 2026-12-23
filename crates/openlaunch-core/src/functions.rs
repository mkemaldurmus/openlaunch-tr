//! Guided service-function catalog (Launch-style "special functions").
//!
//! Each function maps a workshop-friendly action to a UDS RoutineControl
//! (`0x31`) routine id, a preferred ECU role and brand availability. The
//! catalog is simulator-first: the in-memory ECU answers every routine in
//! [`crate::sim::ROUTINES`], and real-vehicle mode stays read-only because
//! RoutineControl is still blocked by the core [`crate::transport::SafetyMode`]
//! gate before any frame reaches the transport.

use crate::brands::BrandProfile;
use crate::sim::sim_key_for_seed;
use crate::sim::SESSION_EXTENDED;
use crate::transport::{Error, Result, SafetyMode, Transport};
use crate::uds::UdsClient;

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
#[derive(Clone, Debug, PartialEq, Eq)]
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
}

/// Execute a guided function action against `brand`.
///
/// In simulation mode the runner performs the usual extended-session +
/// SecurityAccess level 1 unlock first, then sends RoutineControl. In real
/// mode it sends RoutineControl directly so the read-only gate blocks it
/// without touching the bus.
pub fn run_function<T: Transport>(
    client: &mut UdsClient<T>,
    brand: &'static BrandProfile,
    function: &'static ServiceFunction,
    action: FunctionAction,
    ecu_index_override: Option<usize>,
) -> Result<FunctionRun> {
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
    if client.mode() == SafetyMode::Simulation {
        client.diagnostic_session_control(ecu.request_id, SESSION_EXTENDED)?;
        client.security_access(ecu.request_id, 0x01, sim_key_for_seed)?;
    }
    let mut stages = Vec::new();
    let mut exchange = |client: &mut UdsClient<T>, stage: &'static str, sub: u8| -> Result<u8> {
        let record = match sub {
            0x01 => client.start_routine(ecu.request_id, function.routine_id)?,
            0x02 => client.stop_routine(ecu.request_id, function.routine_id)?,
            _ => client.routine_results(ecu.request_id, function.routine_id)?,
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
            // Guided flow: start the routine, poll its status, and in the
            // simulator finalize a still-running routine via stop before
            // reporting the final result. In real mode the very first start
            // request is blocked by the core read-only gate.
            exchange(client, "start", 0x01)?;
            let status = exchange(client, "status", 0x03)?;
            if status == 1 {
                exchange(client, "stop", 0x02)?;
                exchange(client, "status", 0x03)?;
            }
        }
    }
    drop(exchange);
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
    })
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
