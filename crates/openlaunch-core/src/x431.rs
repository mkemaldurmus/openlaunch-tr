//! LAUNCH `.x431` / `.dzx` diagnostic log reader (std-only).
//!
//! Port of the MIT-licensed `ucukertz/x431-to-csv` reader logic
//! (Copyright (c) 2025 ucukertz, MIT — see LICENSE): binary log header
//! offsets (0x0c offset table, 0x11c record block pointer, 0x134 column
//! count, 0x138 column-header index entries), length-prefixed point-value
//! strings and 4-byte cell index records.

use crate::transport::{Error, Result};

/// Parsed LAUNCH `.x431` / `.dzx` diagnostic log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct X431Log {
    /// Number of measured columns (byte at 0x134 / 4).
    pub column_count: usize,
    /// CSV header, `columns[0] == "Num"`, then `"n. name (unit)"`.
    pub columns: Vec<String>,
    /// Length-prefixed point-value table (indices are `index - 9`).
    pub point_values: Vec<String>,
    /// Rows: row number first, then one value per column.
    pub rows: Vec<Vec<String>>,
}

impl X431Log {
    /// Render as RFC-4180-style CSV (comma separated, `\n` line ends,
    /// fields with comma/quote/newline quoted and quotes doubled).
    pub fn to_csv(&self) -> String {
        let mut out = String::new();
        push_csv_row(&mut out, &self.columns);
        for row in &self.rows {
            push_csv_row(&mut out, row);
        }
        out
    }
}

fn csv_field(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        let mut quoted = String::with_capacity(field.len() + 2);
        quoted.push('"');
        for ch in field.chars() {
            if ch == '"' {
                quoted.push('"');
            }
            quoted.push(ch);
        }
        quoted.push('"');
        quoted
    } else {
        field.to_string()
    }
}

fn push_csv_row(out: &mut String, fields: &[String]) {
    for (i, field) in fields.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&csv_field(field));
    }
    out.push('\n');
}

fn read_u16(data: &[u8], off: usize, what: &str) -> Result<usize> {
    let end = off
        .checked_add(2)
        .ok_or_else(|| Error::Protocol(format!("x431: offset overflow reading {what}")))?;
    if end > data.len() {
        return Err(Error::Protocol(format!(
            "x431: truncated {what} at 0x{off:x} (file is {} bytes)",
            data.len()
        )));
    }
    Ok(u16::from_le_bytes([data[off], data[off + 1]]) as usize)
}

fn read_u32(data: &[u8], off: usize, what: &str) -> Result<usize> {
    let end = off
        .checked_add(4)
        .ok_or_else(|| Error::Protocol(format!("x431: offset overflow reading {what}")))?;
    if end > data.len() {
        return Err(Error::Protocol(format!(
            "x431: truncated {what} at 0x{off:x} (file is {} bytes)",
            data.len()
        )));
    }
    Ok(u32::from_le_bytes([
        data[off],
        data[off + 1],
        data[off + 2],
        data[off + 3],
    ]) as usize)
}

fn point_value(point_values: &[String], index: usize) -> Option<&str> {
    index
        .checked_sub(9)
        .and_then(|i| point_values.get(i))
        .map(String::as_str)
}

/// Parse a LAUNCH `.x431` / `.dzx` binary log from memory.
///
/// Layout (little-endian, offsets follow `ucukertz/x431-to-csv`):
/// - `0x0c`: u32 offset relative to `0x10` to the header/point table.
/// - 8 header records (`u16` total length each, at least 2 bytes).
/// - Point-value strings until EOF: `u16 len`, then `len-2` payload bytes
///   of which the last byte is dropped (`len-3` value bytes).
/// - `0x134`: u8 column count × 4.
/// - `0x138`: two passes of `column_count` 4-byte entries; low u16 is a
///   point-value index (0 = none, otherwise `index - 9`).
/// - `0x11c`: u16 pointer; `ptr + 8` holds an 8-byte block header whose
///   first u32 is `records_count`; cells follow as 4-byte entries (low u16
///   index into point values), rows = `(records_count / 4) / column_count`.
///
/// Unlike the upstream tool, malformed/truncated input returns an error
/// instead of panicking or looping on short reads.
pub fn parse_x431(data: &[u8]) -> Result<X431Log> {
    if data.len() <= 0x134 {
        return Err(Error::Protocol(format!(
            "x431: file too small ({} bytes, need > 0x134)",
            data.len()
        )));
    }
    let column_count = data[0x134] as usize / 4;
    if column_count == 0 {
        return Err(Error::Protocol(
            "x431: column count is zero (byte at 0x134 < 4)".into(),
        ));
    }

    // 0x0c -> offset from 0x10 to the 8 header records.
    let skip = read_u32(data, 0x0c, "header offset")?;
    let mut pos = 0x10usize
        .checked_add(skip)
        .filter(|p| *p <= data.len())
        .ok_or_else(|| Error::Protocol(format!("x431: header offset {skip} is out of range")))?;
    for i in 0..8 {
        let len = read_u16(data, pos, "header record length")?;
        if len < 2 {
            return Err(Error::Protocol(format!(
                "x431: header record {i} at 0x{pos:x} has invalid length {len}"
            )));
        }
        pos = pos
            .checked_add(len)
            .filter(|p| *p <= data.len())
            .ok_or_else(|| Error::Protocol(format!("x431: header record {i} overruns file")))?;
    }

    // Point values run from after the 8 header records to EOF.
    let mut point_values: Vec<String> = Vec::new();
    while pos < data.len() {
        let len = read_u16(data, pos, "point-value length")?;
        if len < 3 {
            return Err(Error::Protocol(format!(
                "x431: point value at 0x{pos:x} has invalid length {len}"
            )));
        }
        let next = pos
            .checked_add(len)
            .filter(|p| *p <= data.len())
            .ok_or_else(|| Error::Protocol(format!("x431: truncated point value at 0x{pos:x}")))?;
        let value = &data[pos + 2..pos + len - 1];
        point_values.push(String::from_utf8_lossy(value).into_owned());
        pos = next;
    }

    // Column header table: two passes of 4-byte entries at 0x138.
    let table_off = 0x138usize;
    let table_len = column_count
        .checked_mul(8)
        .and_then(|n| table_off.checked_add(n))
        .filter(|end| *end <= data.len())
        .ok_or_else(|| {
            Error::Protocol(format!(
                "x431: truncated column header table (need {column_count} columns)"
            ))
        })?;
    let _ = table_len;
    let mut columns = vec![String::new(); column_count + 1];
    columns[0] = "Num".to_string();
    for i in 0..column_count {
        let index = read_u16(data, table_off + i * 4, "column name index")?;
        if index != 0 {
            if let Some(name) = point_value(&point_values, index) {
                columns[i + 1] = format!("{}. {}", i + 1, name);
            }
        }
    }
    for i in 0..column_count {
        let index = read_u16(
            data,
            table_off + column_count * 4 + i * 4,
            "column unit index",
        )?;
        if index != 0 {
            if let Some(name) = point_value(&point_values, index) {
                columns[i + 1] = format!("{} ({})", columns[i + 1], name);
            }
        }
    }

    // Record block pointer at 0x11c; ptr + 8 = 8-byte block header, then cells.
    let ptr = read_u16(data, 0x11c, "record block pointer")?;
    let block = ptr
        .checked_add(8)
        .ok_or_else(|| Error::Protocol("x431: record block pointer overflow".into()))?;
    let records_count = read_u32(data, block, "record count")?;
    let cells_off = block
        .checked_add(8)
        .ok_or_else(|| Error::Protocol("x431: record block offset overflow".into()))?;
    let total_rows = (records_count / 4) / column_count;
    let cells_bytes = total_rows
        .checked_mul(column_count)
        .and_then(|cells| cells.checked_mul(4))
        .ok_or_else(|| Error::Protocol("x431: record table size overflow".into()))?;
    let cells_end = cells_off
        .checked_add(cells_bytes)
        .filter(|end| *end <= data.len())
        .ok_or_else(|| {
            Error::Protocol(format!(
                "x431: truncated cell table (need {cells_bytes} bytes at 0x{cells_off:x})"
            ))
        })?;
    let _ = cells_end;
    let mut rows: Vec<Vec<String>> = Vec::with_capacity(total_rows);
    for r in 0..total_rows {
        let mut row: Vec<String> = Vec::with_capacity(column_count + 1);
        row.push((r + 1).to_string());
        for c in 0..column_count {
            let off = cells_off + (r * column_count + c) * 4;
            let index = read_u16(data, off, "cell index")?;
            let value = point_value(&point_values, index).unwrap_or("0");
            row.push(value.to_string());
        }
        rows.push(row);
    }

    Ok(X431Log {
        column_count,
        columns,
        point_values,
        rows,
    })
}

/// Read and parse a `.x431` / `.dzx` file from disk.
pub fn read_x431_file(path: &str) -> Result<X431Log> {
    let data = std::fs::read(path).map_err(|e| Error::Io(format!("read {path}: {e}")))?;
    parse_x431(&data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_u16(buf: &mut [u8], off: usize, v: u16) {
        buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }

    fn put_u32(buf: &mut [u8], off: usize, v: u32) {
        buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn fixture() -> Vec<u8> {
        let point_values = [
            "Engine Speed",
            "Coolant Temp",
            "Engine RPM",
            "Coolant °C",
            "780",
            "90",
            "1450",
            "92",
        ];
        let mut buf = vec![0u8; 0x310];
        // Offset table at 0x0c points (relative to 0x10) to the 8-header
        // block at 0x300; point values follow at 0x310.
        put_u32(&mut buf, 0x0c, 0x2f0);
        // 0x11c: u16 pointer whose +8 target is the record block at 0x208.
        put_u16(&mut buf, 0x11c, 0x200);
        // 0x134: column count * 4.
        buf[0x134] = 8;
        // 0x138: two passes of 4-byte entries (u16 point-value index).
        for (i, idx) in [9u16, 10, 11, 12].iter().enumerate() {
            put_u16(&mut buf, 0x138 + i * 4, *idx);
        }
        // 0x208: record count (bytes / 4) + ignored 4 bytes.
        put_u32(&mut buf, 0x208, 16);
        // 0x210: cells (u16 point-value index + 2 pad bytes).
        for (i, idx) in [13u16, 14, 15, 16].iter().enumerate() {
            put_u16(&mut buf, 0x210 + i * 4, *idx);
        }
        // Eight u16-prefixed header records of length 2 (no payload).
        for i in 0..8 {
            put_u16(&mut buf, 0x310 - 16 + i * 2, 2);
        }
        // Length-prefixed point values: len includes the 2-byte length
        // prefix; the last payload byte is dropped by the format.
        let mut pos = 0x310usize;
        buf.resize(
            pos + point_values.iter().map(|pv| pv.len() + 3).sum::<usize>(),
            0,
        );
        for pv in point_values {
            let len = pv.len() + 3;
            put_u16(&mut buf, pos, len as u16);
            buf[pos + 2..pos + 2 + pv.len()].copy_from_slice(pv.as_bytes());
            buf[pos + 2 + pv.len()] = 0;
            pos += len;
        }
        buf.truncate(pos);
        buf
    }

    #[test]
    fn parses_fixture_log_and_builds_csv() {
        let log = parse_x431(&fixture()).unwrap();
        assert_eq!(log.column_count, 2);
        assert_eq!(
            log.columns,
            vec![
                "Num".to_string(),
                "1. Engine Speed (Engine RPM)".to_string(),
                "2. Coolant Temp (Coolant °C)".to_string()
            ]
        );
        assert_eq!(log.point_values.len(), 8);
        assert_eq!(
            log.rows,
            vec![
                vec!["1".to_string(), "780".to_string(), "90".to_string()],
                vec!["2".to_string(), "1450".to_string(), "92".to_string()],
            ]
        );
        let csv = log.to_csv();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines[0],
            "Num,1. Engine Speed (Engine RPM),2. Coolant Temp (Coolant °C)"
        );
        assert_eq!(lines[1], "1,780,90");
        assert_eq!(lines[2], "2,1450,92");
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn csv_quotes_commas_quotes_and_newlines() {
        let log = X431Log {
            column_count: 2,
            columns: vec!["Num".into(), "1. A, B \"quoted\"".into(), "2. Line".into()],
            point_values: Vec::new(),
            rows: vec![vec!["1".into(), "x,1".into(), "a\"b".into()]],
        };
        let csv = log.to_csv();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "Num,\"1. A, B \"\"quoted\"\"\",2. Line");
        assert_eq!(lines[1], "1,\"x,1\",\"a\"\"b\"");
    }

    #[test]
    fn parse_errors_on_corrupt_or_truncated_inputs() {
        assert!(parse_x431(&[]).is_err());
        assert!(parse_x431(&[0u8; 0x100]).is_err());
        let mut short = fixture();
        short.truncate(0x120);
        assert!(parse_x431(&short).is_err());

        let mut zero_cols = fixture();
        zero_cols[0x134] = 0;
        let err = parse_x431(&zero_cols).unwrap_err().to_string();
        assert!(err.contains("column"), "{err}");

        let mut bad_offset = fixture();
        put_u32(&mut bad_offset, 0x0c, u32::MAX);
        assert!(parse_x431(&bad_offset).is_err());

        let mut bad_record_ptr = fixture();
        put_u16(&mut bad_record_ptr, 0x11c, 0xfff0);
        assert!(parse_x431(&bad_record_ptr).is_err());

        let mut bad_point_len = fixture();
        put_u16(&mut bad_point_len, 0x310, 1);
        assert!(parse_x431(&bad_point_len).is_err());

        let mut truncated_point = fixture();
        truncated_point.truncate(truncated_point.len() - 1);
        assert!(parse_x431(&truncated_point).is_err());

        // Out-of-range or below-base cell indices become "0" like upstream.
        let mut zero_cell = fixture();
        put_u16(&mut zero_cell, 0x210, 0);
        put_u16(&mut zero_cell, 0x214, 5);
        let log = parse_x431(&zero_cell).unwrap();
        assert_eq!(log.rows[0][1], "0");
        assert_eq!(log.rows[0][2], "0");
        assert_eq!(log.rows[1][1], "1450");
    }

    #[test]
    fn read_x431_file_reads_bytes_and_reports_missing_file() {
        let path = std::env::temp_dir().join(format!(
            "openlaunch-x431-fixture-{}.x431",
            std::process::id()
        ));
        std::fs::write(&path, fixture()).unwrap();
        let p = path.to_string_lossy().to_string();
        let log = read_x431_file(&p).unwrap();
        assert_eq!(log, parse_x431(&fixture()).unwrap());
        let _ = std::fs::remove_file(&path);
        assert!(read_x431_file("/tmp/openlaunch-does-not-exist.x431").is_err());
    }
}
