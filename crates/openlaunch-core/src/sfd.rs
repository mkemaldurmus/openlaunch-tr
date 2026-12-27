//! Legitimate VAG SFD / Gateway Firewall helper (WP28 Track 2).
//!
//! Scope and honesty rules:
//! * Read-only ISO 14229-1:2020 `0x29 0x08` (`AuthenticationConfiguration`)
//!   capability probe is allowed in [`SafetyMode::RealReadOnly`] through the
//!   normal [`crate::uds::UdsClient`] safety gate. All other `0x29`
//!   subfunctions remain blocked in real tiers (fail-closed).
//! * Diagnostic Firewall / SFD status metadata references the verified ASAM
//!   ODX identifiers (`IDE13754`, `MAS16867`, `MAS16875`, `IDE04447`,
//!   `MAS16866`, optional `IDE16611`, and `MAS18157`..`MAS18164`). Their
//!   underlying 16-bit raw DID/RID values are ODX-container-dependent and
//!   **never hardcoded** here; callers resolve them from their own ODX table
//!   or supply them explicitly.
//! * SFD state ([`SfdState`]) is deliberately separate from legacy
//!   `0x27` SecurityAccess state.
//! * User-supplied offline SFD tokens are only submitted in
//!   [`SafetyMode::RealWrite`] (`--allow-write`) through an explicit
//!   ODX-resolved RoutineControl startRoutine binding, with the caller's token
//!   bytes sent unchanged. This module never generates, forges or derives
//!   tokens or keys; offline token generation is cryptographically impossible
//!   without Volkswagen's private signing keys.
//! * `vehicle_verified: false` everywhere: the wire formats of the
//!   ODX-resolved raw IDs and token/challenge payloads are not confirmed on a
//!   real vehicle by OpenLaunch TR.

use crate::json::{self, Json};
use crate::transport::{Error, Result, SafetyMode, Transport};
use crate::uds::UdsClient;

/// Provenance summary for VAG SFD helpers.
pub const SFD_PROVENANCE: &str =
    "WP28_HUNT_VAG_SFD (Ross-Tech Wiki SFD / VCDS tour; ISO 14229-1:2020)";
/// Always `false`: reference metadata/flow only, never vehicle-verified here.
pub const SFD_VEHICLE_VERIFIED: bool = false;
/// ISO 14229-1:2020 Authentication service id.
pub const SFD_AUTHENTICATION_SERVICE: u8 = 0x29;
/// ISO 14229-1:2020 `authenticationConfiguration` subfunction.
pub const SFD_AUTHENTICATION_CONFIGURATION_SUBFUNCTION: u8 = 0x08;
/// Positive response service id for `0x29` (`0x29 + 0x40`).
pub const SFD_AUTHENTICATION_POSITIVE_RESPONSE: u8 = 0x69;

/// Broad category of an SFD / Gateway Firewall ASAM ODX identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SfdAsamCategory {
    /// Gateway `19` Diagnostic Firewall / Filter status identifier.
    DiagnosticFilter,
    /// Gateway `19` temporary filter deactivation identifier (optional).
    GatewayFilterDeactivation,
    /// SFD status / unlock countdown identifier.
    SfdStatusCountdown,
}

/// ASAM ODX identifiers verified by the WP28 hunt (Ross-Tech Wiki).
///
/// The raw DID/RID behind each identifier must be resolved from the ECU's ODX
/// container; this enum carries no raw hex defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SfdAsamId {
    Ide13754,
    Mas16867,
    Mas16875,
    Ide04447,
    Mas16866,
    Ide16611,
    Mas18157,
    Mas18158,
    Mas18159,
    Mas18160,
    Mas18161,
    Mas18162,
    Mas18163,
    Mas18164,
}

impl SfdAsamId {
    /// All supported ASAM identifiers.
    pub const ALL: [SfdAsamId; 14] = [
        SfdAsamId::Ide13754,
        SfdAsamId::Mas16867,
        SfdAsamId::Mas16875,
        SfdAsamId::Ide04447,
        SfdAsamId::Mas16866,
        SfdAsamId::Ide16611,
        SfdAsamId::Mas18157,
        SfdAsamId::Mas18158,
        SfdAsamId::Mas18159,
        SfdAsamId::Mas18160,
        SfdAsamId::Mas18161,
        SfdAsamId::Mas18162,
        SfdAsamId::Mas18163,
        SfdAsamId::Mas18164,
    ];

    /// Canonical uppercase ASAM identifier string.
    pub fn as_str(self) -> &'static str {
        match self {
            SfdAsamId::Ide13754 => "IDE13754",
            SfdAsamId::Mas16867 => "MAS16867",
            SfdAsamId::Mas16875 => "MAS16875",
            SfdAsamId::Ide04447 => "IDE04447",
            SfdAsamId::Mas16866 => "MAS16866",
            SfdAsamId::Ide16611 => "IDE16611",
            SfdAsamId::Mas18157 => "MAS18157",
            SfdAsamId::Mas18158 => "MAS18158",
            SfdAsamId::Mas18159 => "MAS18159",
            SfdAsamId::Mas18160 => "MAS18160",
            SfdAsamId::Mas18161 => "MAS18161",
            SfdAsamId::Mas18162 => "MAS18162",
            SfdAsamId::Mas18163 => "MAS18163",
            SfdAsamId::Mas18164 => "MAS18164",
        }
    }

    /// Parse an ASAM identifier (trimmed, case-insensitive).
    pub fn parse(text: &str) -> Option<Self> {
        let wanted = text.trim();
        Self::ALL
            .iter()
            .copied()
            .find(|id| id.as_str().eq_ignore_ascii_case(wanted))
    }

    /// Category/capability group for this identifier.
    pub fn category(self) -> SfdAsamCategory {
        match self {
            SfdAsamId::Ide13754
            | SfdAsamId::Mas16867
            | SfdAsamId::Mas16875
            | SfdAsamId::Ide04447
            | SfdAsamId::Mas16866 => SfdAsamCategory::DiagnosticFilter,
            SfdAsamId::Ide16611 => SfdAsamCategory::GatewayFilterDeactivation,
            SfdAsamId::Mas18157
            | SfdAsamId::Mas18158
            | SfdAsamId::Mas18159
            | SfdAsamId::Mas18160
            | SfdAsamId::Mas18161
            | SfdAsamId::Mas18162
            | SfdAsamId::Mas18163
            | SfdAsamId::Mas18164 => SfdAsamCategory::SfdStatusCountdown,
        }
    }

    /// Human-readable description; raw DID is always ODX-resolved.
    pub fn description(self) -> &'static str {
        match self {
            SfdAsamId::Ide13754 => {
                "Gateway diagnostic filter status (Ross-Tech Wiki hood-open firewall reference); raw DID is ODX-resolved, vehicle_verified: false"
            }
            SfdAsamId::Mas16867 | SfdAsamId::Mas16875 | SfdAsamId::Ide04447 | SfdAsamId::Mas16866 => {
                "Gateway diagnostic filter status identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false"
            }
            SfdAsamId::Ide16611 => {
                "Gateway 19 temporary diagnostic filter deactivation (optional; Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false"
            }
            SfdAsamId::Mas18157
            | SfdAsamId::Mas18158
            | SfdAsamId::Mas18159
            | SfdAsamId::Mas18160
            | SfdAsamId::Mas18161
            | SfdAsamId::Mas18162
            | SfdAsamId::Mas18163
            | SfdAsamId::Mas18164 => {
                "SFD status / unlock countdown identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false"
            }
        }
    }
}

/// Static descriptor for an SFD/Firewall ASAM identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SfdAsamDescriptor {
    pub id: SfdAsamId,
    pub asam_id: &'static str,
    pub category: SfdAsamCategory,
    pub description: &'static str,
    pub vehicle_verified: bool,
}

/// All supported SFD/Firewall ASAM descriptors.
pub static SFD_ASAM_DESCRIPTORS: &[SfdAsamDescriptor] = &[
    SfdAsamDescriptor {
        id: SfdAsamId::Ide13754,
        asam_id: "IDE13754",
        category: SfdAsamCategory::DiagnosticFilter,
        description: "Gateway diagnostic filter status (Ross-Tech Wiki hood-open firewall reference); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas16867,
        asam_id: "MAS16867",
        category: SfdAsamCategory::DiagnosticFilter,
        description: "Gateway diagnostic filter status identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas16875,
        asam_id: "MAS16875",
        category: SfdAsamCategory::DiagnosticFilter,
        description: "Gateway diagnostic filter status identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Ide04447,
        asam_id: "IDE04447",
        category: SfdAsamCategory::DiagnosticFilter,
        description: "Gateway diagnostic filter status identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas16866,
        asam_id: "MAS16866",
        category: SfdAsamCategory::DiagnosticFilter,
        description: "Gateway diagnostic filter status identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Ide16611,
        asam_id: "IDE16611",
        category: SfdAsamCategory::GatewayFilterDeactivation,
        description: "Gateway 19 temporary diagnostic filter deactivation (optional; Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas18157,
        asam_id: "MAS18157",
        category: SfdAsamCategory::SfdStatusCountdown,
        description: "SFD status / unlock countdown identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas18158,
        asam_id: "MAS18158",
        category: SfdAsamCategory::SfdStatusCountdown,
        description: "SFD status / unlock countdown identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas18159,
        asam_id: "MAS18159",
        category: SfdAsamCategory::SfdStatusCountdown,
        description: "SFD status / unlock countdown identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas18160,
        asam_id: "MAS18160",
        category: SfdAsamCategory::SfdStatusCountdown,
        description: "SFD status / unlock countdown identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas18161,
        asam_id: "MAS18161",
        category: SfdAsamCategory::SfdStatusCountdown,
        description: "SFD status / unlock countdown identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas18162,
        asam_id: "MAS18162",
        category: SfdAsamCategory::SfdStatusCountdown,
        description: "SFD status / unlock countdown identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas18163,
        asam_id: "MAS18163",
        category: SfdAsamCategory::SfdStatusCountdown,
        description: "SFD status / unlock countdown identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
    SfdAsamDescriptor {
        id: SfdAsamId::Mas18164,
        asam_id: "MAS18164",
        category: SfdAsamCategory::SfdStatusCountdown,
        description: "SFD status / unlock countdown identifier (Ross-Tech Wiki ASAM ID); raw DID is ODX-resolved, vehicle_verified: false",
        vehicle_verified: false,
    },
];

/// Look up the static descriptor for `id`.
pub fn sfd_asam_descriptor(id: SfdAsamId) -> &'static SfdAsamDescriptor {
    SFD_ASAM_DESCRIPTORS
        .iter()
        .find(|descriptor| descriptor.id == id)
        .expect("all SfdAsamId variants have a descriptor")
}

/// Where an ODX-resolved DID came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OdxDidOrigin {
    /// Caller supplied the ODX-resolved DID explicitly.
    CallerSupplied,
    /// Resolved by matching an ASAM identifier in a caller-supplied ODX table.
    OdxTable,
}

/// A concrete DID resolved from an ECU ODX container (never hardcoded here).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OdxResolvedDid {
    pub asam_id: SfdAsamId,
    pub did: u16,
    pub origin: OdxDidOrigin,
    pub vehicle_verified: bool,
}

impl OdxResolvedDid {
    /// Use a DID explicitly resolved by the caller from their ODX data.
    pub fn from_caller(asam_id: SfdAsamId, did: u16) -> Self {
        Self {
            asam_id,
            did,
            origin: OdxDidOrigin::CallerSupplied,
            vehicle_verified: false,
        }
    }

    /// Resolve `asam_id` from a caller/ODX table of `(ASAM ID, did)` pairs.
    /// Returns `None` when absent; there are no fallback raw hex IDs.
    pub fn resolve_from_table(asam_id: SfdAsamId, odx_table: &[(&str, u16)]) -> Option<Self> {
        resolve_sfd_did(asam_id, odx_table)
    }
}

/// Resolve an SFD/Firewall ASAM identifier from an ODX table supplied by the
/// caller. Case-insensitive exact identifier match; missing entries stay
/// unresolved (no unverified raw hex defaults).
pub fn resolve_sfd_did(asam_id: SfdAsamId, odx_table: &[(&str, u16)]) -> Option<OdxResolvedDid> {
    let wanted = asam_id.as_str();
    odx_table
        .iter()
        .find(|(name, _)| name.trim().eq_ignore_ascii_case(wanted))
        .map(|(_, did)| OdxResolvedDid {
            asam_id,
            did: *did,
            origin: OdxDidOrigin::OdxTable,
            vehicle_verified: false,
        })
}

/// SFD protection state. Deliberately separate from legacy `0x27`
/// SecurityAccess state and from Diagnostic Firewall filter status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SfdState {
    #[default]
    Unknown,
    NotProtected,
    Locked,
    Unlocked {
        remaining_minutes: Option<u16>,
    },
}

impl SfdState {
    /// Build state from explicit ODX/user-decoded observations without
    /// guessing a byte layout. Missing observations stay [`SfdState::Unknown`].
    pub fn from_observation(
        protected: Option<bool>,
        unlocked: Option<bool>,
        remaining_minutes: Option<u16>,
    ) -> Self {
        match protected {
            None => SfdState::Unknown,
            Some(false) => SfdState::NotProtected,
            Some(true) => match unlocked {
                None => SfdState::Unknown,
                Some(false) => SfdState::Locked,
                Some(true) => SfdState::Unlocked { remaining_minutes },
            },
        }
    }

    pub fn is_unlocked(self) -> bool {
        matches!(self, SfdState::Unlocked { .. })
    }

    pub fn remaining_minutes(self) -> Option<u16> {
        match self {
            SfdState::Unlocked { remaining_minutes } => remaining_minutes,
            _ => None,
        }
    }
}

/// Result of reading an ODX-resolved SFD/Firewall status DID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SfdStatus {
    pub asam_id: SfdAsamId,
    pub resolved_did: OdxResolvedDid,
    pub state: SfdState,
    pub raw_data: Vec<u8>,
    pub vehicle_verified: bool,
    pub provenance: &'static str,
}

/// Read the raw response bytes of an ODX-resolved status DID (`0x22`, allowed
/// read-only). No byte-layout interpretation is guessed here.
pub fn read_sfd_status_raw<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    resolved_did: OdxResolvedDid,
) -> Result<Vec<u8>> {
    client.read_did(request_id, resolved_did.did)
}

/// Read an ODX-resolved status DID and decode its state using a caller/ODX
/// supplied decoder (the raw layout differs by ECU/ODX and is not assumed).
pub fn read_sfd_status<T, F>(
    client: &mut UdsClient<T>,
    request_id: u32,
    resolved_did: OdxResolvedDid,
    decode_state: F,
) -> Result<SfdStatus>
where
    T: Transport,
    F: FnOnce(&[u8]) -> SfdState,
{
    let raw_data = read_sfd_status_raw(client, request_id, resolved_did)?;
    let state = decode_state(&raw_data);
    Ok(SfdStatus {
        asam_id: resolved_did.asam_id,
        resolved_did,
        state,
        raw_data,
        vehicle_verified: false,
        provenance: SFD_PROVENANCE,
    })
}

/// Result of the read-only ISO 14229-1:2020 `0x29 0x08`
/// `AuthenticationConfiguration` capability/configuration probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SfdAuthenticationCapability {
    pub request_id: u32,
    /// Bytes after the `69 08` positive response echo (raw, not yet parsed).
    pub configuration: Vec<u8>,
    pub vehicle_verified: bool,
    pub provenance: &'static str,
}

/// Send the standard read-only `0x29 0x08` AuthenticationConfiguration probe
/// through [`UdsClient`]'s safety gate. Allowed in `RealReadOnly`; other
/// `0x29` subfunctions remain blocked by the gate.
pub fn probe_authentication_configuration<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
) -> Result<SfdAuthenticationCapability> {
    let data = client.request(
        request_id,
        &[SFD_AUTHENTICATION_SERVICE, SFD_AUTHENTICATION_CONFIGURATION_SUBFUNCTION],
    )?;
    if data.len() < 2
        || data[0] != SFD_AUTHENTICATION_POSITIVE_RESPONSE
        || data[1] != SFD_AUTHENTICATION_CONFIGURATION_SUBFUNCTION
    {
        return Err(Error::Protocol(
            "unexpected AuthenticationConfiguration (0x29 0x08) response".into(),
        ));
    }
    Ok(SfdAuthenticationCapability {
        request_id,
        configuration: data[2..].to_vec(),
        vehicle_verified: false,
        provenance: SFD_PROVENANCE,
    })
}

/// ODX-resolved service binding used to submit a user-supplied SFD token.
///
/// Only the RoutineControl startRoutine binding is implemented by the staged
/// evidence (`31 01 <resolved_rid> <user_token_bytes>`). Other bindings
/// (e.g. ISO `0x29` certificate flows) are deliberately not guessed and stay
/// fail-closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SfdTokenBinding {
    /// ODX-resolved `0x31 0x01 <routine_id>` with the user's token appended.
    RoutineControlStart { routine_id: u16 },
}

impl SfdTokenBinding {
    /// Resolved routine id for this binding.
    pub fn routine_id(self) -> u16 {
        match self {
            SfdTokenBinding::RoutineControlStart { routine_id } => routine_id,
        }
    }

    /// Build the request payload, sending `token_bytes` unchanged.
    pub fn build_request(self, token_bytes: &[u8]) -> Result<Vec<u8>> {
        build_sfd_token_request(self, token_bytes)
    }
}

/// Build an ODX-resolved SFD token submission payload
/// (`31 01 <rid_hi> <rid_lo> <token_bytes unchanged>`). Rejects empty tokens
/// and payloads beyond the ISO-TP multi-frame maximum (4095 bytes).
pub fn build_sfd_token_request(binding: SfdTokenBinding, token_bytes: &[u8]) -> Result<Vec<u8>> {
    if token_bytes.is_empty() {
        return Err(Error::Protocol(
            "SFD user token must not be empty".into(),
        ));
    }
    match binding {
        SfdTokenBinding::RoutineControlStart { routine_id } => {
            let [hi, lo] = routine_id.to_be_bytes();
            let mut payload = Vec::with_capacity(4 + token_bytes.len());
            payload.extend_from_slice(&[0x31, 0x01, hi, lo]);
            payload.extend_from_slice(token_bytes);
            if payload.len() > 0xFFF {
                return Err(Error::Protocol(format!(
                    "SFD user token payload {} bytes exceeds ISO-TP multi-frame max 4095",
                    payload.len()
                )));
            }
            Ok(payload)
        }
    }
}

/// Parse a user-pasted hex SFD token (whitespace, `:`, `,` and optional `0x`
/// separators allowed). Only hex-decodes; never generates or transforms the
/// token content beyond byte decoding.
pub fn parse_sfd_user_token_hex(text: &str) -> Result<Vec<u8>> {
    let cleaned: String = text
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != ':' && *ch != ',')
        .collect();
    let hex = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
        .unwrap_or(cleaned.as_str());
    if hex.is_empty()
        || !hex.len().is_multiple_of(2)
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::Protocol(
            "SFD user token must be a non-empty even-length hex string".into(),
        ));
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let hi = (pair[0] as char)
            .to_digit(16)
            .ok_or_else(|| Error::Protocol("invalid hex digit in SFD user token".into()))?;
        let lo = (pair[1] as char)
            .to_digit(16)
            .ok_or_else(|| Error::Protocol("invalid hex digit in SFD user token".into()))?;
        out.push(((hi << 4) | lo) as u8);
    }
    Ok(out)
}

/// Outcome of submitting a caller-supplied user SFD token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SfdTokenSubmission {
    pub request_id: u32,
    pub binding: SfdTokenBinding,
    pub status: Vec<u8>,
    pub token_len: usize,
    pub vehicle_verified: bool,
    pub provenance: &'static str,
}

impl SfdTokenSubmission {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            (
                "request_id".into(),
                Json::String(format!("0x{:X}", self.request_id)),
            ),
            (
                "binding".into(),
                Json::String("routine_control_start".into()),
            ),
            (
                "resolved_routine_id".into(),
                Json::String(format!("0x{:04X}", self.binding.routine_id())),
            ),
            ("status_hex".into(), Json::String(hex_upper(&self.status))),
            ("token_len".into(), Json::Number(self.token_len as f64)),
            ("vehicle_verified".into(), Json::Bool(false)),
            (
                "provenance".into(),
                Json::String(self.provenance.to_string()),
            ),
        ])
    }

    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }
}

/// Submit a user-supplied offline SFD token via an ODX-resolved
/// RoutineControl startRoutine binding.
///
/// Requires [`SafetyMode::RealWrite`] (`--allow-write`); every other mode
/// (including `RealReadOnly`, `RealClearDtc` and `Simulation`) returns
/// [`Error::Blocked`] without sending a frame. The caller must supply the
/// ODX-resolved routine ID; there is no default hex ID. `token_bytes` are
/// sent unchanged, NRC `0x78`/multi-frame framing is handled by [`UdsClient`],
/// and the token is never generated or forged.
pub fn submit_user_sfd_token_with_binding<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    binding: SfdTokenBinding,
    token_bytes: &[u8],
) -> Result<SfdTokenSubmission> {
    if client.mode() != SafetyMode::RealWrite {
        return Err(Error::Blocked(format!(
            "SFD user token submission requires SafetyMode::RealWrite (--allow-write); current mode {:?}",
            client.mode()
        )));
    }
    let request_payload = binding.build_request(token_bytes)?;
    let routine_id = binding.routine_id();
    let status = client.submit_explicit_sfd_routine_start(
        request_id,
        routine_id,
        &request_payload,
    )?;
    Ok(SfdTokenSubmission {
        request_id,
        binding,
        status,
        token_len: token_bytes.len(),
        vehicle_verified: false,
        provenance: SFD_PROVENANCE,
    })
}

/// Convenience wrapper around [`submit_user_sfd_token_with_binding`] for the
/// ODX-resolved RoutineControl startRoutine binding
/// (`31 01 <resolved_rid> <token_bytes>`).
pub fn submit_user_sfd_token<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    resolved_rid: u16,
    token_bytes: &[u8],
) -> Result<SfdTokenSubmission> {
    submit_user_sfd_token_with_binding(
        client,
        request_id,
        SfdTokenBinding::RoutineControlStart {
            routine_id: resolved_rid,
        },
        token_bytes,
    )
}

/// Build the candidate read-only-ish SFD challenge request payload
/// (`31 01 <resolved_rid> [role/option]`). Pure builder: nothing is sent and
/// no default routine ID is assumed. Sending it still requires an explicit
/// caller flag/flow; this module never auto-runs it.
pub fn build_sfd_challenge_request(resolved_routine_id: u16, role_or_option: &[u8]) -> Vec<u8> {
    let [hi, lo] = resolved_routine_id.to_be_bytes();
    let mut payload = Vec::with_capacity(4 + role_or_option.len());
    payload.extend_from_slice(&[0x31, 0x01, hi, lo]);
    payload.extend_from_slice(role_or_option);
    payload
}

/// Export structure for a user-obtained SFD challenge (pure formatting; no
/// transport access and no auto-run).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SfdChallengeExport {
    pub request_id: u32,
    pub resolved_routine_id: u16,
    pub role_or_option: Vec<u8>,
    pub challenge: Vec<u8>,
    pub vehicle_verified: bool,
    pub provenance: &'static str,
}

impl SfdChallengeExport {
    pub fn new(
        request_id: u32,
        resolved_routine_id: u16,
        role_or_option: &[u8],
        challenge: &[u8],
    ) -> Result<Self> {
        if challenge.is_empty() {
            return Err(Error::Protocol(
                "SFD challenge payload must not be empty".into(),
            ));
        }
        Ok(Self {
            request_id,
            resolved_routine_id,
            role_or_option: role_or_option.to_vec(),
            challenge: challenge.to_vec(),
            vehicle_verified: false,
            provenance: SFD_PROVENANCE,
        })
    }

    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            (
                "request_id".into(),
                Json::String(format!("0x{:X}", self.request_id)),
            ),
            (
                "resolved_routine_id".into(),
                Json::String(format!("0x{:04X}", self.resolved_routine_id)),
            ),
            (
                "role_or_option_hex".into(),
                Json::String(hex_upper(&self.role_or_option)),
            ),
            (
                "challenge_hex".into(),
                Json::String(hex_upper(&self.challenge)),
            ),
            ("auto_run".into(), Json::Bool(false)),
            (
                "user_action_required".into(),
                Json::String(
                    "submit challenge to your own authorized VW/erWin/ODIS token provider and import the signed token; OpenLaunch TR does not generate tokens"
                        .into(),
                ),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
            (
                "provenance".into(),
                Json::String(self.provenance.to_string()),
            ),
        ])
    }

    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }
}

/// Pure formatting helper to export a user-obtained SFD challenge as JSON.
/// No transport access and no auto-run; user must submit the challenge to
/// their own authorized VW/erWin/ODIS token provider.
pub fn format_sfd_challenge_export(
    request_id: u32,
    resolved_routine_id: u16,
    role_or_option: &[u8],
    challenge: &[u8],
) -> Result<String> {
    Ok(SfdChallengeExport::new(
        request_id,
        resolved_routine_id,
        role_or_option,
        challenge,
    )?
    .to_json_string())
}

fn hex_upper(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0F) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isotp::{self, Reassembler};
    use crate::transport::Frame;
    use std::collections::VecDeque;

    struct SfdMockTransport {
        queue: VecDeque<Frame>,
        sent_payloads: Vec<Vec<u8>>,
        raw_frames_sent: usize,
        reassembler: Option<Reassembler>,
        preflight_ok: bool,
        status_raw: Vec<u8>,
        token_status: Vec<u8>,
        token_nrc78: bool,
    }

    impl SfdMockTransport {
        fn new() -> Self {
            Self {
                queue: VecDeque::new(),
                sent_payloads: Vec::new(),
                raw_frames_sent: 0,
                reassembler: None,
                preflight_ok: true,
                status_raw: Vec::new(),
                token_status: vec![0x00],
                token_nrc78: true,
            }
        }

        fn enqueue(&mut self, payload: &[u8]) -> Result<()> {
            for data in isotp::encode_frames(payload)? {
                self.queue.push_back(Frame::for_id(0x7E8, data));
            }
            Ok(())
        }

        fn handle_payload(&mut self, payload: &[u8]) -> Result<()> {
            self.sent_payloads.push(payload.to_vec());
            match payload {
                [0x01, 0x42] => {
                    if self.preflight_ok {
                        self.enqueue(&[0x41, 0x42, 0x31, 0x38])?;
                    }
                }
                [0x01, 0x0C] => {
                    if self.preflight_ok {
                        self.enqueue(&[0x41, 0x0C, 0x00, 0x00])?;
                    }
                }
                [0x29, 0x08] => self.enqueue(&[0x69, 0x08, 0x01])?,
                [0x22, hi, lo] => {
                    let mut response = vec![0x62, *hi, *lo];
                    response.extend_from_slice(&self.status_raw);
                    self.enqueue(&response)?;
                }
                [0x31, 0x01, hi, lo, rest @ ..] if !rest.is_empty() => {
                    if self.token_nrc78 {
                        self.enqueue(&[0x7F, 0x31, 0x78])?;
                    }
                    let mut response = vec![0x71, 0x01, *hi, *lo];
                    response.extend_from_slice(&self.token_status);
                    self.enqueue(&response)?;
                }
                _ => {}
            }
            Ok(())
        }
    }

    impl Transport for SfdMockTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.raw_frames_sent += 1;
            if frame.id != 0x7E0 {
                return Ok(());
            }
            let Some(&pci) = frame.data.first() else {
                return Ok(());
            };
            match pci >> 4 {
                0 => {
                    let payload = isotp::decode_single_frame(&frame.data)?;
                    self.handle_payload(&payload)?;
                }
                1 => {
                    let mut reassembler = Reassembler::new();
                    let complete = reassembler.push(&frame.data)?;
                    if let Some(payload) = complete {
                        self.handle_payload(&payload)?;
                    } else {
                        self.reassembler = Some(reassembler);
                        self.queue.push_back(Frame::for_id(
                            0x7E8,
                            isotp::encode_flow_control(0, 0, 0),
                        ));
                    }
                }
                2 => {
                    let Some(mut reassembler) = self.reassembler.take() else {
                        return Err(Error::Protocol(
                            "unexpected consecutive frame in SFD test transport".into(),
                        ));
                    };
                    let complete = reassembler.push(&frame.data)?;
                    if let Some(payload) = complete {
                        self.handle_payload(&payload)?;
                    } else {
                        self.reassembler = Some(reassembler);
                    }
                }
                _ => {}
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.queue.pop_front())
        }
    }

    #[test]
    fn authentication_probe_is_read_only_and_other_subfunctions_blocked() {
        let mut transport = SfdMockTransport::new();
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
            let capability = probe_authentication_configuration(&mut client, 0x7E0).unwrap();
            assert_eq!(capability.request_id, 0x7E0);
            assert_eq!(capability.configuration, vec![0x01]);
            assert!(!capability.vehicle_verified);
            for blocked in [
                &[0x29][..],
                &[0x29, 0x00][..],
                &[0x29, 0x01][..],
                &[0x29, 0x02][..],
                &[0x29, 0x03][..],
                &[0x29, 0x04][..],
                &[0x29, 0x08, 0x00][..],
            ] {
                let err = client.request(0x7E0, blocked).unwrap_err();
                assert!(
                    matches!(err, Error::Blocked(_)),
                    "0x29 blocked subfunction {blocked:02X?}: {err:?}"
                );
            }
        }
        assert_eq!(transport.sent_payloads, vec![vec![0x29, 0x08]]);
        assert_eq!(transport.raw_frames_sent, 1);
    }

    #[test]
    fn resolves_odx_asam_ids_and_never_defaults_raw_hex() {
        const {
            assert!(!SFD_VEHICLE_VERIFIED);
        }
        assert_eq!(SfdAsamId::ALL.len(), 14);
        assert_eq!(SFD_ASAM_DESCRIPTORS.len(), 14);
        for &id in &SfdAsamId::ALL {
            assert_eq!(SfdAsamId::parse(id.as_str()), Some(id));
            assert_eq!(SfdAsamId::parse(&id.as_str().to_ascii_lowercase()), Some(id));
            let descriptor = sfd_asam_descriptor(id);
            assert_eq!(descriptor.id, id);
            assert_eq!(descriptor.asam_id, id.as_str());
            assert!(!descriptor.vehicle_verified);
            assert_eq!(descriptor.category, id.category());
            assert_eq!(descriptor.description, id.description());
        }
        assert_eq!(
            SfdAsamId::parse("IDE13754").unwrap().category(),
            SfdAsamCategory::DiagnosticFilter
        );
        assert_eq!(
            SfdAsamId::parse("IDE16611").unwrap().category(),
            SfdAsamCategory::GatewayFilterDeactivation
        );
        assert_eq!(
            SfdAsamId::parse("MAS18157").unwrap().category(),
            SfdAsamCategory::SfdStatusCountdown
        );
        assert_eq!(
            SfdAsamId::parse("MAS18164").unwrap().category(),
            SfdAsamCategory::SfdStatusCountdown
        );
        assert!(SfdAsamId::parse("NOT_AN_ASAM_ID").is_none());

        // Test-fixture ODX table with arbitrary resolved DID values; no raw
        // SFD hex ID is hardcoded in production code.
        let odx_table = [("IDE13754", 0x1201u16), ("mas18157", 0x2301u16)];
        let filter = resolve_sfd_did(SfdAsamId::Ide13754, &odx_table).unwrap();
        assert_eq!(filter.did, 0x1201);
        assert_eq!(filter.origin, OdxDidOrigin::OdxTable);
        assert!(!filter.vehicle_verified);
        let countdown = OdxResolvedDid::resolve_from_table(SfdAsamId::Mas18157, &odx_table)
            .expect("case-insensitive table match");
        assert_eq!(countdown.did, 0x2301);
        assert!(resolve_sfd_did(SfdAsamId::Mas18164, &odx_table).is_none());
        assert!(resolve_sfd_did(SfdAsamId::Ide13754, &[]).is_none());

        let caller = OdxResolvedDid::from_caller(SfdAsamId::Ide16611, 0x3456);
        assert_eq!(caller.did, 0x3456);
        assert_eq!(caller.origin, OdxDidOrigin::CallerSupplied);
        assert!(!caller.vehicle_verified);
    }

    #[test]
    fn sfd_state_is_separate_and_decodes_without_guessing() {
        assert_eq!(SfdState::default(), SfdState::Unknown);
        assert_eq!(
            SfdState::from_observation(None, Some(true), Some(10)),
            SfdState::Unknown
        );
        assert_eq!(
            SfdState::from_observation(Some(true), None, Some(10)),
            SfdState::Unknown
        );
        assert_eq!(
            SfdState::from_observation(Some(false), Some(false), None),
            SfdState::NotProtected
        );
        assert_eq!(
            SfdState::from_observation(Some(true), Some(false), None),
            SfdState::Locked
        );
        assert_eq!(
            SfdState::from_observation(Some(true), Some(true), Some(42)),
            SfdState::Unlocked {
                remaining_minutes: Some(42)
            }
        );
        assert_eq!(
            SfdState::from_observation(Some(true), Some(true), None),
            SfdState::Unlocked {
                remaining_minutes: None
            }
        );
        assert!(SfdState::Unlocked {
            remaining_minutes: Some(1)
        }
        .is_unlocked());
        assert!(!SfdState::Locked.is_unlocked());
        assert_eq!(
            SfdState::Unlocked {
                remaining_minutes: Some(7)
            }
            .remaining_minutes(),
            Some(7)
        );
        assert_eq!(SfdState::Locked.remaining_minutes(), None);
    }

    #[test]
    fn reads_odx_resolved_status_in_real_readonly() {
        let mut transport = SfdMockTransport::new();
        // Opaque test-fixture bytes; the decoder is caller-supplied because the
        // raw SFD status layout is not verified here.
        transport.status_raw = vec![0xA5, 0x2A];
        let resolved = OdxResolvedDid::from_caller(SfdAsamId::Mas18157, 0x2301);
        let status = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
            read_sfd_status(&mut client, 0x7E0, resolved, |raw| {
                if raw == [0xA5, 0x2A] {
                    SfdState::Unlocked {
                        remaining_minutes: Some(42),
                    }
                } else {
                    SfdState::Unknown
                }
            })
            .unwrap()
        };
        assert_eq!(status.asam_id, SfdAsamId::Mas18157);
        assert_eq!(status.resolved_did, resolved);
        assert_eq!(status.raw_data, vec![0xA5, 0x2A]);
        assert_eq!(
            status.state,
            SfdState::Unlocked {
                remaining_minutes: Some(42)
            }
        );
        assert!(!status.vehicle_verified);
        assert_eq!(status.provenance, SFD_PROVENANCE);
        assert_eq!(transport.sent_payloads, vec![vec![0x22, 0x23, 0x01]]);

        // Raw helper returns bytes without inventing a state.
        let mut transport = SfdMockTransport::new();
        transport.status_raw = vec![0x00, 0x01];
        let raw = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
            read_sfd_status_raw(&mut client, 0x7E0, resolved).unwrap()
        };
        assert_eq!(raw, vec![0x00, 0x01]);
    }

    #[test]
    fn challenge_export_is_pure_json_and_never_auto_runs() {
        let text = format_sfd_challenge_export(0x7E0, 0x4567, &[0x01], &[0xAA, 0xBB, 0xCC])
            .unwrap();
        let parsed = json::parse(&text).unwrap();
        assert_eq!(
            parsed.get("request_id").and_then(Json::as_str),
            Some("0x7E0")
        );
        assert_eq!(
            parsed.get("resolved_routine_id").and_then(Json::as_str),
            Some("0x4567")
        );
        assert_eq!(
            parsed.get("role_or_option_hex").and_then(Json::as_str),
            Some("01")
        );
        assert_eq!(
            parsed.get("challenge_hex").and_then(Json::as_str),
            Some("AABBCC")
        );
        assert_eq!(parsed.get("auto_run"), Some(&Json::Bool(false)));
        assert_eq!(
            parsed.get("vehicle_verified"),
            Some(&Json::Bool(false))
        );
        assert!(format_sfd_challenge_export(0x7E0, 0x4567, &[], &[]).is_err());
        assert_eq!(
            build_sfd_challenge_request(0x4567, &[0x01]),
            vec![0x31, 0x01, 0x45, 0x67, 0x01]
        );
        assert_eq!(
            build_sfd_challenge_request(0x4567, &[]),
            vec![0x31, 0x01, 0x45, 0x67]
        );
    }

    #[test]
    fn token_hex_parse_and_pure_frame_builder_preserve_bytes() {
        let token =
            parse_sfd_user_token_hex("DE AD BE EF 01 02 03 04 05 06 07 08").unwrap();
        assert_eq!(
            token,
            vec![0xDE, 0xAD, 0xBE, 0xEF, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08]
        );
        assert_eq!(
            parse_sfd_user_token_hex("0xAA:BB,CC").unwrap(),
            vec![0xAA, 0xBB, 0xCC]
        );
        assert!(parse_sfd_user_token_hex("").is_err());
        assert!(parse_sfd_user_token_hex("ABC").is_err());
        assert!(parse_sfd_user_token_hex("ZZ").is_err());

        let binding = SfdTokenBinding::RoutineControlStart { routine_id: 0x4567 };
        let payload = binding.build_request(&token).unwrap();
        assert_eq!(&payload[..4], &[0x31, 0x01, 0x45, 0x67]);
        assert_eq!(&payload[4..], token.as_slice());
        assert!(binding.build_request(&[]).is_err());
        assert!(binding.build_request(&vec![0u8; 4092]).is_err());
    }

    #[test]
    fn token_submission_is_blocked_without_real_write() {
        for mode in [
            SafetyMode::Simulation,
            SafetyMode::RealReadOnly,
            SafetyMode::RealClearDtc,
        ] {
            let mut transport = SfdMockTransport::new();
            let err = {
                let mut client = UdsClient::new(&mut transport, mode);
                submit_user_sfd_token(&mut client, 0x7E0, 0x4567, &[0xAA, 0xBB]).unwrap_err()
            };
            assert!(matches!(err, Error::Blocked(_)), "{mode:?}: {err:?}");
            assert_eq!(transport.raw_frames_sent, 0, "{mode:?}: no frame sent");
            assert!(transport.sent_payloads.is_empty(), "{mode:?}");
        }
    }

    #[test]
    fn token_submission_real_write_sends_user_bytes_unchanged_with_nrc78() {
        let token =
            parse_sfd_user_token_hex("DE AD BE EF 01 02 03 04 05 06 07 08").unwrap();
        let mut transport = SfdMockTransport::new();
        transport.token_status = vec![0x00];
        let submission = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            submit_user_sfd_token(&mut client, 0x7E0, 0x4567, &token).unwrap()
        };
        assert_eq!(submission.request_id, 0x7E0);
        assert_eq!(
            submission.binding,
            SfdTokenBinding::RoutineControlStart { routine_id: 0x4567 }
        );
        assert_eq!(submission.status, vec![0x00]);
        assert_eq!(submission.token_len, token.len());
        assert!(!submission.vehicle_verified);
        assert!(submission
            .to_json_string()
            .contains("\"vehicle_verified\":false"));

        let mut expected_token_payload = vec![0x31, 0x01, 0x45, 0x67];
        expected_token_payload.extend_from_slice(&token);
        assert_eq!(
            transport.sent_payloads,
            vec![
                vec![0x01, 0x42],
                vec![0x01, 0x0C],
                expected_token_payload,
                vec![0x3E, 0x80]
            ]
        );
        // Multi-frame token request (FF + CFs), two preflight requests and a
        // suppressed TesterPresent keepalive while handling NRC 0x78.
        assert!(transport.raw_frames_sent > 3);

        // General RoutineControl stays blocked in RealWrite for ordinary paths.
        let mut transport = SfdMockTransport::new();
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            client
                .request(0x7E0, &[0x31, 0x01, 0x45, 0x67, 0x00])
                .unwrap_err()
        };
        assert!(matches!(err, Error::Blocked(_)), "{err:?}");
        assert_eq!(transport.raw_frames_sent, 0);
    }

    #[test]
    fn token_submission_empty_token_and_preflight_failures_fail_closed() {
        // Empty token rejected before any frame (even in RealWrite).
        let mut transport = SfdMockTransport::new();
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            submit_user_sfd_token(&mut client, 0x7E0, 0x4567, &[]).unwrap_err()
        };
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        assert_eq!(transport.raw_frames_sent, 0);

        // Preflight failure blocks before the user token is sent.
        let mut transport = SfdMockTransport::new();
        transport.preflight_ok = false;
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            submit_user_sfd_token(&mut client, 0x7E0, 0x4567, &[0xAA, 0xBB]).unwrap_err()
        };
        assert!(matches!(err, Error::Blocked(_)), "{err:?}");
        assert!(
            !transport
                .sent_payloads
                .iter()
                .any(|payload| payload.first() == Some(&0x31)),
            "token routine must not be sent when preflight fails: {:?}",
            transport.sent_payloads
        );
    }

    #[test]
    fn sfd_source_has_no_hardcoded_unverified_raw_hex_ids() {
        let source = include_str!("sfd.rs");
        let code = strip_rust_comments(source).to_ascii_uppercase();
        let mut forbidden = vec![format!("0X{:04X}", 372)];
        for low in 4u16..=9 {
            forbidden.push(format!("0X{:04X}", 0xC000 + low));
        }
        for needle in forbidden {
            assert!(
                !code.contains(&needle),
                "SFD source must not hardcode unverified raw hex ID literal {needle}"
            );
        }
    }

    fn strip_rust_comments(source: &str) -> String {
        let chars: Vec<char> = source.chars().collect();
        let mut out = String::with_capacity(source.len());
        let mut i = 0usize;
        let mut block_depth = 0usize;
        let mut in_string = false;
        let mut escaped = false;
        while i < chars.len() {
            let ch = chars[i];
            if block_depth > 0 {
                if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    block_depth += 1;
                    i += 2;
                } else if ch == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    block_depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if in_string {
                out.push(ch);
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                i += 1;
                continue;
            }
            if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
                i += 2;
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                block_depth = 1;
                i += 2;
                continue;
            }
            if ch == '"' {
                in_string = true;
            }
            out.push(ch);
            i += 1;
        }
        out
    }
}
