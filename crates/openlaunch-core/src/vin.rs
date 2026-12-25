//! VIN decoding (ISO 3779) and brand-profile auto-matching.
//!
//! A 17-character VIN splits into WMI (positions 1–3, manufacturer),
//! VDS (4–9, vehicle descriptor), a model-year code (position 10), a plant
//! code (11) and the serial number (12–17). [`decode_vin`] resolves the WMI
//! to one of the ten brand packs; [`identify_vehicle`] sweeps the standard
//! physical-address ranges with TesterPresent, reads the VIN (DID `0xF190`)
//! from the first responder that answers, and returns the matched profile —
//! the "connect and it just works" step of a Launch-class tool.

use crate::brands::{by_id, BrandProfile};
use crate::transport::{Error, Result, Transport};
use crate::uds::{sweep, SweptEcu, UdsClient, STANDARD_SWEEP_RANGES};

/// Decoded VIN fields.
#[derive(Clone, Debug, PartialEq)]
pub struct VinInfo {
    pub vin: String,
    /// World Manufacturer Identifier (first 3 chars).
    pub wmi: String,
    /// Vehicle Descriptor Section (positions 4–9).
    pub vds: String,
    /// Model-year code character (position 10).
    pub model_year_char: char,
    /// Model year decoded from the code char (30-year cycle: letters map to
    /// 2010–2030 and digits `1`–`9` to 2001–2009; the code repeats every 30
    /// years, so this is the most recent cycle).
    pub model_year: u16,
    /// Assembly plant code (position 11).
    pub plant: char,
    /// Serial number (positions 12–17).
    pub serial: String,
    /// Matched brand pack, if the WMI is known.
    pub brand: Option<&'static BrandProfile>,
}

/// WMI prefix (3 chars) → brand-pack id. Prefixes are matched exactly;
/// every pack's own VIN must resolve to its brand (covered by tests).
const WMI_BRAND: &[(&str, &str)] = &[
    // Renault / Dacia
    ("VF1", "renault"), ("VF2", "renault"), ("VF6", "renault"), ("VF8", "renault"),
    ("UU1", "renault"), ("UU9", "renault"),
    // Fiat / Stellantis cars & LCV (incl. Alfa Romeo WMI used by the group)
    ("ZFA", "fiat"), ("ZAR", "fiat"), ("ZCF", "fiat"),
    // Ford (incl. Ford Otosan, Türkiye: NM0)
    ("WF0", "ford"), ("WFO", "ford"), ("NM0", "ford"), ("VS6", "ford"),
    // Volkswagen Group
    ("WVW", "vag"), ("WAU", "vag"), ("WVG", "vag"), ("VSS", "vag"), ("SKD", "vag"),
    ("TMB", "vag"), ("WP0", "vag"),
    // Hyundai
    ("KMH", "hyundai"), ("KMF", "hyundai"), ("NLH", "hyundai"),
    // Kia
    ("KNA", "kia"), ("KLE", "kia"), ("KNE", "kia"),
    // Toyota (incl. SB1 — Toyota Türkiye, Sakarya)
    ("SB1", "toyota"), ("SB0", "toyota"), ("JTD", "toyota"), ("JTJ", "toyota"),
    ("JTK", "toyota"), ("JTL", "toyota"), ("JTM", "toyota"), ("JTN", "toyota"),
    // Opel / Vauxhall
    ("W0L", "opel"), ("W0V", "opel"), ("W0S", "opel"),
    // BMW / MINI
    ("WBA", "bmw"), ("WBS", "bmw"), ("WBU", "bmw"), ("WBX", "bmw"),
    // Mercedes-Benz
    ("WDD", "mercedes"), ("WDB", "mercedes"), ("WDC", "mercedes"), ("WDF", "mercedes"),
    ("W1K", "mercedes"), ("W1N", "mercedes"),
];

/// Brand pack for a WMI (first 3 chars of a VIN), case-insensitive.
pub fn brand_for_wmi(wmi: &str) -> Option<&'static BrandProfile> {
    let wmi = wmi.trim().to_ascii_uppercase();
    WMI_BRAND
        .iter()
        .find(|(prefix, _)| *prefix == wmi)
        .and_then(|(_, brand_id)| by_id(brand_id))
}

/// Try to map a manufacturer/WMI name from the unified database to one of
/// the built-in brand packs (heuristic, case-insensitive keyword match).
pub fn brand_for_manufacturer(name: &str) -> Option<&'static BrandProfile> {
    let lower = name.to_ascii_lowercase();
    const RULES: &[(&[&str], &str)] = &[
        (&["renault", "dacia"], "renault"),
        (&["fiat", "alfa", "stellantis", "lancia", "abarth", "maserati"], "fiat"),
        (&["ford"], "ford"),
        (&["volkswagen", "audi", "skoda", "seat", "porsche"], "vag"),
        (&["hyundai"], "hyundai"),
        (&["kia"], "kia"),
        (&["toyota", "lexus"], "toyota"),
        (&["opel", "vauxhall", "gm "], "opel"),
        (&["bmw", "mini"], "bmw"),
        (&["mercedes", "daimler"], "mercedes"),
    ];
    RULES
        .iter()
        .find(|(needles, _)| needles.iter().any(|n| lower.contains(n)))
        .and_then(|(_, id)| by_id(id))
}

/// Scan a byte buffer for the first contiguous 17-character VIN-shaped
/// ASCII sequence (ISO 3779 shape: alphanumeric, no I/O/Q). Used on raw
/// diagnostic responses and session-log frames.
pub fn find_vin_in_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 17 {
        return None;
    }
    for start in 0..=bytes.len() - 17 {
        let window = &bytes[start..start + 17];
        if !window.iter().all(|b| b.is_ascii_alphanumeric()) {
            continue;
        }
        let candidate = String::from_utf8_lossy(window).to_string();
        if let Ok(valid) = validate_vin(&candidate) {
            return Some(valid);
        }
    }
    None
}

/// Extract a VIN from whitespace-separated hex byte text (e.g. an ELM327
/// K-Line OBD response with headers off).
pub fn find_vin_in_hex_text(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    for token in text.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| !c.is_ascii_hexdigit());
        if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) {
            continue;
        }
        let mut ok = true;
        for pair in cleaned.as_bytes().chunks(2) {
            match std::str::from_utf8(pair)
                .ok()
                .and_then(|s| u8::from_str_radix(s, 16).ok())
            {
                Some(b) => bytes.push(b),
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            break;
        }
    }
    find_vin_in_bytes(&bytes)
}

/// Model year for a VIN year-code character (30-year cycle, see
/// [`VinInfo::model_year`]): letters A–Y (excluding I/O/Q/U/Z) map to
/// 2010–2030 and digits `1`–`9` to 2001–2009. Returns `None` for non-year
/// characters.
pub fn model_year_for_char(c: char) -> Option<u16> {
    const LETTERS: &str = "ABCDEFGHJKLMNPRSTVWXY"; // no I, O, Q, U, Z
    if let Some(idx) = LETTERS.find(c) {
        return Some(2010 + idx as u16);
    }
    if ('1'..='9').contains(&c) {
        return Some(2001 + (c as u16 - '1' as u16));
    }
    None
}

/// Validate VIN shape: exactly 17 alphanumeric chars, letters I/O/Q are
/// forbidden by ISO 3779 (confusable with 1/0).
pub fn validate_vin(raw: &str) -> Result<String> {
    let vin = raw.trim().to_ascii_uppercase();
    let chars = vin.chars();
    let count = chars.clone().count();
    if count != 17 {
        return Err(Error::Protocol(format!(
            "bad VIN '{raw}': expected 17 characters, got {count}"
        )));
    }
    for c in chars {
        if !c.is_ascii_alphanumeric() {
            return Err(Error::Protocol(format!(
                "bad VIN '{raw}': non-alphanumeric character '{c}'"
            )));
        }
        if matches!(c, 'I' | 'O' | 'Q') {
            return Err(Error::Protocol(format!(
                "bad VIN '{raw}': letter '{c}' is not allowed in a VIN"
            )));
        }
    }
    Ok(vin)
}

/// Decode a VIN and match its brand pack by WMI.
pub fn decode_vin(raw: &str) -> Result<VinInfo> {
    let vin = validate_vin(raw)?;
    let bytes: Vec<char> = vin.chars().collect();
    let year_char = bytes[9];
    let model_year = model_year_for_char(year_char).ok_or_else(|| {
        Error::Protocol(format!("bad VIN '{vin}': '{year_char}' is not a model-year code"))
    })?;
    Ok(VinInfo {
        wmi: vin[0..3].to_string(),
        vds: vin[3..9].to_string(),
        model_year_char: year_char,
        model_year,
        plant: bytes[10],
        serial: vin[11..17].to_string(),
        brand: brand_for_wmi(&vin[0..3]),
        vin,
    })
}

/// Result of a vehicle identification sweep.
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleId {
    pub vin: VinInfo,
    /// Every ECU that answered the TesterPresent sweep, in id order.
    pub responders: Vec<SweptEcu>,
    /// Part number (DID 0xF187) from the VIN ECU, if readable.
    pub part_number: Option<String>,
    /// Software version (DID 0xF189) from the VIN ECU, if readable.
    pub software_version: Option<String>,
}

/// Identify the connected vehicle: sweep the standard physical ranges,
/// read the VIN from the first ECU that answers DID `0xF190`, and decode
/// its brand profile from the WMI. Read-class only, so it works in both
/// safety modes.
pub fn identify_vehicle<T: Transport>(client: &mut UdsClient<T>) -> Result<VehicleId> {
    let responders = sweep(client, STANDARD_SWEEP_RANGES)?;
    for ecu in &responders {
        if let Ok(vin) = client.read_vin(ecu.request_id) {
            if vin.trim().is_empty() {
                continue;
            }
            if let Ok(info) = decode_vin(&vin) {
                let mut read_text = |did: u16| -> Option<String> {
                    client
                        .read_did(ecu.request_id, did)
                        .ok()
                        .map(|b| {
                            String::from_utf8_lossy(&b)
                                .trim_matches(|c| c == ' ' || c == '\0')
                                .to_string()
                        })
                        .filter(|s| !s.is_empty())
                };
                let part_number = read_text(0xF187);
                let software_version = read_text(0xF189);
                return Ok(VehicleId {
                    vin: info,
                    responders,
                    part_number,
                    software_version,
                });
            }
        }
    }
    Err(Error::Protocol(
        "no ECU answered with a readable VIN".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::BRANDS;
    use crate::sim::MockTransport;
    use crate::transport::SafetyMode;
    use crate::uds::STANDARD_SWEEP_RANGES;

    #[test]
    fn every_pack_vin_decodes_to_its_own_brand() {
        for brand in BRANDS {
            let info = decode_vin(brand.vin).unwrap();
            assert_eq!(info.brand.map(|b| b.id), Some(brand.id), "VIN {}", brand.vin);
            assert_eq!(info.vin.len(), 17);
            assert_eq!(info.wmi, &brand.vin[0..3]);
        }
    }

    #[test]
    fn decode_splits_fields_and_year_cycle() {
        let info = decode_vin("VF112345678901234").unwrap();
        assert_eq!(info.wmi, "VF1");
        assert_eq!(info.vds, "123456");
        assert_eq!(info.model_year_char, '7');
        assert_eq!(info.model_year, 2007);
        assert_eq!(info.plant, '8');
        assert_eq!(info.serial, "901234");
        assert_eq!(model_year_for_char('A'), Some(2010));
        assert_eq!(model_year_for_char('P'), Some(2023));
        assert_eq!(model_year_for_char('Y'), Some(2030));
        assert_eq!(model_year_for_char('1'), Some(2001));
        assert_eq!(model_year_for_char('9'), Some(2009));
        assert_eq!(model_year_for_char('0'), None);
        assert_eq!(model_year_for_char('U'), None);
        // Lowercase input is normalized; unknown WMI still decodes.
        let info = decode_vin("zzz12345a67890123").unwrap();
        assert_eq!(info.brand, None);
        assert_eq!(info.wmi, "ZZZ");
    }

    #[test]
    fn validate_rejects_malformed_vins() {
        assert!(validate_vin("VF11234567890123").is_err()); // 16 chars
        assert!(validate_vin("VF1123456789012345").is_err()); // 18 chars
        assert!(validate_vin("VF1I2345678901234").is_err()); // letter I
        assert!(validate_vin("VF11234567890O234").is_err()); // letter O
        assert!(validate_vin("VF11234567890Q234").is_err()); // letter Q
        assert!(validate_vin("VF1-2345678901234").is_err()); // punctuation
        assert_eq!(validate_vin(" vf112345678901234 ").unwrap(), "VF112345678901234");
    }

    #[test]
    fn identify_vehicle_on_simulator_both_modes() {
        for mode in [SafetyMode::Simulation, SafetyMode::RealReadOnly] {
            let brand = by_id("renault").unwrap();
            let mut mock = MockTransport::new(brand);
            let mut client = UdsClient::new(&mut mock, mode);
            let id = identify_vehicle(&mut client).unwrap();
            assert_eq!(id.vin.vin, brand.vin);
            assert_eq!(id.vin.brand.map(|b| b.id), Some("renault"));
            assert!(
                id.part_number
                    .as_deref()
                    .unwrap_or("")
                    .starts_with("OL-RENAULT-PN"),
                "part_number: {:?}",
                id.part_number
            );
            assert_eq!(id.software_version.as_deref(), Some("01.0"));
            let reqs: Vec<u32> = id.responders.iter().map(|e| e.request_id).collect();
            assert_eq!(reqs, vec![0x720, 0x760, 0x7E0, 0x7E1]);
            assert!(STANDARD_SWEEP_RANGES.len() >= 3);
        }
        // Wrong pack on the wire still identifies by the VIN it reports:
        // a BMW-pack simulator must decode as BMW, not as the requested pack.
        let bmw = by_id("bmw").unwrap();
        let mut mock = MockTransport::new(bmw);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let id = identify_vehicle(&mut client).unwrap();
        assert_eq!(id.vin.brand.map(|b| b.id), Some("bmw"));
        assert_eq!(id.responders.len(), 9);
    }
    #[test]
    fn finds_vin_in_bytes_and_hex_text_and_maps_manufacturers() {
        let vin = "ZFA35600006123456";
        let mut payload = vec![0x62, 0xF1, 0x90];
        payload.extend_from_slice(vin.as_bytes());
        assert_eq!(find_vin_in_bytes(&payload).as_deref(), Some(vin));
        assert!(find_vin_in_bytes(b"not a vin at all").is_none());
        let hex_text = payload
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(find_vin_in_hex_text(&hex_text).as_deref(), Some(vin));
        assert_eq!(
            brand_for_manufacturer("Fiat Chrysler Automobiles").map(|b| b.id),
            Some("fiat")
        );
        assert_eq!(
            brand_for_manufacturer("Renault SAS").map(|b| b.id),
            Some("renault")
        );
        assert!(brand_for_manufacturer("Unknown Motors").is_none());
    }

}
