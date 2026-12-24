//! Guided 4-step battery/alternator test (Caruspex-style workshop flow).
//!
//! Reads OBD-II Mode 01 PID 0x42 (control module voltage) through the
//! existing [`ObdClient`] and classifies four stages: resting voltage,
//! cranking dip, idle charging and loaded charging. Thresholds are generic
//! 12 V lead-acid guidance, not vehicle-specific.

use crate::obd::ObdClient;
use crate::transport::{Error, Result, Transport};

/// OBD-II Mode 01 PID used as the voltage source (control module voltage).
pub const BATTERY_PID: u8 = 0x42;
/// Default samples per stage (the simulator's 12-sample profile is built
/// for 3 samples per stage).
pub const DEFAULT_SAMPLES_PER_STAGE: usize = 3;

/// The four battery/alternator test stages, in execution order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatteryStage {
    Rest,
    Crank,
    IdleCharge,
    LoadedCharge,
}

/// Stage order used by the guided test.
pub const STAGES: [BatteryStage; 4] = [
    BatteryStage::Rest,
    BatteryStage::Crank,
    BatteryStage::IdleCharge,
    BatteryStage::LoadedCharge,
];

impl BatteryStage {
    pub fn id(self) -> &'static str {
        match self {
            BatteryStage::Rest => "rest",
            BatteryStage::Crank => "crank",
            BatteryStage::IdleCharge => "idle-charge",
            BatteryStage::LoadedCharge => "loaded-charge",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            BatteryStage::Rest => "Resting voltage",
            BatteryStage::Crank => "Cranking dip",
            BatteryStage::IdleCharge => "Idle charging",
            BatteryStage::LoadedCharge => "Loaded charging",
        }
    }

    /// Operator instruction shown in the report for this stage.
    pub fn instruction(self) -> &'static str {
        match self {
            BatteryStage::Rest => "Engine off, ignition on: read resting battery voltage.",
            BatteryStage::Crank => "Crank the engine: capture the lowest voltage during cranking.",
            BatteryStage::IdleCharge => {
                "Engine idling, all electrical loads off: read charging voltage."
            }
            BatteryStage::LoadedCharge => {
                "Engine idling with headlights, A/C and rear defogger on: read charging voltage."
            }
        }
    }
}

/// Result of one sampled stage.
#[derive(Clone, Debug, PartialEq)]
pub struct StageReading {
    pub stage: BatteryStage,
    /// Per-sample voltages in volts.
    pub voltages: Vec<f64>,
    /// Deciding voltage: minimum for `Crank`, average otherwise.
    pub voltage: f64,
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    /// "good" | "attention" | "fail".
    pub verdict: &'static str,
    pub note: String,
}

/// Complete 4-stage test result.
#[derive(Clone, Debug, PartialEq)]
pub struct BatteryTestReport {
    pub stages: Vec<StageReading>,
    /// "pass" (all good) | "attention" | "fail".
    pub overall: &'static str,
}

/// Classify one deciding voltage for a stage.
pub fn classify(stage: BatteryStage, voltage: f64) -> (&'static str, String) {
    match stage {
        BatteryStage::Rest => {
            if voltage >= 12.5 {
                ("good", "Resting voltage normal".into())
            } else if voltage >= 12.2 {
                (
                    "attention",
                    "Battery partially discharged — recharge and retest".into(),
                )
            } else {
                (
                    "fail",
                    "Battery discharged or faulty — charge or replace".into(),
                )
            }
        }
        BatteryStage::Crank => {
            if voltage >= 9.6 {
                ("good", "Cranking dip acceptable".into())
            } else if voltage >= 9.0 {
                (
                    "attention",
                    "Low cranking voltage — check battery age and connections".into(),
                )
            } else {
                (
                    "fail",
                    "Cranking dip too deep — battery or starter circuit fault".into(),
                )
            }
        }
        BatteryStage::IdleCharge => {
            if (13.5..=14.8).contains(&voltage) {
                ("good", "Charging voltage normal".into())
            } else if voltage > 14.8 {
                (
                    "attention",
                    "High charging voltage — check the voltage regulator".into(),
                )
            } else if voltage >= 13.0 {
                (
                    "attention",
                    "Low charging voltage — check alternator drive and belt".into(),
                )
            } else {
                (
                    "fail",
                    "No or very low charging voltage — check alternator/regulator".into(),
                )
            }
        }
        BatteryStage::LoadedCharge => {
            if (13.2..=14.8).contains(&voltage) {
                ("good", "Charging under load normal".into())
            } else if voltage > 14.8 {
                (
                    "attention",
                    "High charging voltage under load — check the voltage regulator".into(),
                )
            } else if voltage >= 12.5 {
                (
                    "attention",
                    "Charging drops under load — check alternator and belt".into(),
                )
            } else {
                (
                    "fail",
                    "Charging fails under load — alternator/regulator or wiring".into(),
                )
            }
        }
    }
}

fn summarize(stage: BatteryStage, voltages: Vec<f64>) -> StageReading {
    let min = voltages.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = voltages.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let avg = voltages.iter().sum::<f64>() / voltages.len() as f64;
    let decider = if stage == BatteryStage::Crank {
        min
    } else {
        avg
    };
    let (verdict, note) = classify(stage, decider);
    StageReading {
        stage,
        voltages,
        voltage: decider,
        min,
        max,
        avg,
        verdict,
        note,
    }
}

/// Read one stage: `samples` consecutive PID 0x42 reads (at least 1).
pub fn read_battery_stage<T: Transport>(
    obd: &mut ObdClient<T>,
    stage: BatteryStage,
    samples: usize,
) -> Result<StageReading> {
    if samples == 0 {
        return Err(Error::Protocol(
            "battery stage needs at least one sample".into(),
        ));
    }
    let mut voltages = Vec::with_capacity(samples);
    for _ in 0..samples {
        let reading = obd.read_pid(BATTERY_PID)?;
        let value = reading.value.ok_or_else(|| {
            Error::Protocol(format!(
                "PID 0x{BATTERY_PID:02X} did not decode to a value"
            ))
        })?;
        voltages.push(value);
    }
    Ok(summarize(stage, voltages))
}

/// Combine stage readings into a report with an overall verdict.
pub fn build_report(stages: Vec<StageReading>) -> BatteryTestReport {
    let overall = if stages.iter().any(|s| s.verdict == "fail") {
        "fail"
    } else if stages.iter().any(|s| s.verdict == "attention") {
        "attention"
    } else {
        "pass"
    };
    BatteryTestReport { stages, overall }
}

/// Run all four stages (no delays; the CLI adds operator pauses).
pub fn run_battery_test<T: Transport>(
    obd: &mut ObdClient<T>,
    samples_per_stage: usize,
) -> Result<BatteryTestReport> {
    let mut stages = Vec::with_capacity(STAGES.len());
    for stage in STAGES {
        stages.push(read_battery_stage(obd, stage, samples_per_stage)?);
    }
    Ok(build_report(stages))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::MockTransport;
    use crate::transport::SafetyMode;

    #[test]
    fn thresholds_classify_each_stage() {
        let cases = [
            (BatteryStage::Rest, 12.9, "good"),
            (BatteryStage::Rest, 12.3, "attention"),
            (BatteryStage::Rest, 11.8, "fail"),
            (BatteryStage::Crank, 10.2, "good"),
            (BatteryStage::Crank, 9.3, "attention"),
            (BatteryStage::Crank, 8.5, "fail"),
            (BatteryStage::IdleCharge, 14.2, "good"),
            (BatteryStage::IdleCharge, 13.2, "attention"),
            (BatteryStage::IdleCharge, 15.2, "attention"),
            (BatteryStage::IdleCharge, 12.0, "fail"),
            (BatteryStage::LoadedCharge, 13.6, "good"),
            (BatteryStage::LoadedCharge, 12.8, "attention"),
            (BatteryStage::LoadedCharge, 12.0, "fail"),
        ];
        for (stage, volts, expected) in cases {
            let (verdict, note) = classify(stage, volts);
            assert_eq!(verdict, expected, "{stage:?} {volts} V: {note}");
            assert!(!note.is_empty());
        }
    }

    #[test]
    fn simulator_reports_all_four_stages_good() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut obd = ObdClient::new(&mut mock, SafetyMode::Simulation);
        let report = run_battery_test(&mut obd, DEFAULT_SAMPLES_PER_STAGE).unwrap();
        let ids: Vec<&str> = report.stages.iter().map(|s| s.stage.id()).collect();
        assert_eq!(ids, vec!["rest", "crank", "idle-charge", "loaded-charge"]);
        for stage in &report.stages {
            assert_eq!(stage.verdict, "good", "{}: {}", stage.stage.id(), stage.note);
            assert_eq!(stage.voltages.len(), 3);
        }
        // Simulator's 12-sample profile: 12.6 / 9.8 / 14.2 / 13.6 V.
        assert!((report.stages[0].voltage - 12.6).abs() < 0.01);
        assert!((report.stages[1].voltage - 9.8).abs() < 0.01);
        assert!((report.stages[2].voltage - 14.2).abs() < 0.01);
        assert!((report.stages[3].voltage - 13.6).abs() < 0.01);
        assert_eq!(report.overall, "pass");
    }

    #[test]
    fn read_only_mode_allows_the_battery_test() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut obd = ObdClient::new(&mut mock, SafetyMode::RealReadOnly);
        let report = run_battery_test(&mut obd, 3).unwrap();
        assert_eq!(report.overall, "pass");
    }
}
