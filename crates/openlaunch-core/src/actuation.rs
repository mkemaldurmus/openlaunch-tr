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
use crate::sim::{sim_key_for_seed, SESSION_EXTENDED};
use crate::transport::{Error, Result, SafetyMode, Transport};
use crate::uds::UdsClient;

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

/// Result of one actuation command.
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// Run an actuation command against `brand`.
///
/// In simulation mode the runner enters the extended session and unlocks
/// SecurityAccess level 1 before sending `0x2F`; in real mode the request is
/// sent directly so the core read-only gate blocks it before the bus.
pub fn run_actuation<T: Transport>(
    client: &mut UdsClient<T>,
    brand: &'static BrandProfile,
    actuator: &'static Actuator,
    command: &str,
    ecu_index_override: Option<usize>,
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
    if client.mode() == SafetyMode::Simulation {
        client.diagnostic_session_control(ecu.request_id, SESSION_EXTENDED)?;
        client.security_access(ecu.request_id, 0x01, sim_key_for_seed)?;
    }
    let record = client.input_output_control(ecu.request_id, actuator.did, control, &state)?;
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
