//! Live-data signal catalog: named DID signals with byte layout and
//! scale/offset conversion — the internal schema every external data source
//! (OBDb, ddt4all `ecu.zip`, ...) is normalized into.
//!
//! A [`SignalDef`] describes one physical value inside a
//! ReadDataByIdentifier (`0x22`) record: byte offset/length within the DID
//! data, signedness, endianness and the linear conversion
//! `value = raw * scale + offset` used by Launch-class live-data screens.
//! Several signals may share one DID with different offsets.

use crate::transport::{Error, Result, Transport};
use crate::uds::UdsClient;

/// Byte order of a multi-byte signal field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endian {
    Big,
    Little,
}

impl Endian {
    pub fn as_str(self) -> &'static str {
        match self {
            Endian::Big => "big",
            Endian::Little => "little",
        }
    }
}

/// One named live-data signal inside a DID record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignalDef<'a> {
    /// DID this signal is read from (0x22).
    pub did: u16,
    pub name: &'a str,
    pub unit: &'a str,
    /// Byte offset within the DID data record (after the DID echo).
    pub byte_offset: usize,
    /// Field length in bytes (1..=8).
    pub byte_length: usize,
    pub signed: bool,
    pub endian: Endian,
    /// Linear conversion: `value = raw * scale + offset`.
    pub scale: f64,
    pub offset: f64,
}

/// One decoded live-data reading.
#[derive(Clone, Debug, PartialEq)]
pub struct SignalReading<'a> {
    pub def: &'a SignalDef<'a>,
    /// Integer field value before scale/offset.
    pub raw_value: i64,
    /// Converted physical value.
    pub value: f64,
    /// Human-readable text (`"780 rpm"`).
    pub text: String,
}

/// One named bit-field signal inside a DID record (sub-byte fields such
/// as switch states and gear positions that byte-aligned [`SignalDef`]
/// cannot represent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BitSignalDef<'a> {
    pub did: u16,
    pub name: &'a str,
    pub unit: &'a str,
    /// Bit offset within the DID data record. Big-endian fields are
    /// MSB-first from the record start; little-endian fields are
    /// LSB-first (bit 0 of the value is the lowest stream bit).
    pub bit_offset: usize,
    pub bit_length: usize,
    pub signed: bool,
    pub endian: Endian,
    pub scale: f64,
    pub offset: f64,
}

/// One decoded bit-field reading.
#[derive(Clone, Debug, PartialEq)]
pub struct BitSignalReading<'a> {
    pub def: &'a BitSignalDef<'a>,
    pub raw_value: i64,
    pub value: f64,
    pub text: String,
}

/// Decode one bit-field from its DID data record (bytes after DID echo).
pub fn decode_bit_signal<'a>(
    def: &'a BitSignalDef<'a>,
    data: &[u8],
) -> Result<BitSignalReading<'a>> {
    if def.bit_length == 0 || def.bit_length > 64 {
        return Err(Error::Protocol(format!(
            "signal '{}' has invalid bit length {}",
            def.name, def.bit_length
        )));
    }
    let end = def.bit_offset + def.bit_length;
    if end > data.len() * 8 {
        return Err(Error::Protocol(format!(
            "signal '{}' bits {}..{} exceed record of {} bytes",
            def.name,
            def.bit_offset,
            end,
            data.len()
        )));
    }
    let mut raw: u64 = 0;
    match def.endian {
        Endian::Big => {
            for i in 0..def.bit_length {
                let bit = def.bit_offset + i;
                let b = (data[bit / 8] >> (7 - (bit % 8))) & 1;
                raw = (raw << 1) | b as u64;
            }
        }
        Endian::Little => {
            for i in 0..def.bit_length {
                let bit = def.bit_offset + i;
                let b = (data[bit / 8] >> (bit % 8)) & 1;
                raw |= (b as u64) << i;
            }
        }
    }
    let raw_value: i64 = if def.signed && def.bit_length < 64 {
        let sign_bit = 1i64 << (def.bit_length - 1);
        if raw as i64 & sign_bit != 0 {
            raw as i64 - (1i64 << def.bit_length)
        } else {
            raw as i64
        }
    } else {
        raw as i64
    };
    let value = raw_value as f64 * def.scale + def.offset;
    let text = if def.unit.is_empty() {
        fmt_value(value)
    } else {
        format!("{} {}", fmt_value(value), def.unit)
    };
    Ok(BitSignalReading {
        def,
        raw_value,
        value,
        text,
    })
}

/// Simulator-first live signal catalog (engine-oriented signals, answered by
/// the virtual ECUs as DID records). External databases (OBDb, ddt4all
/// `ecu.zip`) normalize into this same shape when imported.
pub static SIGNAL_CATALOG: &[SignalDef] = &[
    SignalDef {
        did: 0x2001,
        name: "Engine speed",
        unit: "rpm",
        byte_offset: 0,
        byte_length: 2,
        signed: false,
        endian: Endian::Big,
        scale: 0.25,
        offset: 0.0,
    },
    SignalDef {
        did: 0x2002,
        name: "Engine coolant temperature",
        unit: "°C",
        byte_offset: 0,
        byte_length: 1,
        signed: false,
        endian: Endian::Big,
        scale: 1.0,
        offset: -40.0,
    },
    SignalDef {
        did: 0x2003,
        name: "Intake air temperature",
        unit: "°C",
        byte_offset: 0,
        byte_length: 1,
        signed: false,
        endian: Endian::Big,
        scale: 1.0,
        offset: -40.0,
    },
    SignalDef {
        did: 0x2004,
        name: "Throttle position",
        unit: "%",
        byte_offset: 0,
        byte_length: 1,
        signed: false,
        endian: Endian::Big,
        scale: 100.0 / 255.0,
        offset: 0.0,
    },
    SignalDef {
        did: 0x2005,
        name: "Vehicle speed",
        unit: "km/h",
        byte_offset: 0,
        byte_length: 1,
        signed: false,
        endian: Endian::Big,
        scale: 1.0,
        offset: 0.0,
    },
    SignalDef {
        did: 0x2006,
        name: "Calculated engine load",
        unit: "%",
        byte_offset: 0,
        byte_length: 1,
        signed: false,
        endian: Endian::Big,
        scale: 100.0 / 255.0,
        offset: 0.0,
    },
    SignalDef {
        did: 0x2007,
        name: "Fuel level",
        unit: "%",
        byte_offset: 0,
        byte_length: 1,
        signed: false,
        endian: Endian::Big,
        scale: 100.0 / 255.0,
        offset: 0.0,
    },
    SignalDef {
        did: 0x2008,
        name: "Control module voltage",
        unit: "V",
        byte_offset: 0,
        byte_length: 2,
        signed: false,
        endian: Endian::Big,
        scale: 0.001,
        offset: 0.0,
    },
    SignalDef {
        did: 0x2009,
        name: "Ambient air temperature",
        unit: "°C",
        byte_offset: 0,
        byte_length: 1,
        signed: false,
        endian: Endian::Big,
        scale: 1.0,
        offset: -40.0,
    },
    SignalDef {
        did: 0x200A,
        name: "Engine oil pressure",
        unit: "bar",
        byte_offset: 0,
        byte_length: 2,
        signed: false,
        endian: Endian::Big,
        scale: 0.01,
        offset: 0.0,
    },
    SignalDef {
        did: 0x200B,
        name: "Injection quantity (avg)",
        unit: "mg/stroke",
        byte_offset: 0,
        byte_length: 2,
        signed: true,
        endian: Endian::Big,
        scale: 0.01,
        offset: 0.0,
    },
    SignalDef {
        did: 0x200C,
        name: "Brake pedal switch",
        unit: "",
        byte_offset: 0,
        byte_length: 1,
        signed: false,
        endian: Endian::Big,
        scale: 1.0,
        offset: 0.0,
    },
];

/// Signals defined for one DID, in catalog order.
pub fn signals_for_did(did: u16) -> Vec<&'static SignalDef<'static>> {
    SIGNAL_CATALOG.iter().filter(|s| s.did == did).collect()
}

/// Find a signal definition by DID (first definition on that DID).
pub fn by_did(did: u16) -> Option<&'static SignalDef<'static>> {
    SIGNAL_CATALOG.iter().find(|s| s.did == did)
}

/// Find a signal definition by name (case-insensitive) or DID hex text
/// such as `"2001"` / `"0x2001"`.
pub fn find(query: &str) -> Option<&'static SignalDef<'static>> {
    let q = query.trim();
    if let Some(def) = SIGNAL_CATALOG
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(q))
    {
        return Some(def);
    }
    let hex = q
        .strip_prefix("0x")
        .or_else(|| q.strip_prefix("0X"))
        .unwrap_or(q);
    u16::from_str_radix(hex, 16).ok().and_then(by_did)
}

fn fmt_value(v: f64) -> String {
    if !v.is_finite() {
        return "null".into();
    }
    let mut s = format!("{v:.3}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if s == "-0" {
        s = "0".into();
    }
    s
}

/// Decode one signal from its DID data record (bytes after the DID echo).
pub fn decode_signal<'a>(def: &'a SignalDef<'a>, data: &[u8]) -> Result<SignalReading<'a>> {
    let start = def.byte_offset;
    let end = start
        .checked_add(def.byte_length)
        .ok_or_else(|| Error::Protocol("signal field overflow".into()))?;
    if def.byte_length == 0 || def.byte_length > 8 || end > data.len() {
        return Err(Error::Protocol(format!(
            "signal '{}' (DID 0x{:04X} bytes {}..{}) exceeds record of {} bytes",
            def.name, def.did, start, end, data.len()
        )));
    }
    let field = &data[start..end];
    let mut raw: u64 = 0;
    match def.endian {
        Endian::Big => {
            for b in field {
                raw = (raw << 8) | *b as u64;
            }
        }
        Endian::Little => {
            for b in field.iter().rev() {
                raw = (raw << 8) | *b as u64;
            }
        }
    }
    let raw_value: i64 = if def.signed {
        let shift = 64 - (def.byte_length as u32) * 8;
        ((raw << shift) as i64) >> shift
    } else {
        raw as i64
    };
    let value = raw_value as f64 * def.scale + def.offset;
    let text = if def.unit.is_empty() {
        fmt_value(value)
    } else {
        format!("{} {}", fmt_value(value), def.unit)
    };
    Ok(SignalReading {
        def,
        raw_value,
        value,
        text,
    })
}

/// Read live signals with one batched `0x22` request per distinct DID set.
///
/// DIDs are de-duplicated (catalog order of first appearance) and fetched
/// with a single multi-DID ReadDataByIdentifier; every definition then
/// decodes its field from the matching record.
pub fn read_live_signals<'a, T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    defs: &[&'a SignalDef<'a>],
) -> Result<Vec<SignalReading<'a>>> {
    if defs.is_empty() {
        return Err(Error::Protocol("no signals to read".into()));
    }
    let mut dids: Vec<u16> = Vec::new();
    for def in defs {
        if !dids.contains(&def.did) {
            dids.push(def.did);
        }
    }
    let records = client.read_dids(request_id, &dids)?;
    let mut out = Vec::with_capacity(defs.len());
    for def in defs {
        let data = records
            .iter()
            .find(|(did, _)| did == &def.did)
            .map(|(_, data)| data.as_slice())
            .ok_or_else(|| {
                Error::Protocol(format!(
                    "ECU did not return DID 0x{:04X} for signal '{}'",
                    def.did, def.name
                ))
            })?;
        out.push(decode_signal(def, data)?);
    }
    Ok(out)
}

/// Read bit-field signals with batched multi-DID `0x22` requests,
/// mirroring [`read_live_signals`].
pub fn read_live_bit_signals<'a, T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    defs: &[&'a BitSignalDef<'a>],
) -> Result<Vec<BitSignalReading<'a>>> {
    if defs.is_empty() {
        return Err(Error::Protocol("no bit signals to read".into()));
    }
    let mut dids: Vec<u16> = Vec::new();
    for def in defs {
        if !dids.contains(&def.did) {
            dids.push(def.did);
        }
    }
    let records = client.read_dids(request_id, &dids)?;
    let mut out = Vec::with_capacity(defs.len());
    for def in defs {
        let data = records
            .iter()
            .find(|(did, _)| did == &def.did)
            .map(|(_, data)| data.as_slice())
            .ok_or_else(|| {
                Error::Protocol(format!(
                    "ECU did not return DID 0x{:04X} for bit signal '{}'",
                    def.did, def.name
                ))
            })?;
        out.push(decode_bit_signal(def, data)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::MockTransport;
    use crate::transport::SafetyMode;

    #[test]
    fn decode_applies_endian_signed_scale_offset() {
        let be: SignalDef = SignalDef {
            did: 0x2001,
            name: "t",
            unit: "rpm",
            byte_offset: 0,
            byte_length: 2,
            signed: false,
            endian: Endian::Big,
            scale: 0.25,
            offset: 0.0,
        };
        let r = decode_signal(&be, &[0x0C, 0x30]).unwrap();
        assert_eq!(r.raw_value, 3120);
        assert_eq!(r.value, 780.0);
        assert_eq!(r.text, "780 rpm");

        let le = SignalDef { endian: Endian::Little, ..be };
        let r = decode_signal(&le, &[0x30, 0x0C]).unwrap();
        assert_eq!(r.value, 780.0);

        let sgn = SignalDef {
            signed: true,
            scale: 0.01,
            unit: "mg",
            ..be
        };
        let r = decode_signal(&sgn, &[0xFF, 0x9C]).unwrap();
        assert_eq!(r.raw_value, -100);
        assert_eq!(r.value, -1.0);

        let off = SignalDef {
            byte_offset: 1,
            byte_length: 1,
            scale: 1.0,
            offset: -40.0,
            unit: "°C",
            ..be
        };
        let r = decode_signal(&off, &[0xAA, 0x7D]).unwrap();
        assert_eq!(r.value, 85.0);

        assert!(decode_signal(&be, &[0x01]).is_err());
        assert!(decode_signal(&off, &[0x01]).is_err());
    }

    #[test]
    fn catalog_is_consistent_and_findable() {
        assert!(!SIGNAL_CATALOG.is_empty());
        let mut dids = std::collections::BTreeSet::new();
        for def in SIGNAL_CATALOG {
            assert!(dids.insert(def.did), "duplicate catalog DID 0x{:04X}", def.did);
            assert!(!def.name.is_empty());
            assert!((1..=8).contains(&def.byte_length));
            assert!(def.scale.is_finite() && def.offset.is_finite());
            assert!(def.scale > 0.0);
            // Every catalog DID must be answered by the simulator with a
            // record long enough for the declared field.
            for tick in 0..4u32 {
                let raw = crate::sim::sim_signal_raw(def.did, tick)
                    .unwrap_or_else(|| panic!("simulator missing DID 0x{:04X}", def.did));
                let reading = decode_signal(def, &raw).unwrap();
                assert!(reading.value.is_finite());
            }
        }
        assert_eq!(find("engine speed").unwrap().did, 0x2001);
        assert_eq!(find("0X2008").unwrap().name, "Control module voltage");
        assert!(find("nope").is_none());
        assert_eq!(signals_for_did(0x2001).len(), 1);
    }

    #[test]
    fn decode_bit_signal_big_little_signed_scaled() {
        let def = BitSignalDef {
            did: 0x2001,
            name: "Gear",
            unit: "",
            bit_offset: 4,
            bit_length: 4,
            signed: false,
            endian: Endian::Big,
            scale: 1.0,
            offset: 0.0,
        };
        assert_eq!(decode_bit_signal(&def, &[0x0F]).unwrap().raw_value, 15);
        assert_eq!(decode_bit_signal(&def, &[0xA0]).unwrap().raw_value, 0);
        // Cross-byte big-endian field.
        let cross = BitSignalDef { bit_offset: 6, bit_length: 4, ..def };
        assert_eq!(decode_bit_signal(&cross, &[0xFF, 0xF0]).unwrap().raw_value, 15);
        // Little-endian LSB-first stream.
        let le = BitSignalDef { endian: Endian::Little, bit_offset: 0, bit_length: 8, ..def };
        assert_eq!(decode_bit_signal(&le, &[0x81]).unwrap().raw_value, 129);
        let le2 = BitSignalDef { bit_offset: 4, bit_length: 12, ..le };
        assert_eq!(decode_bit_signal(&le2, &[0x00, 0x0F]).unwrap().raw_value, 240);
        // Signed two's complement within the field width.
        let sg = BitSignalDef { bit_offset: 0, signed: true, ..def };
        assert_eq!(decode_bit_signal(&sg, &[0xC0]).unwrap().raw_value, -4);
        // Scale/offset folding.
        let sc = BitSignalDef {
            bit_offset: 0,
            bit_length: 8,
            scale: 0.25,
            offset: -40.0,
            unit: "x",
            ..def
        };
        let r = decode_bit_signal(&sc, &[0x81]).unwrap();
        assert_eq!(r.value, 129.0 * 0.25 - 40.0);
        assert_eq!(r.text, "-7.75 x");
        // Out-of-range fields are rejected.
        assert!(decode_bit_signal(&cross, &[0xFF]).is_err());
        let zero = BitSignalDef { bit_length: 0, ..def };
        assert!(decode_bit_signal(&zero, &[0xFF]).is_err());
    }

    #[test]
    fn bit_signals_read_against_simulator() {
        use crate::brands::by_id;
        use crate::sim::MockTransport;
        use crate::transport::SafetyMode;
        use crate::uds::UdsClient;
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let def = BitSignalDef {
            did: 0x2001,
            name: "LowByte",
            unit: "",
            bit_offset: 8,
            bit_length: 8,
            signed: false,
            endian: Endian::Big,
            scale: 1.0,
            offset: 0.0,
        };
        let readings =
            read_live_bit_signals(&mut client, brand.ecus[0].request_id, &[&def]).unwrap();
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].raw_value, 0x30);
        assert_eq!(readings[0].value, 48.0);
    }

    #[test]
    fn live_signals_batch_read_in_simulator_both_modes() {
        let brand = by_id("renault").unwrap();
        for mode in [SafetyMode::Simulation, SafetyMode::RealReadOnly] {
            let mut mock = MockTransport::new(brand);
            let mut client = UdsClient::new(&mut mock, mode);
            let req = brand.ecus[0].request_id;
            let defs: Vec<&SignalDef> = SIGNAL_CATALOG.iter().collect();
            let readings = read_live_signals(&mut client, req, &defs).unwrap();
            assert_eq!(readings.len(), defs.len());
            let by_name = |name: &str| readings.iter().find(|r| r.def.name == name).unwrap();
            // First request on a fresh simulator: tick 0 values.
            assert_eq!(by_name("Engine speed").value, 780.0);
            assert_eq!(by_name("Engine coolant temperature").value, 89.0);
            assert_eq!(by_name("Control module voltage").value, 14.1);
            assert_eq!(by_name("Engine oil pressure").value, 3.5);
            assert_eq!(by_name("Injection quantity (avg)").value, 12.5);
            assert!(by_name("Engine speed").text.ends_with("rpm"));
        }
    }
}
