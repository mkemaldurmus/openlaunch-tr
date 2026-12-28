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
use crate::uds::{
    UdsClient, VerifyCertificateRequest, VerifyCertificateResponse,
    AUTHENTICATION_VERIFY_CERT_BIDIRECTIONAL, AUTHENTICATION_VERIFY_CERT_UNIDIRECTIONAL,
};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};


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

/// SFD2 payload-bound write bundle schema version.
pub const SFD2_BUNDLE_VERSION: &str = "openlaunch-sfd2-v1";
/// Default timeout for `--auth-cmd` external signing helpers.
pub const SFD2_AUTH_CMD_TIMEOUT: Duration = Duration::from_secs(30);

/// Target UDS service whose payload is bound by an SFD2 write bundle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfd2TargetService {
    /// ISO 14229 `0x2E` WriteDataByIdentifier.
    WriteDataByIdentifier,
    /// ISO 14229 `0x31` RoutineControl.
    RoutineControl,
}

impl Sfd2TargetService {
    pub fn service_id(self) -> u8 {
        match self {
            Sfd2TargetService::WriteDataByIdentifier => 0x2E,
            Sfd2TargetService::RoutineControl => 0x31,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Sfd2TargetService::WriteDataByIdentifier => "WriteDataByIdentifier",
            Sfd2TargetService::RoutineControl => "RoutineControl",
        }
    }

    pub fn to_json(self) -> Json {
        Json::String(format!("0x{:02X}", self.service_id()))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let normalized = text.trim().to_ascii_uppercase();
        match normalized.as_str() {
            "0X2E" | "2E" | "WRITEDATABYIDENTIFIER" | "WRITE_DATA_BY_IDENTIFIER" => {
                Ok(Sfd2TargetService::WriteDataByIdentifier)
            }
            "0X31" | "31" | "ROUTINECONTROL" | "ROUTINE_CONTROL" => {
                Ok(Sfd2TargetService::RoutineControl)
            }
            other => Err(Error::Protocol(format!(
                "unsupported SFD2 target_service '{other}' (expected 0x2E or 0x31)"
            ))),
        }
    }
}

/// How the ECU challenge embedded in an SFD2 bundle was obtained.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sfd2ChallengeMechanism {
    /// ODX-resolved `0x31 0x01 <challenge_rid>` RoutineControl challenge.
    RoutineControl { challenge_rid: u16 },
    /// ISO 14229-1:2020 `0x29` Authentication challenge (subfunction 0x01/0x02).
    UdsAuthentication0x29 { subfunction: u8 },
}

impl Sfd2ChallengeMechanism {
    pub fn to_json(&self) -> Json {
        match self {
            Sfd2ChallengeMechanism::RoutineControl { challenge_rid } => Json::Object(vec![
                ("type".into(), Json::String("routine_control".into())),
                ("challenge_rid".into(), Json::Number(*challenge_rid as f64)),
            ]),
            Sfd2ChallengeMechanism::UdsAuthentication0x29 { subfunction } => Json::Object(vec![
                (
                    "type".into(),
                    Json::String("uds_authentication_0x29".into()),
                ),
                ("subfunction".into(), Json::Number(*subfunction as f64)),
            ]),
        }
    }

    pub fn from_json(value: &Json) -> Result<Self> {
        let obj = strict_object(
            value,
            "challenge_mechanism",
            &["type", "challenge_rid", "subfunction"],
        )?;
        let kind = string_field(obj, "type", "challenge_mechanism")?;
        match kind {
            "routine_control" => {
                if obj.iter().any(|(k, _)| k == "subfunction") {
                    return Err(Error::Protocol(
                        "challenge_mechanism routine_control must not include 'subfunction'".into(),
                    ));
                }
                let rid = u16_field(obj, "challenge_rid", "challenge_mechanism")?;
                Ok(Sfd2ChallengeMechanism::RoutineControl { challenge_rid: rid })
            }
            "uds_authentication_0x29" => {
                if obj.iter().any(|(k, _)| k == "challenge_rid") {
                    return Err(Error::Protocol(
                        "challenge_mechanism uds_authentication_0x29 must not include 'challenge_rid'".into(),
                    ));
                }
                let sub = u8_field(obj, "subfunction", "challenge_mechanism")?;
                Ok(Sfd2ChallengeMechanism::UdsAuthentication0x29 { subfunction: sub })
            }
            other => Err(Error::Protocol(format!(
                "unknown challenge_mechanism type '{other}'"
            ))),
        }
    }
}

/// Payload-bound SFD2 write plan produced by `sfd2-prepare` and consumed by
/// `sfd2-write`.
///
/// The SHA-256 digest binds the token to the exact
/// `[target_service, target_id_hi, target_id_lo, ...target_payload]` bytes.
/// `vehicle_verified` is always `false`; the bundle JSON rejects `true`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sfd2WriteBundle {
    pub bundle_version: String,
    pub vin: String,
    pub ecu_part_number: String,
    pub ecu_serial: String,
    pub asam_odx_id: String,
    pub asam_odx_version: String,
    pub is_sfd2_unece: bool,
    /// Optional ODX-resolved `IDE13754` diagnostic-firewall status bytes.
    pub hood_open_firewall_status: Option<String>,
    pub target_service: Sfd2TargetService,
    pub target_id: u16,
    pub previous_value_hex: String,
    pub target_payload_hex: String,
    pub payload_sha256: String,
    pub challenge_mechanism: Sfd2ChallengeMechanism,
    pub ecu_challenge_hex: String,
    pub vehicle_verified: bool,
}

const SFD2_BUNDLE_FIELDS: &[&str] = &[
    "bundle_version",
    "vin",
    "ecu_part_number",
    "ecu_serial",
    "asam_odx_id",
    "asam_odx_version",
    "is_sfd2_unece",
    "hood_open_firewall_status",
    "target_service",
    "target_id",
    "previous_value_hex",
    "target_payload_hex",
    "payload_sha256",
    "challenge_mechanism",
    "ecu_challenge_hex",
    "vehicle_verified",
];

/// Compute the canonical SFD2 payload binding digest over
/// `[target_service, id_hi, id_lo, ...target_payload]` (lowercase hex).
pub fn compute_sfd2_payload_sha256(
    target_service: u8,
    target_id: u16,
    target_payload: &[u8],
) -> String {
    let [id_hi, id_lo] = target_id.to_be_bytes();
    let mut hasher = Sha256::new();
    hasher.update([target_service, id_hi, id_lo]);
    hasher.update(target_payload);
    hex_lower(&hasher.finalize())
}

impl Sfd2WriteBundle {
    /// Decode and return the target payload bytes.
    pub fn target_payload_bytes(&self) -> Result<Vec<u8>> {
        decode_hex_bytes(&self.target_payload_hex, "target_payload_hex")
    }

    /// Decode and return the previous DID value bytes.
    pub fn previous_value_bytes(&self) -> Result<Vec<u8>> {
        decode_hex_bytes(&self.previous_value_hex, "previous_value_hex")
    }

    /// Decode and return the ECU challenge bytes.
    pub fn ecu_challenge_bytes(&self) -> Result<Vec<u8>> {
        decode_hex_bytes(&self.ecu_challenge_hex, "ecu_challenge_hex")
    }

    /// Decode the optional diagnostic-firewall status bytes.
    pub fn hood_open_firewall_status_bytes(&self) -> Result<Option<Vec<u8>>> {
        match &self.hood_open_firewall_status {
            None => Ok(None),
            Some(hex) => decode_hex_bytes(hex, "hood_open_firewall_status").map(Some),
        }
    }

    /// Recompute the payload binding digest from the bundle's hex payload.
    pub fn computed_payload_sha256(&self) -> Result<String> {
        let payload = self.target_payload_bytes()?;
        Ok(compute_sfd2_payload_sha256(
            self.target_service.service_id(),
            self.target_id,
            &payload,
        ))
    }

    /// Explicitly verify that the stored `payload_sha256` equals the digest
    /// computed over the bundle's service/id/payload bytes.
    pub fn verify_payload_sha256(&self) -> Result<()> {
        let stored = normalize_sha256_hex(&self.payload_sha256)?;
        let computed = self.computed_payload_sha256()?;
        if stored != computed {
            return Err(Error::Protocol(format!(
                "SFD2 bundle payload_sha256 mismatch: bundle declares {stored}, computed {computed}"
            )));
        }
        Ok(())
    }

    /// Validate schema version, identity fields, hex payloads, challenge
    /// mechanism and `vehicle_verified == false` (without the SHA compare).
    pub fn validate_structure(&self) -> Result<()> {
        if self.bundle_version != SFD2_BUNDLE_VERSION {
            return Err(Error::Protocol(format!(
                "unsupported SFD2 bundle_version '{}' (expected '{SFD2_BUNDLE_VERSION}')",
                self.bundle_version
            )));
        }
        if self.vehicle_verified {
            return Err(Error::Protocol(
                "SFD2 bundle has vehicle_verified=true; bundles must stay vehicle_verified=false"
                    .into(),
            ));
        }
        if self.vin.trim().is_empty() {
            return Err(Error::Protocol("SFD2 bundle VIN must not be empty".into()));
        }
        decode_hex_bytes(&self.previous_value_hex, "previous_value_hex")?;
        let payload = self.target_payload_bytes()?;
        if payload.is_empty() {
            return Err(Error::Protocol(
                "SFD2 bundle target_payload_hex must not be empty".into(),
            ));
        }
        if let Some(status) = &self.hood_open_firewall_status {
            decode_hex_bytes(status, "hood_open_firewall_status")?;
        }
        normalize_sha256_hex(&self.payload_sha256)?;
        let challenge = self.ecu_challenge_bytes()?;
        if challenge.is_empty() {
            return Err(Error::Protocol(
                "SFD2 bundle ecu_challenge_hex must not be empty".into(),
            ));
        }
        match &self.challenge_mechanism {
            Sfd2ChallengeMechanism::RoutineControl { .. } => {}
            Sfd2ChallengeMechanism::UdsAuthentication0x29 { subfunction } => {
                if !matches!(*subfunction, 0x01..=0x04) {
                    return Err(Error::Protocol(format!(
                        "SFD2 bundle challenge_mechanism subfunction 0x{subfunction:02X} is not supported (expected 0x01..0x04)"
                    )));
                }
            }
        }
        Ok(())
    }

    /// Full validation including explicit SHA-256 verification.
    pub fn validate(&self) -> Result<()> {
        self.validate_structure()?;
        self.verify_payload_sha256()
    }

    /// Deterministic JSON value with fixed field order.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            (
                "bundle_version".into(),
                Json::String(self.bundle_version.clone()),
            ),
            ("vin".into(), Json::String(self.vin.clone())),
            (
                "ecu_part_number".into(),
                Json::String(self.ecu_part_number.clone()),
            ),
            ("ecu_serial".into(), Json::String(self.ecu_serial.clone())),
            ("asam_odx_id".into(), Json::String(self.asam_odx_id.clone())),
            (
                "asam_odx_version".into(),
                Json::String(self.asam_odx_version.clone()),
            ),
            ("is_sfd2_unece".into(), Json::Bool(self.is_sfd2_unece)),
            (
                "hood_open_firewall_status".into(),
                self.hood_open_firewall_status
                    .as_ref()
                    .map(|hex| Json::String(hex.clone()))
                    .unwrap_or(Json::Null),
            ),
            ("target_service".into(), self.target_service.to_json()),
            ("target_id".into(), Json::Number(self.target_id as f64)),
            (
                "previous_value_hex".into(),
                Json::String(self.previous_value_hex.clone()),
            ),
            (
                "target_payload_hex".into(),
                Json::String(self.target_payload_hex.clone()),
            ),
            (
                "payload_sha256".into(),
                Json::String(self.payload_sha256.clone()),
            ),
            (
                "challenge_mechanism".into(),
                self.challenge_mechanism.to_json(),
            ),
            (
                "ecu_challenge_hex".into(),
                Json::String(self.ecu_challenge_hex.clone()),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }

    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }

    /// Parse and validate a bundle from strict JSON (unknown/duplicate fields
    /// rejected, `vehicle_verified:true` rejected, hex/version/SHA checked).
    pub fn from_json(input: &str) -> Result<Self> {
        let value = json::parse(input)?;
        let obj = strict_object(&value, "SFD2 bundle", SFD2_BUNDLE_FIELDS)?;
        let target_service_raw = string_field(obj, "target_service", "SFD2 bundle")?;
        let hood_open_firewall_status = match obj
            .iter()
            .find(|(k, _)| k == "hood_open_firewall_status")
            .map(|(_, v)| v)
        {
            None | Some(Json::Null) => None,
            Some(Json::String(hex)) => Some(hex_lower(&decode_hex_bytes(
                hex,
                "hood_open_firewall_status",
            )?)),
            Some(_) => {
                return Err(Error::Protocol(
                    "SFD2 bundle field 'hood_open_firewall_status' must be a hex string or null"
                        .into(),
                ))
            }
        };
        let target_payload_hex = string_field(obj, "target_payload_hex", "SFD2 bundle")?;
        let previous_value_hex = string_field(obj, "previous_value_hex", "SFD2 bundle")?;
        let ecu_challenge_hex = string_field(obj, "ecu_challenge_hex", "SFD2 bundle")?;
        let bundle = Sfd2WriteBundle {
            bundle_version: string_field(obj, "bundle_version", "SFD2 bundle")?.to_string(),
            vin: string_field(obj, "vin", "SFD2 bundle")?.to_string(),
            ecu_part_number: string_field(obj, "ecu_part_number", "SFD2 bundle")?.to_string(),
            ecu_serial: string_field(obj, "ecu_serial", "SFD2 bundle")?.to_string(),
            asam_odx_id: string_field(obj, "asam_odx_id", "SFD2 bundle")?.to_string(),
            asam_odx_version: string_field(obj, "asam_odx_version", "SFD2 bundle")?.to_string(),
            is_sfd2_unece: bool_field(obj, "is_sfd2_unece", "SFD2 bundle")?,
            hood_open_firewall_status,
            target_service: Sfd2TargetService::parse(target_service_raw)?,
            target_id: u16_field(obj, "target_id", "SFD2 bundle")?,
            previous_value_hex: hex_lower(&decode_hex_bytes(
                previous_value_hex,
                "previous_value_hex",
            )?),
            target_payload_hex: hex_lower(&decode_hex_bytes(
                target_payload_hex,
                "target_payload_hex",
            )?),
            payload_sha256: normalize_sha256_hex(string_field(
                obj,
                "payload_sha256",
                "SFD2 bundle",
            )?)?,
            challenge_mechanism: Sfd2ChallengeMechanism::from_json(field(
                obj,
                "challenge_mechanism",
                "SFD2 bundle",
            )?)?,
            ecu_challenge_hex: hex_lower(&decode_hex_bytes(
                ecu_challenge_hex,
                "ecu_challenge_hex",
            )?),
            vehicle_verified: bool_field(obj, "vehicle_verified", "SFD2 bundle")?,
        };
        bundle.validate()?;
        Ok(bundle)
    }

    /// Read, parse and validate a bundle from a JSON file.
    pub fn from_file(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .map_err(|e| Error::Io(format!("read SFD2 bundle {}: {e}", path.display())))?;
        match Self::from_json(&text) {
            Ok(bundle) => Ok(bundle),
            Err(Error::Protocol(message)) => Err(Error::Protocol(format!(
                "SFD2 bundle {}: {message}",
                path.display()
            ))),
            Err(other) => Err(other),
        }
    }

    /// Write the deterministic bundle JSON to `path`.
    pub fn write_to_file(&self, path: &Path) -> Result<()> {
        fs::write(path, self.to_json_string())
            .map_err(|e| Error::Io(format!("write SFD2 bundle {}: {e}", path.display())))
    }
}

/// Options for the read-only SFD2 bundle preparation step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sfd2PrepareOptions {
    pub target_did: u16,
    pub target_payload: Vec<u8>,
    pub challenge: Sfd2ChallengeMechanism,
    /// Optional `0x27` SecurityAccess level unlocked before the challenge
    /// request (only in Simulation or when the caller configured a real
    /// seed-key deriver; RealWrite fails closed without one).
    pub security_access_level: Option<u8>,
    pub hood_open_firewall_status: Option<Vec<u8>>,
    pub unece_override: bool,
}

fn trim_did_record(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    while end > 0 && (bytes[end - 1] == 0 || bytes[end - 1] == b' ') {
        end -= 1;
    }
    &bytes[..end]
}

fn did_text(bytes: Option<Vec<u8>>) -> String {
    match bytes {
        Some(bytes) => String::from_utf8_lossy(trim_did_record(&bytes)).into_owned(),
        None => String::new(),
    }
}

fn read_optional_did<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    did: u16,
) -> Result<Option<Vec<u8>>> {
    match client.read_did(request_id, did) {
        Ok(data) => Ok(Some(data)),
        Err(Error::Nrc { .. }) | Err(Error::Timeout) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Read-only SFD2 prepare step: read VIN + identification DIDs, previous DID
/// value and an ECU challenge, then build and validate the payload-bound
/// bundle. Never sends `0x2E` or a token-submission frame.
///
/// `F190` (VIN) is required; optional identification DIDs `F187`, `F18C`,
/// `F19E` and `F1A2` tolerate NRC/Timeout and become empty strings when the
/// ECU does not provide them.
///
/// Fails closed in `RealReadOnly`/`RealClearDtc` before any frame because
/// obtaining the challenge via `0x31`/`0x29` is gated behind RealWrite
/// (`--allow-write`) on real vehicles. In Simulation the simulator's
/// deterministic `0x27`/`0x31`/`0x29` paths are used.
pub fn prepare_sfd2_bundle<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    options: &Sfd2PrepareOptions,
) -> Result<Sfd2WriteBundle> {
    if matches!(
        client.mode(),
        SafetyMode::RealReadOnly | SafetyMode::RealClearDtc
    ) {
        return Err(Error::Blocked(format!(
            "SFD2 prepare challenge fetch via 0x31/0x29 is write-tier on real vehicles; current mode {:?} has no write tier (rerun with --allow-write / SafetyMode::RealWrite, or use --mode sim). No frames sent",
            client.mode()
        )));
    }
    if options.target_payload.is_empty() {
        return Err(Error::Protocol(
            "SFD2 prepare target payload must not be empty".into(),
        ));
    }

    let vin = client.read_vin(request_id)?;
    if vin.trim().is_empty() {
        return Err(Error::Protocol(
            "SFD2 prepare requires a readable non-empty VIN (0x22 F190)".into(),
        ));
    }
    let ecu_part_number = did_text(read_optional_did(client, request_id, 0xF187)?);
    let ecu_serial = did_text(read_optional_did(client, request_id, 0xF18C)?);
    let asam_odx_id = did_text(read_optional_did(client, request_id, 0xF19E)?);
    let asam_odx_version = did_text(read_optional_did(client, request_id, 0xF1A2)?);
    let is_sfd2_unece =
        options.unece_override || asam_odx_id.trim().to_ascii_uppercase().ends_with("UNECE");

    // Read-before-write snapshot of the target DID (required).
    let previous = client.read_did(request_id, options.target_did)?;

    // Challenge fetch: extended session + optional/required 0x27 unlock in
    // Simulation; dedicated RealWrite-gated methods on real write tier.
    client.diagnostic_session_control(request_id, 0x03)?;
    if let Some(level) = options.security_access_level {
        client.security_access_auto(request_id, level)?;
    }
    let challenge = match &options.challenge {
        Sfd2ChallengeMechanism::RoutineControl { challenge_rid } => {
            if client.mode() == SafetyMode::Simulation {
                client.routine_control(request_id, 0x01, *challenge_rid, &[0x01])?
            } else {
                client.fetch_explicit_sfd_challenge(request_id, *challenge_rid, &[])?
            }
        }
        Sfd2ChallengeMechanism::UdsAuthentication0x29 { subfunction } => {
            let sub = *subfunction;
            if !matches!(
                sub,
                AUTHENTICATION_VERIFY_CERT_UNIDIRECTIONAL
                    | AUTHENTICATION_VERIFY_CERT_BIDIRECTIONAL
            ) {
                return Err(Error::Protocol(format!(
                    "SFD2 prepare --auth-0x29 challenge fetch supports 0x29 0x01/0x02, got 0x{sub:02X}"
                )));
            }
            if client.mode() == SafetyMode::Simulation {
                let request = VerifyCertificateRequest {
                    subfunction: sub,
                    comm_config: 0x00,
                    client_cert: Vec::new(),
                    client_challenge: Vec::new(),
                };
                let payload = request.encode()?;
                let data = client.request(request_id, &payload)?;
                VerifyCertificateResponse::decode(&data)?.ecu_challenge
            } else if sub == AUTHENTICATION_VERIFY_CERT_UNIDIRECTIONAL {
                client
                    .verify_certificate_unidirectional(request_id, 0x00, &[], &[])?
                    .ecu_challenge
            } else {
                client
                    .verify_certificate_bidirectional(request_id, 0x00, &[], &[])?
                    .ecu_challenge
            }
        }
    };
    if challenge.is_empty() {
        return Err(Error::Protocol(
            "SFD2 prepare: ECU returned an empty challenge".into(),
        ));
    }

    let payload_hex = hex_lower(&options.target_payload);
    let payload_sha256 = compute_sfd2_payload_sha256(
        Sfd2TargetService::WriteDataByIdentifier.service_id(),
        options.target_did,
        &options.target_payload,
    );
    let bundle = Sfd2WriteBundle {
        bundle_version: SFD2_BUNDLE_VERSION.to_string(),
        vin,
        ecu_part_number,
        ecu_serial,
        asam_odx_id,
        asam_odx_version,
        is_sfd2_unece,
        hood_open_firewall_status: options
            .hood_open_firewall_status
            .as_ref()
            .map(|bytes| hex_lower(bytes)),
        target_service: Sfd2TargetService::WriteDataByIdentifier,
        target_id: options.target_did,
        previous_value_hex: hex_lower(&previous),
        target_payload_hex: payload_hex,
        payload_sha256,
        challenge_mechanism: options.challenge.clone(),
        ecu_challenge_hex: hex_lower(&challenge),
        vehicle_verified: false,
    };
    bundle.validate()?;
    Ok(bundle)
}

/// A user-obtained signed SFD/SFD2 token bound to a bundle payload digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedSfdToken {
    pub token_bytes: Vec<u8>,
    /// Lowercase SHA-256 hex the token is bound to.
    pub payload_sha256: String,
    pub provenance: String,
    /// Always `false`; parsing rejects `true`.
    pub vehicle_verified: bool,
}

impl SignedSfdToken {
    pub fn new(
        token_bytes: Vec<u8>,
        payload_sha256: impl AsRef<str>,
        provenance: impl Into<String>,
    ) -> Result<Self> {
        if token_bytes.is_empty() {
            return Err(Error::Protocol(
                "signed SFD token bytes must not be empty".into(),
            ));
        }
        let token = SignedSfdToken {
            token_bytes,
            payload_sha256: normalize_sha256_hex(payload_sha256.as_ref())?,
            provenance: provenance.into(),
            vehicle_verified: false,
        };
        Ok(token)
    }

    /// Verify this token is bound to `bundle`'s exact payload digest.
    pub fn verify_for_bundle(&self, bundle: &Sfd2WriteBundle) -> Result<()> {
        if self.vehicle_verified {
            return Err(Error::Protocol(
                "signed SFD token has vehicle_verified=true; tokens must stay vehicle_verified=false".into(),
            ));
        }
        if self.token_bytes.is_empty() {
            return Err(Error::Protocol(
                "signed SFD token bytes must not be empty".into(),
            ));
        }
        bundle.verify_payload_sha256()?;
        let expected = bundle.computed_payload_sha256()?;
        let declared = normalize_sha256_hex(&self.payload_sha256)?;
        if declared != expected {
            return Err(Error::Protocol(format!(
                "signed SFD token payload binding mismatch: token is for {declared} but bundle payload is {expected}; refusing to send token"
            )));
        }
        Ok(())
    }

    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            (
                "token_hex".into(),
                Json::String(hex_lower(&self.token_bytes)),
            ),
            (
                "payload_sha256".into(),
                Json::String(self.payload_sha256.clone()),
            ),
            ("provenance".into(), Json::String(self.provenance.clone())),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }

    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }

    pub fn from_json(input: &str) -> Result<Self> {
        let value = json::parse(input)?;
        let obj = strict_object(
            &value,
            "signed SFD token",
            &[
                "token_hex",
                "payload_sha256",
                "provenance",
                "vehicle_verified",
            ],
        )?;
        let token_hex = string_field(obj, "token_hex", "signed SFD token")?;
        let token_bytes = parse_sfd_user_token_hex(token_hex)?;
        let payload_sha256 =
            normalize_sha256_hex(string_field(obj, "payload_sha256", "signed SFD token")?)?;
        let provenance = match obj.iter().find(|(k, _)| k == "provenance") {
            Some((_, Json::String(s))) if !s.trim().is_empty() => s.clone(),
            Some((_, Json::String(_))) | None => "external-json".to_string(),
            Some(_) => {
                return Err(Error::Protocol(
                    "signed SFD token field 'provenance' must be a string".into(),
                ))
            }
        };
        if let Some((_, v)) = obj.iter().find(|(k, _)| k == "vehicle_verified") {
            match v {
                Json::Bool(false) => {}
                Json::Bool(true) => {
                    return Err(Error::Protocol(
                        "signed SFD token has vehicle_verified=true; tokens must stay vehicle_verified=false".into(),
                    ))
                }
                _ => {
                    return Err(Error::Protocol(
                        "signed SFD token field 'vehicle_verified' must be a boolean".into(),
                    ))
                }
            }
        }
        SignedSfdToken::new(token_bytes, payload_sha256, provenance)
    }
}

/// Pluggable user-controlled signing/unlock provider. OpenLaunch never
/// generates or forges keys/tokens; it only passes the payload-bound bundle
/// to the user's authorized manual token or local signing command.
pub trait SecurityUnlockProvider {
    fn sign_bundle(&mut self, bundle: &Sfd2WriteBundle) -> Result<SignedSfdToken>;
}

/// Loads a user-obtained token from a file: either raw hex token bytes, or
/// strict JSON `{"token_hex":"...","payload_sha256":"..."}`.
///
/// The JSON form is payload-bound and fails closed when `payload_sha256`
/// does not equal the bundle's computed digest. Raw hex cannot carry a
/// payload binding (it is accepted as a legacy/manual user token and attached
/// to the bundle's own verified digest with an explicit provenance marker),
/// so JSON is required whenever A/B payload isolation must be enforced.
pub struct ManualTokenFileProvider {
    pub path: PathBuf,
}

impl ManualTokenFileProvider {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        ManualTokenFileProvider { path: path.into() }
    }
}

impl SecurityUnlockProvider for ManualTokenFileProvider {
    fn sign_bundle(&mut self, bundle: &Sfd2WriteBundle) -> Result<SignedSfdToken> {
        bundle.verify_payload_sha256()?;
        let expected = bundle.computed_payload_sha256()?;
        let text = fs::read_to_string(&self.path)
            .map_err(|e| Error::Io(format!("read token file {}: {e}", self.path.display())))?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(Error::Protocol(format!(
                "token file {} is empty",
                self.path.display()
            )));
        }
        let token = if trimmed.starts_with('{') {
            let value = json::parse(trimmed)?;
            let obj = strict_object(
                &value,
                "manual token file",
                &[
                    "token_hex",
                    "payload_sha256",
                    "provenance",
                    "vehicle_verified",
                ],
            )?;
            let token_bytes =
                parse_sfd_user_token_hex(string_field(obj, "token_hex", "manual token file")?)?;
            let declared =
                normalize_sha256_hex(string_field(obj, "payload_sha256", "manual token file")?)?;
            if declared != expected {
                return Err(Error::Protocol(format!(
                    "manual token payload_sha256 mismatch: token is bound to {declared} but bundle payload is {expected}; refusing to send token"
                )));
            }
            if let Some((_, v)) = obj.iter().find(|(k, _)| k == "vehicle_verified") {
                match v {
                    Json::Bool(false) => {}
                    Json::Bool(true) => {
                        return Err(Error::Protocol(
                            "manual token has vehicle_verified=true; tokens must stay vehicle_verified=false".into(),
                        ))
                    }
                    _ => {
                        return Err(Error::Protocol(
                            "manual token field 'vehicle_verified' must be a boolean".into(),
                        ))
                    }
                }
            }
            let provenance = match obj.iter().find(|(k, _)| k == "provenance") {
                Some((_, Json::String(s))) if !s.trim().is_empty() => s.clone(),
                Some((_, Json::String(_))) | None => "manual-token-file:json".to_string(),
                Some(_) => {
                    return Err(Error::Protocol(
                        "manual token field 'provenance' must be a string".into(),
                    ))
                }
            };
            SignedSfdToken::new(token_bytes, declared, provenance)?
        } else {
            let token_bytes = parse_sfd_user_token_hex(trimmed)?;
            SignedSfdToken::new(
                token_bytes,
                expected,
                "manual-token-file:raw-hex(unbound-payload)",
            )?
        };
        token.verify_for_bundle(bundle)?;
        Ok(token)
    }
}

fn spawn_pipe_reader<R: Read + Send + 'static>(
    mut reader: R,
    label: &'static str,
) -> JoinHandle<Result<String>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        reader
            .read_to_end(&mut bytes)
            .map_err(|e| Error::Io(format!("read auth-cmd {label}: {e}")))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    })
}

fn join_pipe_reader(handle: Option<JoinHandle<Result<String>>>) -> Result<String> {
    match handle {
        Some(handle) => handle
            .join()
            .map_err(|_| Error::Io("auth-cmd pipe reader thread panicked".into()))?,
        None => Ok(String::new()),
    }
}

/// Runs a user-configured local authorized signing helper:
/// `--auth-cmd <program>` receives the deterministic `Sfd2WriteBundle` JSON
/// on stdin and must print a `SignedSfdToken` JSON object on stdout.
///
/// Fail-closed on spawn failure, non-zero exit, timeout (child killed),
/// malformed JSON, `vehicle_verified:true`, or a `payload_sha256` that does
/// not match the bundle digest.
pub struct ExternalCommandProvider {
    pub program: String,
    pub timeout: Duration,
}

impl ExternalCommandProvider {
    pub fn new(program: impl Into<String>) -> Self {
        ExternalCommandProvider {
            program: program.into(),
            timeout: SFD2_AUTH_CMD_TIMEOUT,
        }
    }

    pub fn with_timeout(program: impl Into<String>, timeout: Duration) -> Self {
        ExternalCommandProvider {
            program: program.into(),
            timeout,
        }
    }
}

impl SecurityUnlockProvider for ExternalCommandProvider {
    fn sign_bundle(&mut self, bundle: &Sfd2WriteBundle) -> Result<SignedSfdToken> {
        bundle.verify_payload_sha256()?;
        if self.program.trim().is_empty() {
            return Err(Error::Protocol("auth-cmd program must not be empty".into()));
        }
        let input = bundle.to_json_string();
        let mut child = Command::new(&self.program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Io(format!("spawn auth-cmd '{}': {e}", self.program)))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(input.as_bytes()).map_err(|e| {
                let _ = child.kill();
                let _ = child.wait();
                Error::Io(format!("write auth-cmd '{}' stdin: {e}", self.program))
            })?;
            // Dropping stdin closes the pipe so the helper sees EOF.
        }
        let stdout_handle = child
            .stdout
            .take()
            .map(|pipe| spawn_pipe_reader(pipe, "stdout"));
        let stderr_handle = child
            .stderr
            .take()
            .map(|pipe| spawn_pipe_reader(pipe, "stderr"));
        let deadline = Instant::now() + self.timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(Error::Protocol(format!(
                            "auth-cmd '{}' timed out after {:?}; child killed",
                            self.program, self.timeout
                        )));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::Io(format!("wait auth-cmd '{}': {e}", self.program)));
                }
            }
        };
        let stdout = join_pipe_reader(stdout_handle)?;
        let stderr = join_pipe_reader(stderr_handle)?;
        if !status.success() {
            return Err(Error::Protocol(format!(
                "auth-cmd '{}' exited with {status}: {}",
                self.program,
                stderr.trim()
            )));
        }
        if stdout.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "auth-cmd '{}' produced empty stdout (expected SignedSfdToken JSON)",
                self.program
            )));
        }
        let mut token = SignedSfdToken::from_json(stdout.trim()).map_err(|e| {
            Error::Protocol(format!(
                "auth-cmd '{}' produced malformed SignedSfdToken JSON: {e}",
                self.program
            ))
        })?;
        if token.provenance == "external-json" {
            token.provenance = format!("external-command:{}", self.program);
        }
        token.verify_for_bundle(bundle)?;
        Ok(token)
    }
}

fn normalize_sha256_hex(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.len() != 64 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Protocol(
            "payload_sha256 must be a 64-character hex SHA-256 digest".into(),
        ));
    }
    Ok(trimmed.to_ascii_lowercase())
}

fn decode_hex_bytes(text: &str, field: &str) -> Result<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) || !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Protocol(format!(
            "invalid hex in '{field}': expected even-length hex string"
        )));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let hi = (pair[0] as char)
            .to_digit(16)
            .ok_or_else(|| Error::Protocol(format!("invalid hex in '{field}'")))?;
        let lo = (pair[1] as char)
            .to_digit(16)
            .ok_or_else(|| Error::Protocol(format!("invalid hex in '{field}'")))?;
        out.push(((hi << 4) | lo) as u8);
    }
    Ok(out)
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0F) as usize] as char);
    }
    out
}

fn strict_object<'a>(
    value: &'a Json,
    context: &str,
    allowed_fields: &[&str],
) -> Result<&'a [(String, Json)]> {
    let obj = value
        .as_object()
        .ok_or_else(|| Error::Protocol(format!("{context} JSON root must be an object")))?;
    let mut seen = HashSet::new();
    for (key, _) in obj {
        if !seen.insert(key.as_str()) {
            return Err(Error::Protocol(format!(
                "duplicate {context} JSON field '{key}'"
            )));
        }
        if !allowed_fields.contains(&key.as_str()) {
            return Err(Error::Protocol(format!(
                "unknown {context} JSON field '{key}'"
            )));
        }
    }
    Ok(obj)
}

fn field<'a>(obj: &'a [(String, Json)], key: &str, context: &str) -> Result<&'a Json> {
    obj.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
        .ok_or_else(|| Error::Protocol(format!("{context}: missing field '{key}'")))
}

fn string_field<'a>(obj: &'a [(String, Json)], key: &str, context: &str) -> Result<&'a str> {
    field(obj, key, context)?
        .as_str()
        .ok_or_else(|| Error::Protocol(format!("{context}: field '{key}' must be a string")))
}

fn bool_field(obj: &[(String, Json)], key: &str, context: &str) -> Result<bool> {
    match field(obj, key, context)? {
        Json::Bool(value) => Ok(*value),
        _ => Err(Error::Protocol(format!(
            "{context}: field '{key}' must be a boolean"
        ))),
    }
}

fn u16_field(obj: &[(String, Json)], key: &str, context: &str) -> Result<u16> {
    let value = field(obj, key, context)?;
    let n = value
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0 && *n <= u16::MAX as f64 && n.fract() == 0.0)
        .ok_or_else(|| {
            Error::Protocol(format!(
                "{context}: field '{key}' must be an integer 0..=65535"
            ))
        })?;
    Ok(n as u16)
}

fn u8_field(obj: &[(String, Json)], key: &str, context: &str) -> Result<u8> {
    let value = field(obj, key, context)?;
    let n = value
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0 && *n <= u8::MAX as f64 && n.fract() == 0.0)
        .ok_or_else(|| {
            Error::Protocol(format!(
                "{context}: field '{key}' must be an integer 0..=255"
            ))
        })?;
    Ok(n as u8)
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

#[cfg(test)]
mod sfd2_tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::MockTransport;
    use crate::transport::Frame;

    fn sample_bundle() -> Sfd2WriteBundle {
        let payload = vec![0xDE, 0xAD, 0xBE, 0xEF];
        Sfd2WriteBundle {
            bundle_version: SFD2_BUNDLE_VERSION.to_string(),
            vin: "VF112345678901234".to_string(),
            ecu_part_number: "OL-RENAULT-PN00".to_string(),
            ecu_serial: "0123456789ABCDEF".to_string(),
            asam_odx_id: "EV_GatewICAS1MEBUNECE".to_string(),
            asam_odx_version: "1.0".to_string(),
            is_sfd2_unece: true,
            hood_open_firewall_status: Some("00ff".to_string()),
            target_service: Sfd2TargetService::WriteDataByIdentifier,
            target_id: 0xF199,
            previous_value_hex: "00000000".to_string(),
            target_payload_hex: "deadbeef".to_string(),
            payload_sha256: compute_sfd2_payload_sha256(0x2E, 0xF199, &payload),
            challenge_mechanism: Sfd2ChallengeMechanism::RoutineControl {
                challenge_rid: 0xFF00,
            },
            ecu_challenge_hex: "01".to_string(),
            vehicle_verified: false,
        }
    }

    fn unique_tmp_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-wp30-{label}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    struct ZeroFrameTransport {
        frames_sent: usize,
    }

    impl Transport for ZeroFrameTransport {
        fn send(&mut self, _frame: &Frame) -> Result<()> {
            self.frames_sent += 1;
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(None)
        }
    }

    #[test]
    fn payload_sha256_exact_vectors_and_mismatch() {
        assert_eq!(
            compute_sfd2_payload_sha256(0x2E, 0xF199, &[0xDE, 0xAD, 0xBE, 0xEF]),
            "13a1894a0a78651c8082d88bc742c6f5bd5de82084c656238102a2ede500a49d"
        );
        assert_eq!(
            compute_sfd2_payload_sha256(0x31, 0x4567, &[0x01, 0x02]),
            "38a8ecbaf36eb26df436026b810b7ba9b41c93e7090187f20574fe7b231156e5"
        );
        let bundle = sample_bundle();
        assert_eq!(
            bundle.payload_sha256,
            bundle.computed_payload_sha256().unwrap()
        );
        bundle.verify_payload_sha256().unwrap();

        let mut tampered = bundle.clone();
        tampered.payload_sha256 = "0".repeat(64);
        assert!(matches!(
            tampered.verify_payload_sha256(),
            Err(Error::Protocol(_))
        ));
        // Changing one payload byte invalidates the stored digest.
        let mut changed = bundle.clone();
        changed.target_payload_hex = "deadbeee".to_string();
        assert!(matches!(
            changed.verify_payload_sha256(),
            Err(Error::Protocol(_))
        ));
        // target_service / target_id are part of the digest input too.
        let mut changed_id = bundle.clone();
        changed_id.target_id = 0xF198;
        assert!(changed_id.verify_payload_sha256().is_err());
        let mut changed_service = bundle.clone();
        changed_service.target_service = Sfd2TargetService::RoutineControl;
        assert!(changed_service.verify_payload_sha256().is_err());
    }

    #[test]
    fn bundle_json_roundtrip_is_deterministic_and_strict() {
        let bundle = sample_bundle();
        let text = bundle.to_json_string();
        assert_eq!(text, bundle.to_json_string());
        assert!(text.contains("\"vehicle_verified\":false"), "{text}");
        assert!(text.contains("\"bundle_version\":\"openlaunch-sfd2-v1\""));
        assert!(text.contains("\"target_service\":\"0x2E\""));
        assert!(text.contains("\"hood_open_firewall_status\":\"00ff\""));
        let parsed = Sfd2WriteBundle::from_json(&text).unwrap();
        assert_eq!(parsed, bundle);
        assert_eq!(parsed.to_json_string(), text);

        // No hood status serializes as null and round-trips.
        let mut no_hood = bundle.clone();
        no_hood.hood_open_firewall_status = None;
        no_hood.challenge_mechanism =
            Sfd2ChallengeMechanism::UdsAuthentication0x29 { subfunction: 0x01 };
        no_hood.is_sfd2_unece = false;
        let text = no_hood.to_json_string();
        assert!(text.contains("\"hood_open_firewall_status\":null"));
        assert_eq!(Sfd2WriteBundle::from_json(&text).unwrap(), no_hood);
        // The optional hood status field may also be omitted entirely.
        let without_hood = text.replace("\"hood_open_firewall_status\":null,", "");
        assert!(!without_hood.contains("hood_open_firewall_status"));
        assert_eq!(Sfd2WriteBundle::from_json(&without_hood).unwrap(), no_hood);

        // Unknown field rejected.
        let unknown = text.replacen("{", "{\"extra\":1,", 1);
        assert!(matches!(
            Sfd2WriteBundle::from_json(&unknown),
            Err(Error::Protocol(_))
        ));
        // Duplicate field rejected (parser preserves duplicate keys).
        let dup = text.replacen(
            "\"vin\":\"VF112345678901234\"",
            "\"vin\":\"VF112345678901234\",\"vin\":\"VF112345678901234\"",
            1,
        );
        assert!(matches!(
            Sfd2WriteBundle::from_json(&dup),
            Err(Error::Protocol(_))
        ));
        // vehicle_verified:true rejected.
        let verified = text.replacen("\"vehicle_verified\":false", "\"vehicle_verified\":true", 1);
        assert!(matches!(
            Sfd2WriteBundle::from_json(&verified),
            Err(Error::Protocol(_))
        ));
        // Wrong version rejected.
        let bad_version = text.replacen("openlaunch-sfd2-v1", "openlaunch-sfd2-v2", 1);
        assert!(matches!(
            Sfd2WriteBundle::from_json(&bad_version),
            Err(Error::Protocol(_))
        ));
        // Bad hex rejected.
        let bad_hex = text.replacen(
            "\"target_payload_hex\":\"deadbeef\"",
            "\"target_payload_hex\":\"ZZ\"",
            1,
        );
        assert!(matches!(
            Sfd2WriteBundle::from_json(&bad_hex),
            Err(Error::Protocol(_))
        ));
        let bad_odd_hex = text.replacen(
            "\"ecu_challenge_hex\":\"01\"",
            "\"ecu_challenge_hex\":\"0\"",
            1,
        );
        assert!(matches!(
            Sfd2WriteBundle::from_json(&bad_odd_hex),
            Err(Error::Protocol(_))
        ));
        // SHA mismatch rejected on parse.
        let mut wrong_sha = bundle.clone();
        wrong_sha.payload_sha256 = "a".repeat(64);
        let wrong_text = json::stringify(&wrong_sha.to_json());
        assert!(matches!(
            Sfd2WriteBundle::from_json(&wrong_text),
            Err(Error::Protocol(_))
        ));
        // Missing field rejected.
        let missing = text.replace("\"is_sfd2_unece\":false,", "");
        assert!(matches!(
            Sfd2WriteBundle::from_json(&missing),
            Err(Error::Protocol(_))
        ));
        // Challenge mechanism strictness.
        let bad_mech = text.replacen(
            "\"challenge_mechanism\":{\"type\":\"uds_authentication_0x29\",\"subfunction\":1}",
            "\"challenge_mechanism\":{\"type\":\"uds_authentication_0x29\",\"subfunction\":1,\"challenge_rid\":1}",
            1,
        );
        assert!(matches!(
            Sfd2WriteBundle::from_json(&bad_mech),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn prepares_bundle_from_mock_ecu_and_never_writes_in_real_readonly() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let bundle = {
            let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
            prepare_sfd2_bundle(
                &mut client,
                brand.ecus[0].request_id,
                &Sfd2PrepareOptions {
                    target_did: 0xF199,
                    target_payload: vec![0xDE, 0xAD, 0xBE, 0xEF],
                    challenge: Sfd2ChallengeMechanism::RoutineControl {
                        challenge_rid: 0xFF00,
                    },
                    security_access_level: Some(0x01),
                    hood_open_firewall_status: Some(vec![0x00, 0xFF]),
                    unece_override: false,
                },
            )
            .unwrap()
        };
        assert_eq!(bundle.bundle_version, SFD2_BUNDLE_VERSION);
        assert_eq!(bundle.vin, brand.vin);
        assert!(bundle.ecu_part_number.starts_with("OL-RENAULT-PN"));
        assert!(!bundle.ecu_serial.is_empty());
        assert_eq!(bundle.asam_odx_id, "");
        assert_eq!(bundle.asam_odx_version, "");
        assert!(!bundle.is_sfd2_unece);
        assert_eq!(bundle.hood_open_firewall_status.as_deref(), Some("00ff"));
        assert_eq!(
            bundle.target_service,
            Sfd2TargetService::WriteDataByIdentifier
        );
        assert_eq!(bundle.target_id, 0xF199);
        assert_eq!(bundle.previous_value_hex, "00000000");
        assert_eq!(bundle.target_payload_hex, "deadbeef");
        assert_eq!(
            bundle.payload_sha256,
            "13a1894a0a78651c8082d88bc742c6f5bd5de82084c656238102a2ede500a49d"
        );
        assert_eq!(
            bundle.challenge_mechanism,
            Sfd2ChallengeMechanism::RoutineControl {
                challenge_rid: 0xFF00
            }
        );
        assert_eq!(bundle.ecu_challenge_hex, "01");
        assert!(!bundle.vehicle_verified);
        bundle.validate().unwrap();

        // 0x29 authentication challenge path on the mock ECU.
        let mut mock = MockTransport::new(brand);
        let auth_bundle = {
            let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
            prepare_sfd2_bundle(
                &mut client,
                brand.ecus[0].request_id,
                &Sfd2PrepareOptions {
                    target_did: 0xF199,
                    target_payload: vec![0x01, 0x02, 0x03, 0x04],
                    challenge: Sfd2ChallengeMechanism::UdsAuthentication0x29 { subfunction: 0x01 },
                    security_access_level: Some(0x01),
                    hood_open_firewall_status: None,
                    unece_override: true,
                },
            )
            .unwrap()
        };
        assert_eq!(
            auth_bundle.challenge_mechanism,
            Sfd2ChallengeMechanism::UdsAuthentication0x29 { subfunction: 0x01 }
        );
        assert_eq!(auth_bundle.ecu_challenge_hex, "11223344");
        assert!(auth_bundle.is_sfd2_unece);
        auth_bundle.validate().unwrap();

        // RealReadOnly fails closed before any frame.
        let mut transport = ZeroFrameTransport { frames_sent: 0 };
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
            let err = prepare_sfd2_bundle(
                &mut client,
                brand.ecus[0].request_id,
                &Sfd2PrepareOptions {
                    target_did: 0xF199,
                    target_payload: vec![0xDE, 0xAD],
                    challenge: Sfd2ChallengeMechanism::RoutineControl {
                        challenge_rid: 0xFF00,
                    },
                    security_access_level: None,
                    hood_open_firewall_status: None,
                    unece_override: false,
                },
            )
            .unwrap_err();
            assert!(matches!(err, Error::Blocked(_)), "{err:?}");
        }
        assert_eq!(transport.frames_sent, 0);
    }

    #[test]
    fn manual_token_provider_verifies_bundle_binding() {
        let bundle = sample_bundle();
        let dir = unique_tmp_dir("manual-token");
        let hex_token = "aabbccdd";
        let json_path = dir.join("token.json");
        fs::write(
            &json_path,
            format!(
                "{{\"token_hex\":\"{hex_token}\",\"payload_sha256\":\"{}\"}}",
                bundle.payload_sha256
            ),
        )
        .unwrap();
        let mut provider = ManualTokenFileProvider::new(&json_path);
        let token = provider.sign_bundle(&bundle).unwrap();
        assert_eq!(token.token_bytes, vec![0xAA, 0xBB, 0xCC, 0xDD]);
        assert_eq!(token.payload_sha256, bundle.payload_sha256);
        assert_eq!(token.provenance, "manual-token-file:json");
        assert!(!token.vehicle_verified);
        assert!(token
            .to_json_string()
            .contains("\"vehicle_verified\":false"));
        assert_eq!(
            SignedSfdToken::from_json(&token.to_json_string()).unwrap(),
            token
        );
        token.verify_for_bundle(&bundle).unwrap();

        // Mismatched payload_sha256 (token for payload A sent with B) fails
        // closed.
        let mismatch_path = dir.join("mismatch.json");
        fs::write(
            &mismatch_path,
            format!(
                "{{\"token_hex\":\"{hex_token}\",\"payload_sha256\":\"{}\"}}",
                "b".repeat(64)
            ),
        )
        .unwrap();
        let err = ManualTokenFileProvider::new(&mismatch_path)
            .sign_bundle(&bundle)
            .unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref m) if m.contains("mismatch")),
            "{err:?}"
        );

        // Raw hex token file is accepted as an unbound manual token.
        let raw_path = dir.join("token.hex");
        fs::write(&raw_path, "0xAA BB CC DD\n").unwrap();
        let raw_token = ManualTokenFileProvider::new(&raw_path)
            .sign_bundle(&bundle)
            .unwrap();
        assert_eq!(raw_token.token_bytes, vec![0xAA, 0xBB, 0xCC, 0xDD]);
        assert_eq!(raw_token.payload_sha256, bundle.payload_sha256);
        assert!(raw_token.provenance.contains("raw-hex"));

        // Empty / malformed token files fail closed.
        let empty_path = dir.join("empty.json");
        fs::write(&empty_path, "  ").unwrap();
        assert!(ManualTokenFileProvider::new(&empty_path)
            .sign_bundle(&bundle)
            .is_err());
        let bad_path = dir.join("bad.json");
        fs::write(
            &bad_path,
            format!(
                "{{\"token_hex\":\"ZZ\",\"payload_sha256\":\"{}\",\"extra\":1}}",
                bundle.payload_sha256
            ),
        )
        .unwrap();
        assert!(ManualTokenFileProvider::new(&bad_path)
            .sign_bundle(&bundle)
            .is_err());
        // Token JSON with vehicle_verified:true rejected.
        let verified_path = dir.join("verified.json");
        fs::write(
            &verified_path,
            format!(
                "{{\"token_hex\":\"{hex_token}\",\"payload_sha256\":\"{}\",\"vehicle_verified\":true}}",
                bundle.payload_sha256
            ),
        )
        .unwrap();
        assert!(ManualTokenFileProvider::new(&verified_path)
            .sign_bundle(&bundle)
            .is_err());
        // Tampered bundle digest is rejected before token comparison.
        let mut tampered = bundle.clone();
        tampered.payload_sha256 = "c".repeat(64);
        assert!(ManualTokenFileProvider::new(&json_path)
            .sign_bundle(&tampered)
            .is_err());

        // SignedSfdToken strict parser.
        let token_json = format!(
            "{{\"token_hex\":\"{hex_token}\",\"payload_sha256\":\"{}\",\"provenance\":\"helper\",\"vehicle_verified\":false}}",
            bundle.payload_sha256
        );
        let parsed = SignedSfdToken::from_json(&token_json).unwrap();
        assert_eq!(parsed.provenance, "helper");
        assert!(SignedSfdToken::from_json(&token_json.replacen("{", "{\"extra\":1,", 1)).is_err());
        assert!(SignedSfdToken::from_json(&token_json.replacen(
            "\"vehicle_verified\":false",
            "\"vehicle_verified\":true",
            1
        ))
        .is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    fn write_executable_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        fs::write(&path, body).unwrap();
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn external_command_provider_pipes_bundle_and_fails_closed() {
        let bundle = sample_bundle();
        let dir = unique_tmp_dir("auth-cmd");
        let sha = bundle.payload_sha256.clone();
        let ok_script = write_executable_script(
            &dir,
            "sign_ok.sh",
            &format!(
                "#!/bin/sh\ninput=$(cat)\ncase \"$input\" in *'\"bundle_version\":\"openlaunch-sfd2-v1\"'*) ;; *) exit 9 ;; esac\nprintf '%s' '{{\"token_hex\":\"aabbccdd\",\"payload_sha256\":\"{sha}\"}}'\n"
            ),
        );
        let mut provider = ExternalCommandProvider::new(ok_script.to_string_lossy().to_string());
        let token = provider.sign_bundle(&bundle).unwrap();
        assert_eq!(token.token_bytes, vec![0xAA, 0xBB, 0xCC, 0xDD]);
        assert_eq!(token.payload_sha256, sha);
        assert!(token.provenance.starts_with("external-command:"));
        assert!(!token.vehicle_verified);
        token.verify_for_bundle(&bundle).unwrap();

        // Payload SHA mismatch fails closed.
        let mismatch_script = write_executable_script(
            &dir,
            "sign_mismatch.sh",
            &format!(
                "#!/bin/sh\ncat >/dev/null\nprintf '%s' '{{\"token_hex\":\"aabbccdd\",\"payload_sha256\":\"{}\"}}'\n",
                "d".repeat(64)
            ),
        );
        let err = ExternalCommandProvider::new(mismatch_script.to_string_lossy().to_string())
            .sign_bundle(&bundle)
            .unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref m) if m.contains("mismatch")),
            "{err:?}"
        );

        // Non-zero exit fails closed.
        let fail_script =
            write_executable_script(&dir, "sign_fail.sh", "#!/bin/sh\ncat >/dev/null\nexit 3\n");
        let err = ExternalCommandProvider::new(fail_script.to_string_lossy().to_string())
            .sign_bundle(&bundle)
            .unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref m) if m.contains("exited")),
            "{err:?}"
        );

        // Malformed JSON fails closed.
        let malformed_script = write_executable_script(
            &dir,
            "sign_malformed.sh",
            "#!/bin/sh\ncat >/dev/null\nprintf 'not-json'\n",
        );
        let err = ExternalCommandProvider::new(malformed_script.to_string_lossy().to_string())
            .sign_bundle(&bundle)
            .unwrap_err();
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");

        // Timeout kills the child and fails closed.
        let timeout_script =
            write_executable_script(&dir, "sign_timeout.sh", "#!/bin/sh\nexec sleep 5\n");
        let start = Instant::now();
        let err = ExternalCommandProvider::with_timeout(
            timeout_script.to_string_lossy().to_string(),
            Duration::from_millis(120),
        )
        .sign_bundle(&bundle)
        .unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref m) if m.contains("timed out")),
            "{err:?}"
        );
        assert!(start.elapsed() < Duration::from_secs(3));

        // Spawn failure fails closed.
        let missing = dir.join("does-not-exist");
        let err = ExternalCommandProvider::new(missing.to_string_lossy().to_string())
            .sign_bundle(&bundle)
            .unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sfd2_prepare_needs_real_write_for_real_tier_but_sim_allowed() {
        // The dedicated prepare/write command mode gates live in the CLI;
        // here we assert the core prepare guard for both real non-write tiers.
        for mode in [SafetyMode::RealReadOnly, SafetyMode::RealClearDtc] {
            let mut transport = ZeroFrameTransport { frames_sent: 0 };
            {
                let mut client = UdsClient::new(&mut transport, mode);
                let err = prepare_sfd2_bundle(
                    &mut client,
                    0x7E0,
                    &Sfd2PrepareOptions {
                        target_did: 0xF199,
                        target_payload: vec![0x01],
                        challenge: Sfd2ChallengeMechanism::RoutineControl {
                            challenge_rid: 0xFF00,
                        },
                        security_access_level: None,
                        hood_open_firewall_status: None,
                        unece_override: false,
                    },
                )
                .unwrap_err();
                assert!(matches!(err, Error::Blocked(_)), "{mode:?}: {err:?}");
            }
            assert_eq!(transport.frames_sent, 0, "{mode:?}");
        }
        // Sanity: the real-write tier rejects an empty payload before any
        // frame as well.
        let mut transport = ZeroFrameTransport { frames_sent: 0 };
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            assert!(prepare_sfd2_bundle(
                &mut client,
                0x7E0,
                &Sfd2PrepareOptions {
                    target_did: 0xF199,
                    target_payload: vec![],
                    challenge: Sfd2ChallengeMechanism::RoutineControl {
                        challenge_rid: 0xFF00,
                    },
                    security_access_level: None,
                    hood_open_firewall_status: None,
                    unece_override: false,
                },
            )
            .is_err());
        }
        assert_eq!(transport.frames_sent, 0);
    }
}
