//! Unconfirmed-data markers (Caruspex pattern): values and definitions
//! that were not read from a real vehicle are explicitly flagged so the
//! interface, JSON output and HTML reports never present simulated or
//! imported data as verified vehicle readings.

use crate::transport::SafetyMode;

/// Where a reading or report came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provenance {
    /// Produced by the built-in simulator.
    Simulator,
    /// Read from a real vehicle (or a transport standing in for one).
    Vehicle,
    /// Definitions imported from an external database (ddt4all/OBDb/ODX).
    Imported,
}

impl Provenance {
    pub fn as_str(self) -> &'static str {
        match self {
            Provenance::Simulator => "simulator",
            Provenance::Vehicle => "vehicle",
            Provenance::Imported => "imported",
        }
    }

    /// Everything except a real vehicle read is unconfirmed.
    pub fn unconfirmed(self) -> bool {
        !matches!(self, Provenance::Vehicle)
    }

    /// Human-readable reason shown next to the unconfirmed marker.
    pub fn note(self) -> &'static str {
        match self {
            Provenance::Simulator => {
                "simulated vehicle: values are not read from a real vehicle"
            }
            Provenance::Vehicle => "read from the connected vehicle",
            Provenance::Imported => {
                "imported database definitions: not verified on a real vehicle"
            }
        }
    }
}

/// Provenance of live data from a command running in `mode`.
pub fn for_mode(mode: SafetyMode) -> Provenance {
    match mode {
        SafetyMode::Simulation => Provenance::Simulator,
        SafetyMode::RealReadOnly | SafetyMode::RealClearDtc | SafetyMode::RealWrite => {
            Provenance::Vehicle
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulator_and_imported_are_unconfirmed_vehicle_reads_are_not() {
        let sim = for_mode(SafetyMode::Simulation);
        assert_eq!(sim.as_str(), "simulator");
        assert!(sim.unconfirmed());
        assert!(sim.note().contains("not read from a real vehicle"));

        let real = for_mode(SafetyMode::RealReadOnly);
        assert_eq!(real.as_str(), "vehicle");
        assert!(!real.unconfirmed());
        assert!(!real.note().is_empty());

        assert_eq!(Provenance::Imported.as_str(), "imported");
        assert!(Provenance::Imported.unconfirmed());
        assert!(Provenance::Imported.note().contains("not verified"));
    }
}
