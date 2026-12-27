//! Ford legacy `0x27` SecurityAccess selection helpers (WP28).
//!
//! Sources (all `vehicle_verified: false`):
//! * `sid206_toolkit/seedkey.py` (MIT) — legacy 3-byte seed / 5-byte secret
//!   24-bit Galois LFSR, implemented in [`crate::seedkey::ford_legacy_key`].
//! * Ford UDS Studio `SECURITY_ACCESS.md`, `ecu_database.py`, `ecus.json` —
//!   verified-first rule order: VBF/profile-specific rule, non-empty F111
//!   hardware-prefix rule (longest prefix), ECU-wide legacy fallback, then
//!   generic wildcard. Missing/ambiguous secrets fail closed.
//! * `f150_ipc_security/README.md` — Level 1 (firmware/programming) vs
//!   Level 3 (extended/As-Built configuration) distinction and the
//!   `1F 7C 69` + `00 00 FA 5F C0` -> `9A 64 CE` vector.
//!
//! The staged `ecu_database.py` stores some legacy entries as a 3-byte
//! `magic` value instead of a 5-byte `secret`. The staged sources do not
//! define how `magic` expands to the 5-byte LFSR secret, so
//! [`FordSecretMaterial::LegacyMagic`] is preserved as metadata but key
//! derivation deliberately fails closed rather than guessing.

use crate::seedkey::ford_legacy_key;
use crate::transport::{Error, Result};

/// Provenance summary for Ford security helpers.
pub const FORD_SECURITY_PROVENANCE: &str = "Ford UDS Studio (SECURITY_ACCESS.md/ecu_database.py/ecus.json), sid206-toolkit (MIT), f150_ipc_security/README.md";
/// Always `false`: source/vector verified only, never bench-confirmed here.
pub const FORD_SECURITY_VEHICLE_VERIFIED: bool = false;

/// Ford SecurityAccess level distinction documented by the F-150 IPC
/// teardown (`f150_ipc_security/README.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FordSecurityLevel {
    /// Level `0x01`: firmware/programming (deep) access.
    Level1,
    /// Level `0x03`: extended/configuration (As-Built) access.
    Level3,
    /// Any other ODX/ECU-defined SecurityAccess level byte.
    Other(u8),
}

impl FordSecurityLevel {
    /// Map a raw UDS SecurityAccess request level byte to metadata.
    pub fn from_level_byte(level: u8) -> Self {
        match level {
            0x01 => FordSecurityLevel::Level1,
            0x03 => FordSecurityLevel::Level3,
            other => FordSecurityLevel::Other(other),
        }
    }

    /// Raw UDS SecurityAccess request level byte.
    pub fn level_byte(self) -> u8 {
        match self {
            FordSecurityLevel::Level1 => 0x01,
            FordSecurityLevel::Level3 => 0x03,
            FordSecurityLevel::Other(level) => level,
        }
    }

    /// Short label (`"L1"`, `"L3"`, or `"other"`).
    pub fn as_str(self) -> &'static str {
        match self {
            FordSecurityLevel::Level1 => "L1",
            FordSecurityLevel::Level3 => "L3",
            FordSecurityLevel::Other(_) => "other",
        }
    }

    /// Always `false`: metadata is drawn from published teardown notes, not
    /// verified on our own vehicle/bench.
    pub const fn vehicle_verified(self) -> bool {
        false
    }
}

/// Descriptive metadata for a [`FordSecurityLevel`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FordSecurityLevelInfo {
    pub level: FordSecurityLevel,
    pub label: &'static str,
    pub access_scope: &'static str,
    pub notes: &'static str,
    pub vehicle_verified: bool,
}

/// Return honest L1/L3 metadata from the staged F-150 IPC teardown.
pub fn ford_security_level_info(level: FordSecurityLevel) -> FordSecurityLevelInfo {
    match level {
        FordSecurityLevel::Level1 => FordSecurityLevelInfo {
            level,
            label: "L1",
            access_scope: "firmware / programming access",
            notes: "Deep access (e.g. IPC gauge calibration and primary-bootloader/CLUT work); the staged F-150 README says L3 does not open it and the secret lives in the protected bootloader. vehicle_verified: false.",
            vehicle_verified: false,
        },
        FordSecurityLevel::Level3 => FordSecurityLevelInfo {
            level,
            label: "L3",
            access_scope: "extended / configuration (As-Built) access",
            notes: "Convenience/As-Built access used by FORScan extended licenses (e.g. chimes, menus); distinct secret from L1. vehicle_verified: false.",
            vehicle_verified: false,
        },
        FordSecurityLevel::Other(_) => FordSecurityLevelInfo {
            level,
            label: "other",
            access_scope: "ODX/ECU-defined SecurityAccess level",
            notes: "Not described by the staged Ford sources; use an explicit verified rule and fail closed without a matching secret. vehicle_verified: false.",
            vehicle_verified: false,
        },
    }
}

/// Recovery material attached to a Ford security rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FordSecretMaterial {
    /// 5-byte 40-bit secret in `sid206_toolkit` wire order.
    LegacySecret([u8; 5]),
    /// 3-byte legacy `magic` from `ecu_database.py`/`ecus.json`. The staged
    /// sources do not specify its expansion to the 5-byte LFSR secret, so
    /// [`FordSecurityRule::key_for_seed`] fails closed for this variant.
    LegacyMagic([u8; 3]),
}

/// Parse a Ford 5-byte secret hex string (`ecu_database.py` format:
/// optional `0x`/whitespace, exactly 10 hex digits).
pub fn parse_ford_secret_hex(text: &str) -> Result<[u8; 5]> {
    let cleaned: String = text
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    let hex = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
        .unwrap_or(cleaned.as_str());
    if hex.len() != 10 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Protocol(format!(
            "invalid Ford 5-byte legacy secret {text:?}: expected 10 hex digits"
        )));
    }
    let mut out = [0u8; 5];
    for (idx, slot) in out.iter_mut().enumerate() {
        let start = idx * 2;
        *slot = u8::from_str_radix(&hex[start..start + 2], 16)
            .map_err(|_| Error::Protocol(format!("invalid Ford 5-byte legacy secret {text:?}")))?;
    }
    Ok(out)
}

/// One Ford SecurityAccess rule imported from a profile/F111 database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FordSecurityRule {
    /// Uppercase F111 hardware prefix; empty means generic wildcard.
    pub hw_prefix: String,
    /// `Some(level)` is level-specific; `None` applies to any level.
    pub level: Option<u8>,
    /// Source algorithm identifier (staged sources use `"ford_3byte"`).
    pub algorithm: String,
    pub secret: FordSecretMaterial,
    /// Optional upstream source note (e.g. `VBFlasher ecu_db.py`).
    pub source: Option<String>,
}

impl FordSecurityRule {
    /// Construct a rule, normalizing the F111 prefix to uppercase/trimmed.
    pub fn new(
        hw_prefix: &str,
        level: Option<u8>,
        algorithm: &str,
        secret: FordSecretMaterial,
    ) -> Self {
        Self {
            hw_prefix: hw_prefix.trim().to_ascii_uppercase(),
            level,
            algorithm: algorithm.to_string(),
            secret,
            source: None,
        }
    }

    /// Convenience constructor for a `ford_3byte` rule with a 5-byte secret.
    pub fn legacy_secret(hw_prefix: &str, level: Option<u8>, secret: [u8; 5]) -> Self {
        Self::new(
            hw_prefix,
            level,
            "ford_3byte",
            FordSecretMaterial::LegacySecret(secret),
        )
    }

    /// Attach an upstream provenance/source note.
    pub fn with_source(mut self, source: &str) -> Self {
        self.source = Some(source.to_string());
        self
    }

    /// Derive the 3-byte key for `seed`, or fail closed if the algorithm is
    /// not the documented legacy `ford_3byte` LFSR or the secret is an
    /// unexpanded 3-byte `magic` value.
    pub fn key_for_seed(&self, seed: &[u8; 3]) -> Result<[u8; 3]> {
        if !self.algorithm.eq_ignore_ascii_case("ford_3byte") {
            return Err(Error::Protocol(format!(
                "unsupported Ford SecurityAccess algorithm {:?}; only legacy ford_3byte is implemented",
                self.algorithm
            )));
        }
        match self.secret {
            FordSecretMaterial::LegacySecret(secret) => Ok(ford_legacy_key(seed, &secret)),
            FordSecretMaterial::LegacyMagic(_) => Err(Error::Protocol(
                "Ford legacy 3-byte magic is preserved as metadata only; staged sources do not define its expansion to the 5-byte LFSR secret (fail closed)"
                    .into(),
            )),
        }
    }
}

/// A VBF/profile-specific rule set (e.g. IPC `GT4T-*`) that can override the
/// F111 and ECU-wide fallbacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FordSecurityProfile {
    pub id: String,
    pub name: String,
    /// Part-number glob patterns (`fnmatchcase`-style `*` / `?`).
    pub match_part_numbers: Vec<String>,
    pub rules: Vec<FordSecurityRule>,
}

impl FordSecurityProfile {
    pub fn matches_part_number(&self, part_number: &str) -> bool {
        let normalized = part_number.trim().to_ascii_uppercase();
        if normalized.is_empty() {
            return false;
        }
        self.match_part_numbers.iter().any(|pattern| {
            let pattern = pattern.trim().to_ascii_uppercase();
            !pattern.is_empty() && ford_glob_match(&pattern, &normalized)
        })
    }

    pub fn rule_for_level(&self, level: u8) -> Option<&FordSecurityRule> {
        self.rules.iter().find(|rule| rule.level == Some(level))
    }
}

/// How a security rule was selected; labels mirror `ecu_database.py`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FordRuleSelectionKind {
    Profile { name: String },
    F111Prefix { prefix: String },
    LegacyEcuFallback,
    GenericWildcard,
}

impl FordRuleSelectionKind {
    pub fn label(&self) -> String {
        match self {
            FordRuleSelectionKind::Profile { name } => format!("VBF profile: {name}"),
            FordRuleSelectionKind::F111Prefix { prefix } => format!("F111 rule: {prefix}"),
            FordRuleSelectionKind::LegacyEcuFallback => {
                "legacy ECU fallback (verified)".to_string()
            }
            FordRuleSelectionKind::GenericWildcard => "generic wildcard fallback".to_string(),
        }
    }
}

/// Selected rule plus the selection tier that won.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FordSecuritySelection<'a> {
    pub rule: &'a FordSecurityRule,
    pub kind: FordRuleSelectionKind,
    pub level: u8,
    pub vehicle_verified: bool,
}

impl FordSecuritySelection<'_> {
    pub fn label(&self) -> String {
        self.kind.label()
    }

    pub fn key_for_seed(&self, seed: &[u8; 3]) -> Result<[u8; 3]> {
        self.rule.key_for_seed(seed)
    }
}

/// One ECU entry from the staged Ford UDS Studio database shape.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FordEcuSecurity {
    pub ecu_id: Option<u16>,
    pub name: String,
    /// ECU-wide fallback rules from the `security` map.
    pub legacy_rules: Vec<FordSecurityRule>,
    /// Project/VBF-specific part-number profiles.
    pub profiles: Vec<FordSecurityProfile>,
    /// Imported F111 prefix / wildcard rules from `security_rules`.
    pub security_rules: Vec<FordSecurityRule>,
}

impl FordEcuSecurity {
    /// Select SecurityAccess material in the verified-first order from
    /// `ecu_database.py` (`select_security_definition`):
    ///
    /// 1. VBF/profile-specific rule;
    /// 2. specific non-empty F111 prefix rule (longest prefix, exact level
    ///    before level-agnostic);
    /// 3. ECU-wide legacy fallback;
    /// 4. generic wildcard rule (empty prefix) last.
    pub fn select(
        &self,
        level: u8,
        f111_hardware: Option<&str>,
        part_numbers: &[&str],
    ) -> Option<FordSecuritySelection<'_>> {
        select_ford_security(
            level,
            f111_hardware,
            part_numbers,
            &self.profiles,
            &self.legacy_rules,
            &self.security_rules,
        )
    }
}

/// Free-function form of [`FordEcuSecurity::select`].
pub fn select_ford_security<'a>(
    level: u8,
    f111_hardware: Option<&str>,
    part_numbers: &[&str],
    profiles: &'a [FordSecurityProfile],
    legacy_rules: &'a [FordSecurityRule],
    security_rules: &'a [FordSecurityRule],
) -> Option<FordSecuritySelection<'a>> {
    // 1. Project/VBF-specific profile. `ecu_database.py` resolves the first
    // profile matching each part number; if it has no rule for this level,
    // continue with the next part number.
    for part_number in part_numbers {
        let Some(profile) = find_matching_ford_profile(profiles, part_number) else {
            continue;
        };
        let Some(rule) = profile.rule_for_level(level) else {
            continue;
        };
        let name = if !profile.name.trim().is_empty() {
            profile.name.trim().to_string()
        } else if !profile.id.trim().is_empty() {
            profile.id.trim().to_string()
        } else {
            (*part_number).to_string()
        };
        return Some(FordSecuritySelection {
            rule,
            kind: FordRuleSelectionKind::Profile { name },
            level,
            vehicle_verified: false,
        });
    }

    // 2. Longest non-empty F111 prefix rule.
    if let Some(rule) = match_ford_f111_prefix(level, f111_hardware, security_rules) {
        let prefix = rule.hw_prefix.trim().to_ascii_uppercase();
        return Some(FordSecuritySelection {
            rule,
            kind: FordRuleSelectionKind::F111Prefix { prefix },
            level,
            vehicle_verified: false,
        });
    }

    // 3. Verified ECU-wide legacy fallback.
    if let Some(rule) = legacy_rules
        .iter()
        .find(|rule| rule.level == Some(level))
    {
        return Some(FordSecuritySelection {
            rule,
            kind: FordRuleSelectionKind::LegacyEcuFallback,
            level,
            vehicle_verified: false,
        });
    }

    // 4. Generic wildcard rule (empty prefix), last resort only.
    if let Some(rule) = match_ford_generic_wildcard(level, security_rules) {
        return Some(FordSecuritySelection {
            rule,
            kind: FordRuleSelectionKind::GenericWildcard,
            level,
            vehicle_verified: false,
        });
    }

    None
}

fn find_matching_ford_profile<'a>(
    profiles: &'a [FordSecurityProfile],
    part_number: &str,
) -> Option<&'a FordSecurityProfile> {
    profiles
        .iter()
        .find(|profile| profile.matches_part_number(part_number))
}

/// Pick the longest non-empty F111 hardware prefix matching `hardware`,
/// preferring an exact-level rule over a level-agnostic rule (mirrors
/// `get_security_definition_for_hw` in `ecu_database.py`). Empty prefixes are
/// ignored here; they belong to the generic wildcard tier.
pub fn match_ford_f111_prefix<'a>(
    level: u8,
    hardware: Option<&str>,
    rules: &'a [FordSecurityRule],
) -> Option<&'a FordSecurityRule> {
    let hardware = hardware?.trim().to_ascii_uppercase();
    if hardware.is_empty() {
        return None;
    }
    for wanted_level in [Some(level), None] {
        let mut best: Option<&FordSecurityRule> = None;
        let mut best_len = 0usize;
        for rule in rules {
            let prefix = rule.hw_prefix.trim().to_ascii_uppercase();
            if prefix.is_empty() || rule.level != wanted_level {
                continue;
            }
            let prefix_len = prefix.len();
            if hardware.starts_with(&prefix) && prefix_len > best_len {
                best = Some(rule);
                best_len = prefix_len;
            }
        }
        if best.is_some() {
            return best;
        }
    }
    None
}

/// Pick a generic wildcard rule (empty `hw_prefix`), preferring the exact
/// level over `None` (mirrors `get_security_wildcard` in `ecu_database.py`).
pub fn match_ford_generic_wildcard(
    level: u8,
    rules: &[FordSecurityRule],
) -> Option<&FordSecurityRule> {
    for wanted_level in [Some(level), None] {
        if let Some(rule) = rules
            .iter()
            .find(|rule| rule.hw_prefix.trim().is_empty() && rule.level == wanted_level)
        {
            return Some(rule);
        }
    }
    None
}

/// Case-normalized `fnmatchcase`-style glob match supporting `*` and `?`.
fn ford_glob_match(pattern: &str, text: &str) -> bool {
    let pattern_chars: Vec<char> = pattern.chars().collect();
    let text_chars: Vec<char> = text.chars().collect();
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;
    while ti < text_chars.len() {
        if pi < pattern_chars.len()
            && (pattern_chars[pi] == '?' || pattern_chars[pi] == text_chars[ti])
        {
            pi += 1;
            ti += 1;
        } else if pi < pattern_chars.len() && pattern_chars[pi] == '*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if let Some(star_pos) = star_pi {
            pi = star_pos + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < pattern_chars.len() && pattern_chars[pi] == '*' {
        pi += 1;
    }
    pi == pattern_chars.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bcm_from_staged_ecus_json() -> FordEcuSecurity {
        FordEcuSecurity {
            ecu_id: Some(0x726),
            name: "BCM (body control)".into(),
            legacy_rules: vec![
                FordSecurityRule::new(
                    "",
                    Some(0x01),
                    "ford_3byte",
                    FordSecretMaterial::LegacyMagic([0xFA, 0xA8, 0xBD]),
                ),
                FordSecurityRule::new(
                    "",
                    Some(0x11),
                    "ford_3byte",
                    FordSecretMaterial::LegacyMagic([0x12, 0x86, 0x65]),
                ),
            ],
            profiles: Vec::new(),
            security_rules: vec![
                FordSecurityRule::legacy_secret(
                    "BV6N",
                    None,
                    parse_ford_secret_hex("F311454C73").unwrap(),
                ),
                FordSecurityRule::legacy_secret(
                    "AV6N",
                    None,
                    parse_ford_secret_hex("F311454C73").unwrap(),
                ),
                FordSecurityRule::legacy_secret(
                    "DV6T",
                    Some(0x01),
                    parse_ford_secret_hex("64000B0C59").unwrap(),
                ),
                FordSecurityRule::legacy_secret(
                    "DV6T",
                    Some(0x03),
                    parse_ford_secret_hex("CD0D52F64D").unwrap(),
                ),
                FordSecurityRule::legacy_secret(
                    "F1FT",
                    Some(0x01),
                    parse_ford_secret_hex("64000B0C59").unwrap(),
                ),
                FordSecurityRule::legacy_secret(
                    "F1FT",
                    Some(0x03),
                    parse_ford_secret_hex("CD0D52F64D").unwrap(),
                ),
                FordSecurityRule::legacy_secret(
                    "F1DT",
                    Some(0x01),
                    parse_ford_secret_hex("64000B0C59").unwrap(),
                ),
                FordSecurityRule::legacy_secret(
                    "F1DT",
                    Some(0x03),
                    parse_ford_secret_hex("CD0D52F64D").unwrap(),
                ),
            ],
        }
    }

    #[test]
    fn selects_f111_prefix_rules_from_staged_bcm_database() {
        let bcm = bcm_from_staged_ecus_json();
        const {
            assert!(!FORD_SECURITY_VEHICLE_VERIFIED);
        }

        // DV6T level 0x01 rule (secret 64000B0C59 from ecus.json).
        let selected = bcm
            .select(0x01, Some("dv6t-14c245-ab"), &[])
            .expect("DV6T rule");
        assert_eq!(
            selected.kind,
            FordRuleSelectionKind::F111Prefix {
                prefix: "DV6T".into()
            }
        );
        assert_eq!(selected.label(), "F111 rule: DV6T");
        assert_eq!(
            selected.rule.secret,
            FordSecretMaterial::LegacySecret([0x64, 0x00, 0x0B, 0x0C, 0x59])
        );
        assert!(!selected.vehicle_verified);
        // Vector computed with staged sid206_toolkit/seedkey.py for the
        // staged secret 64000B0C59 and seed 112233.
        assert_eq!(
            selected.key_for_seed(&[0x11, 0x22, 0x33]).unwrap(),
            [0x86, 0xDD, 0xDC]
        );

        // Same hardware, level 0x03 selects the level-specific CD0D52F64D.
        let level3 = bcm
            .select(0x03, Some("DV6T-14C245-AB"), &[])
            .expect("DV6T L3 rule");
        assert_eq!(
            level3.rule.secret,
            FordSecretMaterial::LegacySecret([0xCD, 0x0D, 0x52, 0xF6, 0x4D])
        );
        assert_eq!(
            level3.key_for_seed(&[0x11, 0x22, 0x33]).unwrap(),
            [0x72, 0x7B, 0x10]
        );

        // Level-agnostic BV6N rule is used when no exact-level prefix matches.
        let bv6n = bcm
            .select(0x01, Some("BV6N-14C245"), &[])
            .expect("BV6N rule");
        assert_eq!(
            bv6n.kind,
            FordRuleSelectionKind::F111Prefix {
                prefix: "BV6N".into()
            }
        );
        assert_eq!(
            bv6n.rule.secret,
            FordSecretMaterial::LegacySecret([0xF3, 0x11, 0x45, 0x4C, 0x73])
        );
        assert_eq!(
            bv6n.key_for_seed(&[0x11, 0x22, 0x33]).unwrap(),
            [0xA8, 0x1A, 0x04]
        );
    }

    #[test]
    fn falls_back_to_legacy_or_wildcard_and_magic_fails_closed() {
        let bcm = bcm_from_staged_ecus_json();
        // Unknown F111 hardware -> ECU-wide legacy fallback (3-byte magic
        // FA A8 BD preserved as metadata; key derivation must fail closed).
        let fallback = bcm
            .select(0x01, Some("UNKNOWN-HW"), &[])
            .expect("legacy fallback");
        assert_eq!(fallback.kind, FordRuleSelectionKind::LegacyEcuFallback);
        assert_eq!(fallback.label(), "legacy ECU fallback (verified)");
        assert_eq!(
            fallback.rule.secret,
            FordSecretMaterial::LegacyMagic([0xFA, 0xA8, 0xBD])
        );
        assert!(fallback.key_for_seed(&[0x11, 0x22, 0x33]).is_err());

        // No legacy level 0x03 for BCM -> generic wildcard last resort.
        let ipc = FordEcuSecurity {
            ecu_id: Some(0x720),
            name: "IPC (instrument cluster)".into(),
            legacy_rules: vec![FordSecurityRule::new(
                "",
                Some(0x01),
                "ford_3byte",
                FordSecretMaterial::LegacyMagic([0x4A, 0x77, 0x22]),
            )],
            profiles: Vec::new(),
            security_rules: vec![
                FordSecurityRule::legacy_secret(
                    "",
                    Some(0x01),
                    parse_ford_secret_hex("621C067260").unwrap(),
                ),
                FordSecurityRule::legacy_secret(
                    "",
                    Some(0x03),
                    parse_ford_secret_hex("8408F57701").unwrap(),
                ),
            ],
        };
        // Level 0x01: legacy ECU fallback outranks the generic wildcard.
        let ipc_l1 = ipc.select(0x01, Some("NO-MATCH"), &[]).expect("IPC L1");
        assert_eq!(ipc_l1.kind, FordRuleSelectionKind::LegacyEcuFallback);
        assert_eq!(
            ipc_l1.rule.secret,
            FordSecretMaterial::LegacyMagic([0x4A, 0x77, 0x22])
        );
        // Level 0x03: only wildcard exists.
        let ipc_l3 = ipc.select(0x03, Some("NO-MATCH"), &[]).expect("IPC L3");
        assert_eq!(ipc_l3.kind, FordRuleSelectionKind::GenericWildcard);
        assert_eq!(ipc_l3.label(), "generic wildcard fallback");
        assert_eq!(
            ipc_l3.key_for_seed(&[0x59, 0x76, 0x92]).unwrap(),
            [0x11, 0x45, 0x6E]
        );

        // Unsupported algorithm fails closed too.
        let unsupported = FordSecurityRule::new(
            "ABCD",
            Some(0x01),
            "ford_hmac_sha1",
            FordSecretMaterial::LegacySecret([0; 5]),
        );
        assert!(unsupported.key_for_seed(&[0; 3]).is_err());
    }

    #[test]
    fn profile_rule_precedes_f111_legacy_and_wildcard() {
        let ipc = FordEcuSecurity {
            ecu_id: Some(0x720),
            name: "IPC (instrument cluster)".into(),
            legacy_rules: vec![FordSecurityRule::new(
                "",
                Some(0x01),
                "ford_3byte",
                FordSecretMaterial::LegacyMagic([0x4A, 0x77, 0x22]),
            )],
            profiles: vec![FordSecurityProfile {
                id: "ipc_gt4t".into(),
                name: "IPC GT4T".into(),
                match_part_numbers: vec!["GT4T-*".into()],
                rules: vec![FordSecurityRule::new(
                    "",
                    Some(0x01),
                    "ford_3byte",
                    FordSecretMaterial::LegacyMagic([0x82, 0x3D, 0x10]),
                )],
            }],
            security_rules: vec![FordSecurityRule::legacy_secret(
                "",
                Some(0x01),
                parse_ford_secret_hex("621C067260").unwrap(),
            )],
        };

        let selected = ipc
            .select(0x01, Some("GT4T-HW"), &["gt4t-14b123-ab"])
            .expect("profile selection");
        assert_eq!(
            selected.kind,
            FordRuleSelectionKind::Profile {
                name: "IPC GT4T".into()
            }
        );
        assert_eq!(selected.label(), "VBF profile: IPC GT4T");
        assert_eq!(
            selected.rule.secret,
            FordSecretMaterial::LegacyMagic([0x82, 0x3D, 0x10])
        );
        assert!(selected.key_for_seed(&[0x59, 0x76, 0x92]).is_err());

        // Profile matches but lacks this level -> falls through to F111 /
        // legacy / wildcard. Unknown part number -> wildcard here.
        let wildcard = ipc
            .select(0x01, Some("OTHER-HW"), &["NOPE-123"])
            .expect("legacy fallback");
        assert_eq!(wildcard.kind, FordRuleSelectionKind::LegacyEcuFallback);
    }

    #[test]
    fn f111_prefix_matching_prefers_longest_and_ignores_empty() {
        // Synthetic selection fixtures (algorithm independent) verify the
        // longest-prefix / exact-level / case-normalization rules.
        let rules = vec![
            FordSecurityRule::legacy_secret("AB", None, [1, 1, 1, 1, 1]),
            FordSecurityRule::legacy_secret("ABCD", None, [2, 2, 2, 2, 2]),
            FordSecurityRule::legacy_secret("ABCD", Some(0x01), [3, 3, 3, 3, 3]),
            FordSecurityRule::legacy_secret("ABCDEF", Some(0x03), [4, 4, 4, 4, 4]),
            FordSecurityRule::legacy_secret("", Some(0x01), [5, 5, 5, 5, 5]),
        ];
        let level1 = match_ford_f111_prefix(0x01, Some("abcdef-123"), &rules).unwrap();
        assert_eq!(level1.secret, FordSecretMaterial::LegacySecret([3; 5]));
        // Level 0x02: no exact-level candidate matches, so the longest
        // level-agnostic prefix (ABCD, secret [2; 5]) wins over AB.
        let level2 = match_ford_f111_prefix(0x02, Some("abcdef-123"), &rules).unwrap();
        assert_eq!(level2.secret, FordSecretMaterial::LegacySecret([2; 5]));
        let level3 = match_ford_f111_prefix(0x03, Some("abcdef-123"), &rules).unwrap();
        assert_eq!(level3.secret, FordSecretMaterial::LegacySecret([4; 5]));
        assert!(match_ford_f111_prefix(0x01, Some(""), &rules).is_none());
        assert!(match_ford_f111_prefix(0x01, None, &rules).is_none());
        // Empty-prefix rule is never returned by the F111 matcher.
        assert!(match_ford_f111_prefix(0x01, Some("ZZZ"), &rules).is_none());
        let wildcard = match_ford_generic_wildcard(0x01, &rules).unwrap();
        assert_eq!(wildcard.secret, FordSecretMaterial::LegacySecret([5; 5]));
    }

    #[test]
    fn level_metadata_distinguishes_l1_and_l3() {
        assert_eq!(FordSecurityLevel::from_level_byte(0x01), FordSecurityLevel::Level1);
        assert_eq!(FordSecurityLevel::from_level_byte(0x03), FordSecurityLevel::Level3);
        assert_eq!(
            FordSecurityLevel::from_level_byte(0x11),
            FordSecurityLevel::Other(0x11)
        );
        assert_eq!(FordSecurityLevel::Level1.level_byte(), 0x01);
        assert_eq!(FordSecurityLevel::Level3.level_byte(), 0x03);
        assert_eq!(FordSecurityLevel::Other(0x11).level_byte(), 0x11);
        assert_eq!(FordSecurityLevel::Level1.as_str(), "L1");
        assert_eq!(FordSecurityLevel::Level3.as_str(), "L3");

        let l1 = ford_security_level_info(FordSecurityLevel::Level1);
        let l3 = ford_security_level_info(FordSecurityLevel::Level3);
        assert!(!l1.vehicle_verified);
        assert!(!l3.vehicle_verified);
        assert!(!FordSecurityLevel::Level1.vehicle_verified());
        assert_ne!(l1.access_scope, l3.access_scope);
        assert!(l1.access_scope.contains("firmware"));
        assert!(l1.notes.contains("bootloader"));
        assert!(l3.access_scope.contains("As-Built") || l3.access_scope.contains("configuration"));
        let other = ford_security_level_info(FordSecurityLevel::Other(0x11));
        assert!(!other.vehicle_verified);
        assert_eq!(other.label, "other");
    }

    #[test]
    fn parses_staged_secret_hex_and_rejects_malformed_values() {
        assert_eq!(
            parse_ford_secret_hex("F311454C73").unwrap(),
            [0xF3, 0x11, 0x45, 0x4C, 0x73]
        );
        assert_eq!(
            parse_ford_secret_hex("64 00 0B 0C 59").unwrap(),
            [0x64, 0x00, 0x0B, 0x0C, 0x59]
        );
        assert_eq!(
            parse_ford_secret_hex("0x64000B0C59").unwrap(),
            [0x64, 0x00, 0x0B, 0x0C, 0x59]
        );
        assert!(parse_ford_secret_hex("6400").is_err());
        assert!(parse_ford_secret_hex("ZZZZZZZZZZ").is_err());
        assert!(parse_ford_secret_hex("").is_err());

        // Invalid/empty part-number patterns never match.
        let profile = FordSecurityProfile {
            id: "p".into(),
            name: "P".into(),
            match_part_numbers: vec!["".into(), "GT4T-*".into()],
            rules: vec![],
        };
        assert!(!profile.matches_part_number(""));
        assert!(profile.matches_part_number("gt4t-abc"));
        assert!(profile.matches_part_number(" GT4T-ABC "));
        assert!(!profile.matches_part_number("OTHER"));
    }
}
