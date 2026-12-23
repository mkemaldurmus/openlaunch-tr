//! Brand packs: Turkey-market priority order.
//! Each pack pins the simulated ECU set (request/response IDs), a VIN and
//! example DTCs for the simulator. Real brand databases (DIDs, seed-keys,
//! routines) are imported in later phases on top of this shape.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EcuProfile {
    pub name: &'static str,
    pub request_id: u32,
    pub response_id: u32,
}

const fn ecu(name: &'static str, request_id: u32, response_id: u32) -> EcuProfile {
    EcuProfile { name, request_id, response_id }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrandProfile {
    pub id: &'static str,
    pub display: &'static str,
    pub vin: &'static str,
    pub ecus: &'static [EcuProfile],
    pub dtcs: &'static [(&'static str, &'static str)],
}

macro_rules! brand {
    ($id:expr, $display:expr, $vin:expr, $ecus:expr, $dtcs:expr) => {
        BrandProfile { id: $id, display: $display, vin: $vin, ecus: $ecus, dtcs: $dtcs }
    };
}

pub static BRANDS: &[BrandProfile] = &[
    brand!("renault", "Renault / Dacia", "VF112345678901234",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body (UCH)", 0x720, 0x728)],
        &[("P0301", "Cylinder 1 misfire detected"), ("P0171", "System too lean (bank 1)")]),
    brand!("fiat", "Fiat / Stellantis", "ZFA35600000000001",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body (BCM)", 0x720, 0x728)],
        &[("P0234", "Turbocharger overboost condition"), ("P0401", "EGR flow insufficient")]),
    brand!("ford", "Ford", "WF0FORD0000000001",
        &[ecu("PCM", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body (BCM)", 0x726, 0x72E)],
        &[("P0420", "Catalyst efficiency below threshold (bank 1)"), ("C1234", "Wheel speed sensor input signal missing")]),
    brand!("vag", "Volkswagen Group (VAG)", "WVWZZZ1KZAX000001",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("Gearbox", 0x7E1, 0x7E9), ecu("ABS", 0x760, 0x768)],
        &[("P0016", "Crankshaft/camshaft position correlation"), ("P0101", "MAF sensor range/performance")]),
    brand!("hyundai", "Hyundai", "KMHBC41VP12345678",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body", 0x720, 0x728)],
        &[("P0500", "Vehicle speed sensor malfunction"), ("P0030", "HO2S heater control circuit (bank 1 sensor 1)")]),
    brand!("kia", "Kia", "KNAET515X12345678",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body", 0x720, 0x728)],
        &[("P0500", "Vehicle speed sensor malfunction"), ("P0030", "HO2S heater control circuit (bank 1 sensor 1)")]),
    brand!("toyota", "Toyota", "SB1B56E10GF000001",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body", 0x720, 0x728)],
        &[("P0171", "System too lean (bank 1)"), ("P0442", "EVAP system small leak detected")]),
    brand!("opel", "Opel", "W0L0AHL6960000001",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body", 0x720, 0x728)],
        &[("P0300", "Random/multiple cylinder misfire detected"), ("P0401", "EGR flow insufficient")]),
    brand!("bmw", "BMW / MINI", "WBA8A9108K1234567",
        &[ecu("DME (engine)", 0x300, 0x308), ecu("DSC (ABS)", 0x330, 0x338), ecu("Body (CAS)", 0x360, 0x368)],
        &[("P0301", "Cylinder 1 misfire detected"), ("P0011", "VANOS intake timing over-advanced")]),
    brand!("mercedes", "Mercedes-Benz", "WDD2040001A000001",
        &[ecu("ME (engine)", 0x300, 0x308), ecu("ESP", 0x307, 0x30F), ecu("SAM (body)", 0x310, 0x318)],
        &[("P0301", "Cylinder 1 misfire detected"), ("C1200", "Left front wheel speed sensor malfunction")]),
];

pub fn by_id(id: &str) -> Option<&'static BrandProfile> {
    BRANDS.iter().find(|b| b.id.eq_ignore_ascii_case(id))
}
