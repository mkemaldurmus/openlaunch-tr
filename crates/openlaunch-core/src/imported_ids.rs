//! Imported-definition CAN id selection and overrides.
//!
//! Imported files (ddt4all XML/JSON, OBDb signalsets, ODX-D) often carry
//! their own request/response CAN ids, but real vehicles may use a
//! different pair and some definitions omit addressing entirely. These
//! helpers pick the brand-pack ECU used as the fallback and resolve the
//! effective ids while never pairing a new request id with an old
//! definition response id.

use crate::brands::{BrandProfile, EcuProfile};
use crate::ddt4all_ecu::EcuMeta;
use crate::obdb::ObdbCommand;
use crate::odx::OdxDatabase;
use crate::transport::{Error, Result};

/// Explicit CAN id overrides supplied by the user (CLI flags).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IdOverrides {
    pub request_id: Option<u32>,
    pub response_id: Option<u32>,
}

/// Effective request/response CAN ids for an imported definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedIds {
    pub request_id: u32,
    pub response_id: Option<u32>,
}

/// Select a brand-pack ECU for an imported read.
///
/// Precedence: explicit decimal `index_override`, then `name_override`
/// matched case-insensitively against pack ECU names (trimmed), then the
/// positional decimal ECU index, else index 0.
pub fn select_ecu<'a>(
    brand: &'a BrandProfile,
    positional: Option<&str>,
    name_override: Option<&str>,
    index_override: Option<&str>,
) -> Result<(usize, &'a EcuProfile)> {
    if brand.ecus.is_empty() {
        return Err(Error::Protocol(format!(
            "brand pack '{}' has no ECUs",
            brand.id
        )));
    }
    if let Some(raw) = index_override {
        let index = parse_index(raw)?;
        let ecu = brand.ecus.get(index).ok_or_else(|| {
            Error::Protocol(format!(
                "ECU index {index} out of range for brand '{}' (0..{})",
                brand.id,
                brand.ecus.len()
            ))
        })?;
        return Ok((index, ecu));
    }
    if let Some(raw) = name_override {
        let name = raw.trim();
        if let Some((index, ecu)) = brand
            .ecus
            .iter()
            .enumerate()
            .find(|(_, ecu)| ecu.name.eq_ignore_ascii_case(name))
        {
            return Ok((index, ecu));
        }
        let available: Vec<&str> = brand.ecus.iter().map(|ecu| ecu.name).collect();
        return Err(Error::Protocol(format!(
            "unknown ECU '{name}' for brand '{}' (available: {})",
            brand.id,
            available.join(", ")
        )));
    }
    if let Some(raw) = positional {
        let index = parse_index(raw)?;
        let ecu = brand.ecus.get(index).ok_or_else(|| {
            Error::Protocol(format!(
                "ECU index {index} out of range for brand '{}' (0..{})",
                brand.id,
                brand.ecus.len()
            ))
        })?;
        return Ok((index, ecu));
    }
    Ok((0, &brand.ecus[0]))
}

fn parse_index(raw: &str) -> Result<usize> {
    raw.trim().parse::<usize>().map_err(|_| {
        Error::Protocol(format!(
            "invalid ECU index '{raw}': expected a decimal index"
        ))
    })
}

fn resolve_ids(
    definition_request_id: Option<u32>,
    definition_response_id: Option<u32>,
    fallback: u32,
    overrides: &IdOverrides,
) -> ResolvedIds {
    let request_id = overrides
        .request_id
        .or(definition_request_id)
        .unwrap_or(fallback);
    let response_id = if let Some(response_id) = overrides.response_id {
        Some(response_id)
    } else if overrides.request_id.is_none() || overrides.request_id == definition_request_id {
        definition_response_id
    } else {
        // A request-id override different from the definition's own
        // request id must never inherit the old response id.
        None
    };
    ResolvedIds {
        request_id,
        response_id,
    }
}

/// Resolve ids for a ddt4all ECU definition (`send_id` / `recv_id`).
pub fn resolve_ddt4all(meta: &EcuMeta, fallback: u32, ov: &IdOverrides) -> ResolvedIds {
    resolve_ids(meta.send_id, meta.recv_id, fallback, ov)
}

/// Resolve ids for an OBDb command (`hdr` / `rax`).
pub fn resolve_obdb(cmd: &ObdbCommand, fallback: u32, ov: &IdOverrides) -> ResolvedIds {
    resolve_ids(cmd.hdr, cmd.rax, fallback, ov)
}

/// Resolve ids for an ODX database (`CP_CanPhysReqId` /
/// `CP_CanRespUSDTId` comparams).
pub fn resolve_odx(db: &OdxDatabase, fallback: u32, ov: &IdOverrides) -> ResolvedIds {
    resolve_ids(db.can_request_id, db.can_response_id, fallback, ov)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;

    #[test]
    fn select_ecu_precedence_and_errors() {
        let brand = by_id("renault").unwrap();
        assert_eq!(select_ecu(brand, None, None, None).unwrap().0, 0);

        // Positional decimal index is used when no explicit override.
        assert_eq!(select_ecu(brand, Some("2"), None, None).unwrap().0, 2);

        // Name match trims and ignores ASCII case.
        let (index, ecu) = select_ecu(brand, Some("3"), Some("  abs  "), None).unwrap();
        assert_eq!(index, 1);
        assert_eq!(ecu.name, "ABS");

        // Explicit index wins over name and positional values.
        let (index, ecu) = select_ecu(brand, Some("2"), Some("ABS"), Some("4")).unwrap();
        assert_eq!(index, 4);
        assert_eq!(ecu.name, "Airbag (SRS)");

        let err = select_ecu(brand, None, Some("nope"), None).unwrap_err();
        assert!(
            err.to_string().contains("unknown ECU 'nope'"),
            "unexpected error: {err}"
        );
        let err = select_ecu(brand, None, None, Some("abc")).unwrap_err();
        assert!(err.to_string().contains("invalid ECU index"), "{err}");
        let err = select_ecu(brand, None, None, Some("99")).unwrap_err();
        assert!(err.to_string().contains("out of range"), "{err}");
        let err = select_ecu(brand, Some("-1"), None, None).unwrap_err();
        assert!(err.to_string().contains("invalid ECU index"), "{err}");
    }

    #[test]
    fn resolve_ddt4all_ids_and_override_pairing() {
        let meta = EcuMeta {
            name: "EMS".into(),
            send_id: Some(0x7E0),
            recv_id: Some(0x7E8),
            ..EcuMeta::default()
        };
        let none = IdOverrides::default();
        assert_eq!(
            resolve_ddt4all(&meta, 0x760, &none),
            ResolvedIds {
                request_id: 0x7E0,
                response_id: Some(0x7E8),
            }
        );

        let response_only = IdOverrides {
            request_id: None,
            response_id: Some(0x729),
        };
        assert_eq!(
            resolve_ddt4all(&meta, 0x760, &response_only),
            ResolvedIds {
                request_id: 0x7E0,
                response_id: Some(0x729),
            }
        );

        let same_request = IdOverrides {
            request_id: Some(0x7E0),
            response_id: None,
        };
        assert_eq!(
            resolve_ddt4all(&meta, 0x760, &same_request).response_id,
            Some(0x7E8)
        );

        // A new request id must not inherit the old response id.
        let foreign = IdOverrides {
            request_id: Some(0x700),
            response_id: None,
        };
        assert_eq!(
            resolve_ddt4all(&meta, 0x760, &foreign),
            ResolvedIds {
                request_id: 0x700,
                response_id: None,
            }
        );

        let both = IdOverrides {
            request_id: Some(0x700),
            response_id: Some(0x729),
        };
        assert_eq!(
            resolve_ddt4all(&meta, 0x760, &both),
            ResolvedIds {
                request_id: 0x700,
                response_id: Some(0x729),
            }
        );

        // Definition without ids falls back to the pack ECU id.
        let bare = EcuMeta::default();
        assert_eq!(
            resolve_ddt4all(&bare, 0x760, &none),
            ResolvedIds {
                request_id: 0x760,
                response_id: None,
            }
        );
    }

    #[test]
    fn resolve_obdb_and_odx_use_definition_ids() {
        let cmd = ObdbCommand {
            hdr: Some(0x79B),
            rax: Some(0x7BB),
            mode: 0x21,
            cmd_bytes: vec![0x61],
            signals: Vec::new(),
        };
        let none = IdOverrides::default();
        assert_eq!(
            resolve_obdb(&cmd, 0x7E0, &none),
            ResolvedIds {
                request_id: 0x79B,
                response_id: Some(0x7BB),
            }
        );
        let foreign = IdOverrides {
            request_id: Some(0x79C),
            response_id: None,
        };
        assert_eq!(
            resolve_obdb(&cmd, 0x7E0, &foreign),
            ResolvedIds {
                request_id: 0x79C,
                response_id: None,
            }
        );

        let mut db = OdxDatabase::default();
        db.can_request_id = Some(0x700);
        db.can_response_id = Some(0x729);
        assert_eq!(
            resolve_odx(&db, 0x7E0, &none),
            ResolvedIds {
                request_id: 0x700,
                response_id: Some(0x729),
            }
        );
        let bare = OdxDatabase::default();
        assert_eq!(
            resolve_odx(&bare, 0x7E0, &none),
            ResolvedIds {
                request_id: 0x7E0,
                response_id: None,
            }
        );
    }
}
