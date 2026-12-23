//! Brand packs: Turkey-market priority order.
//! Each pack pins the simulated ECU topology (request/response IDs), a VIN
//! and example DTCs for the simulator. Real brand databases (DIDs, seed-keys,
//! routines) are imported in later phases on top of this shape.
//!
//! Every pack starts with the core powertrain/chassis/body modules and adds
//! gearbox, SRS airbag, instrument cluster, electric power steering, HVAC
//! and parking-assist modules, mirroring the module topology a Launch-class
//! scan tool enumerates on a real vehicle. ECU order matters: guided
//! functions resolve their target module by role over this list.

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
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body (UCH)", 0x720, 0x728),
          ecu("Gearbox", 0x7E1, 0x7E9), ecu("Airbag (SRS)", 0x7B0, 0x7B8),
          ecu("Instrument cluster", 0x7D0, 0x7D8), ecu("Steering (EPS)", 0x7A0, 0x7A8),
          ecu("HVAC", 0x7C0, 0x7C8), ecu("Parking assist", 0x790, 0x798)],
        &[("P0301", "Cylinder 1 misfire detected"), ("P0171", "System too lean (bank 1)")]),
    brand!("fiat", "Fiat / Stellantis", "ZFA35600000000001",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body (BCM)", 0x720, 0x728),
          ecu("Gearbox", 0x7E1, 0x7E9), ecu("Airbag (SRS)", 0x7B0, 0x7B8),
          ecu("Instrument cluster", 0x7D0, 0x7D8), ecu("Steering (EPS)", 0x7A0, 0x7A8),
          ecu("HVAC", 0x7C0, 0x7C8), ecu("Parking assist", 0x790, 0x798)],
        &[("P0234", "Turbocharger overboost condition"), ("P0401", "EGR flow insufficient")]),
    brand!("ford", "Ford", "WF0FORD0000000001",
        &[ecu("PCM", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body (BCM)", 0x726, 0x72E),
          ecu("Transmission", 0x7E1, 0x7E9), ecu("Airbag (SRS)", 0x7B0, 0x7B8),
          ecu("Instrument cluster", 0x7D0, 0x7D8), ecu("Steering (EPS)", 0x7A0, 0x7A8),
          ecu("HVAC", 0x7C0, 0x7C8), ecu("Parking assist", 0x790, 0x798)],
        &[("P0420", "Catalyst efficiency below threshold (bank 1)"), ("C1234", "Wheel speed sensor input signal missing")]),
    brand!("vag", "Volkswagen Group (VAG)", "WVWZZZ1KZAX000001",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("Gearbox", 0x7E1, 0x7E9), ecu("ABS", 0x760, 0x768),
          ecu("Airbag (SRS)", 0x7B0, 0x7B8), ecu("Instrument cluster", 0x7D0, 0x7D8),
          ecu("Steering (EPS)", 0x7A0, 0x7A8), ecu("HVAC (Climatronic)", 0x7C0, 0x7C8),
          ecu("Parking assist", 0x790, 0x798)],
        &[("P0016", "Crankshaft/camshaft position correlation"), ("P0101", "MAF sensor range/performance")]),
    brand!("hyundai", "Hyundai", "KMHBC41VP12345678",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body", 0x720, 0x728),
          ecu("Gearbox", 0x7E1, 0x7E9), ecu("Airbag (SRS)", 0x7B0, 0x7B8),
          ecu("Instrument cluster", 0x7D0, 0x7D8), ecu("Steering (EPS)", 0x7A0, 0x7A8),
          ecu("HVAC", 0x7C0, 0x7C8), ecu("Parking assist", 0x790, 0x798)],
        &[("P0500", "Vehicle speed sensor malfunction"), ("P0030", "HO2S heater control circuit (bank 1 sensor 1)")]),
    brand!("kia", "Kia", "KNAET515X12345678",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body", 0x720, 0x728),
          ecu("Gearbox", 0x7E1, 0x7E9), ecu("Airbag (SRS)", 0x7B0, 0x7B8),
          ecu("Instrument cluster", 0x7D0, 0x7D8), ecu("Steering (EPS)", 0x7A0, 0x7A8),
          ecu("HVAC", 0x7C0, 0x7C8), ecu("Parking assist", 0x790, 0x798)],
        &[("P0500", "Vehicle speed sensor malfunction"), ("P0030", "HO2S heater control circuit (bank 1 sensor 1)")]),
    brand!("toyota", "Toyota", "SB1B56E10GF000001",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body", 0x720, 0x728),
          ecu("Gearbox", 0x7E1, 0x7E9), ecu("Airbag (SRS)", 0x7B0, 0x7B8),
          ecu("Instrument cluster", 0x7D0, 0x7D8), ecu("Steering (EPS)", 0x7A0, 0x7A8),
          ecu("HVAC", 0x7C0, 0x7C8), ecu("Parking assist", 0x790, 0x798)],
        &[("P0171", "System too lean (bank 1)"), ("P0442", "EVAP system small leak detected")]),
    brand!("opel", "Opel", "W0L0AHL6960000001",
        &[ecu("Engine", 0x7E0, 0x7E8), ecu("ABS", 0x760, 0x768), ecu("Body", 0x720, 0x728),
          ecu("Gearbox", 0x7E1, 0x7E9), ecu("Airbag (SRS)", 0x7B0, 0x7B8),
          ecu("Instrument cluster", 0x7D0, 0x7D8), ecu("Steering (EPS)", 0x7A0, 0x7A8),
          ecu("HVAC", 0x7C0, 0x7C8), ecu("Parking assist", 0x790, 0x798)],
        &[("P0300", "Random/multiple cylinder misfire detected"), ("P0401", "EGR flow insufficient")]),
    brand!("bmw", "BMW / MINI", "WBA8A9108K1234567",
        &[ecu("DME (engine)", 0x300, 0x308), ecu("DSC (ABS)", 0x330, 0x338), ecu("Body (CAS)", 0x360, 0x368),
          ecu("Gearbox (EGS)", 0x310, 0x318), ecu("Airbag (SRS)", 0x340, 0x348),
          ecu("Instrument cluster (KOMBI)", 0x350, 0x358), ecu("Steering (EPS)", 0x370, 0x378),
          ecu("HVAC", 0x380, 0x388), ecu("Parking assist (PDC)", 0x390, 0x398)],
        &[("P0301", "Cylinder 1 misfire detected"), ("P0011", "VANOS intake timing over-advanced")]),
    brand!("mercedes", "Mercedes-Benz", "WDD2040001A000001",
        &[ecu("ME (engine)", 0x300, 0x308), ecu("ESP", 0x307, 0x30F), ecu("SAM (body)", 0x310, 0x318),
          ecu("Gearbox", 0x320, 0x328), ecu("Airbag (SRS)", 0x340, 0x348),
          ecu("Instrument cluster", 0x350, 0x358), ecu("Steering (EPS)", 0x360, 0x368),
          ecu("HVAC", 0x370, 0x378), ecu("Parking assist", 0x380, 0x388)],
        &[("P0301", "Cylinder 1 misfire detected"), ("C1200", "Left front wheel speed sensor malfunction")]),
];

pub fn by_id(id: &str) -> Option<&'static BrandProfile> {
    BRANDS.iter().find(|b| b.id.eq_ignore_ascii_case(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::functions::{resolve_ecu_index, EcuRole};

    #[test]
    fn brand_packs_have_full_topology_with_unique_ids() {
        assert_eq!(BRANDS.len(), 10);
        let mut brand_ids = std::collections::BTreeSet::new();
        for brand in BRANDS {
            assert!(brand_ids.insert(brand.id), "duplicate brand {}", brand.id);
            assert_eq!(brand.vin.len(), 17, "{} VIN must be 17 chars", brand.id);
            assert!(brand.ecus.len() >= 8, "{} topology too small", brand.id);
            let mut reqs = std::collections::BTreeSet::new();
            let mut resps = std::collections::BTreeSet::new();
            for ecu in brand.ecus {
                assert!(reqs.insert(ecu.request_id), "{} duplicate request id 0x{:03X}", brand.id, ecu.request_id);
                assert!(resps.insert(ecu.response_id), "{} duplicate response id 0x{:03X}", brand.id, ecu.response_id);
                assert!(!ecu.name.is_empty());
            }
            // Core roles must resolve in every pack.
            assert!(resolve_ecu_index(brand, EcuRole::Engine).is_some(), "{} engine", brand.id);
            assert!(resolve_ecu_index(brand, EcuRole::Abs).is_some(), "{} abs", brand.id);
            assert!(resolve_ecu_index(brand, EcuRole::Gearbox).is_some(), "{} gearbox", brand.id);
            // VAG intentionally has no body module in its pack yet.
            if brand.id == "vag" {
                assert_eq!(resolve_ecu_index(brand, EcuRole::Body), None);
            } else {
                assert!(resolve_ecu_index(brand, EcuRole::Body).is_some(), "{} body", brand.id);
            }
            // Topology modules every pack should expose.
            for module in ["Airbag", "Instrument", "Steering", "HVAC", "Parking"] {
                assert!(
                    brand.ecus.iter().any(|e| e.name.contains(module)),
                    "{} missing {module} module",
                    brand.id
                );
            }
        }
        assert!(by_id("RENAULT").is_some());
        assert!(by_id("nope").is_none());
    }

    #[test]
    fn core_ecu_indices_are_stable_for_guided_functions() {
        let renault = by_id("renault").unwrap();
        assert_eq!(renault.ecus[0].name, "Engine");
        assert_eq!(renault.ecus[1].name, "ABS");
        assert_eq!(renault.ecus[2].name, "Body (UCH)");
        let vag = by_id("vag").unwrap();
        assert_eq!(vag.ecus[1].name, "Gearbox");
        assert_eq!(vag.ecus[2].name, "ABS");
        let bmw = by_id("bmw").unwrap();
        assert_eq!(bmw.ecus[2].name, "Body (CAS)");
    }
}
