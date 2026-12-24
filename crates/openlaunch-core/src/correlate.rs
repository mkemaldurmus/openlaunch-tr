//! Deterministic hidden-signal correlation (no ML).
//!
//! Compares numeric live-data series from two logs — a reference log
//! (standard OBD/UDS readings, e.g. `obd-log` JSONL or any `samples`
//! document) and a candidate log (e.g. `live` of a private block/DID) —
//! with Pearson's r. Candidates whose |r| passes the threshold are
//! ranked, so opaque bytes that mirror vehicle speed/RPM/temperature can
//! be found without machine learning.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::BTreeMap;

/// One named numeric series extracted from a log.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub name: String,
    pub values: Vec<f64>,
}

/// One reference/candidate match.
#[derive(Clone, Debug, PartialEq)]
pub struct Correlation {
    pub reference: String,
    pub candidate: String,
    pub r: f64,
    pub abs_r: f64,
    pub samples: usize,
    /// "positive" or "negative".
    pub direction: &'static str,
}

/// Pearson's r between two equal-length series. `None` when lengths
/// differ, fewer than two samples exist, or either series has zero
/// variance.
pub fn pearson(a: &[f64], b: &[f64]) -> Option<f64> {
    if a.len() != b.len() || a.len() < 2 {
        return None;
    }
    let n = a.len() as f64;
    let mean_a = a.iter().sum::<f64>() / n;
    let mean_b = b.iter().sum::<f64>() / n;
    let (mut cov, mut var_a, mut var_b) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b.iter()) {
        let dx = x - mean_a;
        let dy = y - mean_b;
        cov += dx * dy;
        var_a += dx * dx;
        var_b += dy * dy;
    }
    if var_a == 0.0 || var_b == 0.0 {
        return None;
    }
    let r = cov / (var_a.sqrt() * var_b.sqrt());
    if r.is_finite() {
        Some(r.clamp(-1.0, 1.0))
    } else {
        None
    }
}

/// Rank every reference×candidate pair whose |r| ≥ `min_abs_r` (with a
/// 1e-12 tolerance for exact ±1.0), sorted by |r| descending then names.
pub fn rank_correlations(
    reference: &[Series],
    candidate: &[Series],
    min_abs_r: f64,
) -> Vec<Correlation> {
    let mut out = Vec::new();
    for r in reference {
        for c in candidate {
            if r.values.len() != c.values.len() || r.values.len() < 2 {
                continue;
            }
            let Some(rv) = pearson(&r.values, &c.values) else {
                continue;
            };
            let abs_r = rv.abs();
            if abs_r + 1e-12 >= min_abs_r {
                out.push(Correlation {
                    reference: r.name.clone(),
                    candidate: c.name.clone(),
                    r: rv,
                    abs_r,
                    samples: r.values.len(),
                    direction: if rv >= 0.0 { "positive" } else { "negative" },
                });
            }
        }
    }
    out.sort_by(|a, b| {
        b.abs_r
            .total_cmp(&a.abs_r)
            .then(a.reference.cmp(&b.reference))
            .then(a.candidate.cmp(&b.candidate))
    });
    out
}

fn row_from_readings(value: &Json) -> BTreeMap<String, f64> {
    let mut row = BTreeMap::new();
    let Some(items) = value.get("readings").and_then(Json::as_array) else {
        return row;
    };
    for item in items {
        let name = item
            .get("name")
            .and_then(Json::as_str)
            .unwrap_or("value");
        let id = item
            .get("pid")
            .or_else(|| item.get("did"))
            .and_then(Json::as_str);
        let label = match id {
            Some(id) => format!("{id} {name}"),
            None => name.to_string(),
        };
        if let Some(v) = item.get("value").and_then(Json::as_f64) {
            if v.is_finite() {
                row.insert(label, v);
            }
        }
    }
    row
}

fn parse_rows(input: &str) -> Result<Vec<BTreeMap<String, f64>>> {
    let mut rows = Vec::new();
    if let Ok(doc) = json::parse(input) {
        // Single JSON document: `{"samples":[...]}`, a single sample
        // object with `readings`, or a single `obd-log` line.
        let samples: Vec<&Json> = if let Some(list) = doc.get("samples").and_then(Json::as_array)
        {
            list.iter().collect()
        } else if doc.get("readings").is_some() {
            vec![&doc]
        } else {
            return Err(Error::Protocol(
                "log JSON has neither 'samples' nor 'readings'".into(),
            ));
        };
        let mut any_readings = false;
        for sample in samples {
            if sample.get("readings").is_some() {
                any_readings = true;
                rows.push(row_from_readings(sample));
            }
        }
        if !any_readings {
            return Err(Error::Protocol("log has no sample readings".into()));
        }
        return Ok(rows);
    }
    // JSON Lines (e.g. `obd-log` output files): one sample per line.
    for (index, line) in input.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value = json::parse(line)
            .map_err(|e| Error::Protocol(format!("log line {}: {e}", index + 1)))?;
        if value.get("readings").is_some() {
            rows.push(row_from_readings(&value));
        }
    }
    if rows.is_empty() {
        return Err(Error::Protocol("log has no sample readings".into()));
    }
    Ok(rows)
}

/// Extract numeric series from a log: JSON Lines where each line has
/// `readings: [...]` (like `obd-log` files), or a single JSON document
/// with a `samples` array (like `obd-live`/`live`/`live-file`/`live-obdx`
/// output). Series labels are `"<pid|did> <name>"` (or the name alone).
/// A series with a missing/null/non-finite value in any sample is dropped
/// so all series stay index-aligned.
pub fn parse_log(input: &str) -> Result<Vec<Series>> {
    let rows = parse_rows(input)?;
    let mut labels: Vec<String> = Vec::new();
    for row in &rows {
        for key in row.keys() {
            if !labels.contains(key) {
                labels.push(key.clone());
            }
        }
    }
    labels.sort();
    let mut out = Vec::new();
    for label in labels {
        let mut values = Vec::with_capacity(rows.len());
        let mut complete = true;
        for row in &rows {
            match row.get(&label) {
                Some(v) if v.is_finite() => values.push(*v),
                _ => {
                    complete = false;
                    break;
                }
            }
        }
        if complete && values.len() >= 2 {
            out.push(Series {
                name: label,
                values,
            });
        }
    }
    Ok(out)
}

/// Parse both logs and rank matching series pairs.
pub fn correlate_logs(
    reference: &str,
    candidate: &str,
    min_abs_r: f64,
) -> Result<Vec<Correlation>> {
    let refs = parse_log(reference)?;
    let cands = parse_log(candidate)?;
    Ok(rank_correlations(&refs, &cands, min_abs_r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pearson_known_values_and_edges() {
        let r = pearson(&[1.0, 2.0, 3.0, 4.0], &[2.0, 4.0, 6.0, 8.0]).unwrap();
        assert!((r - 1.0).abs() < 1e-12, "{r}");
        let r = pearson(&[1.0, 2.0, 3.0, 4.0], &[8.0, 6.0, 4.0, 2.0]).unwrap();
        assert!((r + 1.0).abs() < 1e-12, "{r}");
        let r = pearson(&[1.0, 2.0, 3.0, 4.0, 5.0], &[2.0, 1.0, 4.0, 3.0, 5.0]).unwrap();
        assert!((r - 0.8).abs() < 1e-12, "{r}");
        let r = pearson(&[1.0, -1.0, 1.0, -1.0], &[1.0, 1.0, -1.0, -1.0]).unwrap();
        assert!(r.abs() < 1e-12, "{r}");

        assert!(pearson(&[1.0, 2.0], &[1.0, 2.0, 3.0]).is_none()); // length mismatch
        assert!(pearson(&[1.0], &[2.0]).is_none()); // too short
        assert!(pearson(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0]).is_none()); // zero variance
        assert!(pearson(&[], &[]).is_none());
    }

    #[test]
    fn rank_correlations_filters_sorts_and_skips_invalid() {
        let reference = vec![Series {
            name: "0x0D Vehicle speed".into(),
            values: (1..=10).map(|v| v as f64).collect(),
        }];
        let candidate = vec![
            Series {
                name: "hidden_c".into(),
                values: (1..=10).map(|v| 20.0 - 2.0 * v as f64).collect(),
            },
            Series {
                name: "hidden_b".into(),
                values: (1..=10).map(|v| 2.0 * v as f64).collect(),
            },
            Series {
                name: "noise".into(),
                values: vec![1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0],
            },
            Series {
                name: "constant".into(),
                values: vec![5.0; 10],
            },
            Series {
                name: "short".into(),
                values: vec![1.0, 2.0],
            },
        ];
        let ranked = rank_correlations(&reference, &candidate, 0.8);
        let names: Vec<&str> = ranked.iter().map(|m| m.candidate.as_str()).collect();
        assert_eq!(names, vec!["hidden_b", "hidden_c"]);
        assert_eq!(ranked[0].direction, "positive");
        assert_eq!(ranked[1].direction, "negative");
        assert!((ranked[0].r - 1.0).abs() < 1e-12);
        assert!((ranked[1].r + 1.0).abs() < 1e-12);
        assert_eq!(ranked[0].samples, 10);
        assert_eq!(ranked[0].reference, "0x0D Vehicle speed");

        // Threshold is inclusive at |r| == 1.0 and filters everything else.
        let strict = rank_correlations(&reference, &candidate, 1.0);
        assert_eq!(strict.len(), 2);
        let none = rank_correlations(&reference, &candidate, 2.0);
        assert!(none.is_empty());
        assert!(rank_correlations(&[], &candidate, 0.0).is_empty());
    }

    #[test]
    fn parse_log_handles_obd_log_jsonl_and_samples_docs() {
        let jsonl = concat!(
            r#"{"t_ms":1,"brand":"renault","mode":"sim","readings":[{"pid":"0x0C","name":"Engine speed","value":780,"unit":"rpm","raw":"0C30"},{"pid":"0x42","name":"Control module voltage","value":12.6,"unit":"V"}]}"#,
            "\n",
            r#"{"t_ms":2,"brand":"renault","mode":"sim","readings":[{"pid":"0x0C","name":"Engine speed","value":825,"unit":"rpm"},{"pid":"0x42","name":"Control module voltage","value":null,"unit":"V"}]}"#,
            "\n",
            r#"{"t_ms":3,"brand":"renault","mode":"sim","readings":[{"pid":"0x0C","name":"Engine speed","value":870,"unit":"rpm"},{"pid":"0x42","name":"Control module voltage","value":14.2,"unit":"V"}]}"#,
        );
        let series = parse_log(jsonl).unwrap();
        // Voltage has a null sample → dropped; rpm is complete.
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].name, "0x0C Engine speed");
        assert_eq!(series[0].values, vec![780.0, 825.0, 870.0]);

        // live-style single JSON document with samples[].
        let doc = r#"{"command":"live","samples":[
            {"t_ms":1,"readings":[{"did":"0x2001","name":"rpm","value":10.5,"unit":"rpm","raw_value":42}]},
            {"t_ms":2,"readings":[{"did":"0x2001","name":"rpm","value":11.5,"unit":"rpm","raw_value":46}]}
        ]}"#;
        let series = parse_log(doc).unwrap();
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].name, "0x2001 rpm");
        assert_eq!(series[0].values, vec![10.5, 11.5]);

        assert!(parse_log("not json at all").is_err());
        assert!(parse_log(r#"{"command":"brands"}"#).is_err());
        assert!(parse_log(r#"{"samples":[]}"#).is_err());
    }

    #[test]
    fn correlate_logs_matches_hidden_speed_block() {
        let reference = r#"{"command":"obd-live","samples":[
            {"t_ms":1,"readings":[{"pid":"0x0D","name":"Vehicle speed","value":0,"unit":"km/h"}]},
            {"t_ms":2,"readings":[{"pid":"0x0D","name":"Vehicle speed","value":10,"unit":"km/h"}]},
            {"t_ms":3,"readings":[{"pid":"0x0D","name":"Vehicle speed","value":20,"unit":"km/h"}]},
            {"t_ms":4,"readings":[{"pid":"0x0D","name":"Vehicle speed","value":30,"unit":"km/h"}]},
            {"t_ms":5,"readings":[{"pid":"0x0D","name":"Vehicle speed","value":40,"unit":"km/h"}]}
        ]}"#;
        let candidate = r#"{"command":"live","samples":[
            {"t_ms":1,"readings":[{"did":"0x2005","name":"hidden block","value":0},{"did":"0x2006","name":"noise","value":3}]},
            {"t_ms":2,"readings":[{"did":"0x2005","name":"hidden block","value":10},{"did":"0x2006","name":"noise","value":7}]},
            {"t_ms":3,"readings":[{"did":"0x2005","name":"hidden block","value":20},{"did":"0x2006","name":"noise","value":2}]},
            {"t_ms":4,"readings":[{"did":"0x2005","name":"hidden block","value":30},{"did":"0x2006","name":"noise","value":8}]},
            {"t_ms":5,"readings":[{"did":"0x2005","name":"hidden block","value":40},{"did":"0x2006","name":"noise","value":4}]}
        ]}"#;
        let matches = correlate_logs(reference, candidate, 0.9).unwrap();
        assert_eq!(matches.len(), 1, "{matches:?}");
        assert_eq!(matches[0].reference, "0x0D Vehicle speed");
        assert_eq!(matches[0].candidate, "0x2005 hidden block");
        assert!((matches[0].r - 1.0).abs() < 1e-12);
        assert_eq!(matches[0].samples, 5);
    }
}
