//! Torque-style OBD-II equation evaluator.
//!
//! Torque (and similar OBD-II apps) let a PID definition carry a small
//! arithmetic expression over the response bytes `A`, `B`, `C`, `D`, e.g.
//! `(A*256+B)/4` for engine RPM or `((A*256)+B)*0.1` for mass air flow.
//! This module parses and evaluates that expression language with no
//! external crates.
//!
//! # Language
//!
//! - **Variables**: single letters `A`, `B`, `C`, `D` (case-insensitive),
//!   bound to response bytes 0..=3. Missing bytes default to `0`. Any other
//!   identifier (for example `E` or `foo`) is an error.
//! - **Literals**: decimal floats (`1`, `1.5`, `.5`, `1e-5`) and hexadecimal
//!   integers (`0x0F`, `0Xff`).
//! - **Unary operators**: `-`, `+`, `~` (bitwise NOT on `i64`).
//! - **Binary operators** (low to high precedence):
//!   `|`, `^`, `&`, `<<` `>>`, `+` `-`, `*` `/` `%`.
//! - **Parentheses** group sub-expressions.
//!
//! Arithmetic is evaluated in `f64`. Bitwise operators and shifts convert
//! their operands to `i64` with `as i64`; shift counts are clamped to
//! `0..=63`. `%` is Rust's `f64` remainder. Division or modulo by zero is
//! an error, as are empty input, unknown characters, unmatched parentheses,
//! missing operands, trailing tokens, inputs longer than 500 characters
//! and nesting deeper than 32 levels.

use crate::transport::{Error, Result};
use std::path::{Path, PathBuf};

/// Maximum accepted source length, in characters.
const MAX_INPUT_LEN: usize = 500;
/// Maximum accepted nesting depth (parentheses and chained unary operators).
const MAX_DEPTH: usize = 32;

/// A parsed OBD-II equation, ready to evaluate against response bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Equation {
    source: String,
    root: Node,
}

impl Equation {
    /// Parse an expression string.
    ///
    /// Returns [`Error::Protocol`] with a descriptive message on syntax or
    /// limit errors.
    pub fn parse(expr: &str) -> Result<Self> {
        if expr.chars().count() > MAX_INPUT_LEN {
            return Err(Error::Protocol(format!(
                "equation exceeds maximum length of {MAX_INPUT_LEN} characters"
            )));
        }
        let trimmed = expr.trim();
        if trimmed.is_empty() {
            return Err(Error::Protocol("equation is empty".to_string()));
        }
        let root = parse_expression(trimmed)?;
        Ok(Equation { source: trimmed.to_string(), root })
    }

    /// Evaluate with OBD response bytes.
    ///
    /// `A = bytes[0]`, `B = bytes[1]`, `C = bytes[2]`, `D = bytes[3]`;
    /// missing bytes default to `0`.
    pub fn eval(&self, bytes: &[u8]) -> Result<f64> {
        let byte = |i: usize| bytes.get(i).copied().unwrap_or(0) as f64;
        self.eval_vars(byte(0), byte(1), byte(2), byte(3))
    }

    /// Evaluate with explicit variable values.
    pub fn eval_vars(&self, a: f64, b: f64, c: f64, d: f64) -> Result<f64> {
        eval_node(&self.root, [a, b, c, d])
    }

    /// Original source text (trimmed of surrounding whitespace).
    pub fn source(&self) -> &str {
        &self.source
    }
}

/// Convenience: parse and evaluate an equation in one call.
pub fn evaluate(expr: &str, bytes: &[u8]) -> Result<f64> {
    Equation::parse(expr)?.eval(bytes)
}

/// One Torque / Caruspex PID CSV row.
#[derive(Clone, Debug, PartialEq)]
pub struct TorquePid {
    pub name: String,
    pub short_name: String,
    pub mode_and_pid: String,
    pub equation: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub units: String,
    pub header: String,
}

impl TorquePid {
    /// Whether the equation is an expression accepted by [`Equation::parse`]
    /// (simple `A/B/C/D` formulas; vendor helpers such as `INT16(A:B)` are
    /// preserved verbatim in `equation` and report `false` here).
    pub fn eval_ok(&self) -> bool {
        Equation::parse(&self.equation).is_ok()
    }

    /// Evaluate this row's equation with up to four response bytes.
    pub fn eval_bytes(&self, bytes: &[u8]) -> Result<f64> {
        Equation::parse(&self.equation)?.eval(bytes)
    }

    pub fn to_json(&self) -> crate::json::Json {
        use crate::json::Json;
        Json::Object(vec![
            ("name".to_string(), Json::String(self.name.clone())),
            (
                "short_name".to_string(),
                Json::String(self.short_name.clone()),
            ),
            (
                "mode_and_pid".to_string(),
                Json::String(self.mode_and_pid.clone()),
            ),
            ("equation".to_string(), Json::String(self.equation.clone())),
            (
                "min".to_string(),
                self.min.map(Json::Number).unwrap_or(Json::Null),
            ),
            (
                "max".to_string(),
                self.max.map(Json::Number).unwrap_or(Json::Null),
            ),
            ("units".to_string(), Json::String(self.units.clone())),
            ("header".to_string(), Json::String(self.header.clone())),
            ("eval_ok".to_string(), Json::Bool(self.eval_ok())),
        ])
    }
}

/// Split one CSV line with quote handling (`"a,b"`, `""` escapes).
pub fn split_csv_line(line: &str) -> Result<Vec<String>> {
    let mut fields: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if in_quotes {
        return Err(Error::Protocol("csv: unterminated quoted field".into()));
    }
    fields.push(cur.trim().to_string());
    Ok(fields)
}

fn csv_header_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Parse a Torque-style (or Caruspex-commented) PID CSV.
///
/// Supports the standard `Name,ShortName,ModeAndPID,Equation,Min Value,Max
/// Value,Units,Header` header (extra columns such as `Response`, `Name DE`
/// ignored; `Min Value`/`Max Value` parsed as optional floats), quoted header
/// names and fields, `#`/`~` comment lines, blank lines and CRLF/LF. Rows
/// missing a name, ModeAndPID or Equation are skipped. A header-less file is
/// tolerated using the standard 8-column order. An unterminated quoted field
/// returns `Error::Protocol`.
pub fn parse_torque_pid_csv(input: &str) -> Result<Vec<TorquePid>> {
    let mut rows: Vec<TorquePid> = Vec::new();
    let mut header: Option<Vec<String>> = None;
    for raw in input.lines() {
        let line = raw.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('~') {
            continue;
        }
        let fields = split_csv_line(line)?;
        if header.is_none() {
            let keys: Vec<String> = fields.iter().map(|f| csv_header_key(f)).collect();
            if keys.iter().any(|k| k == "name")
                && keys.iter().any(|k| k == "modeandpid")
                && keys.iter().any(|k| k == "equation")
            {
                header = Some(keys);
                continue;
            }
        }
        let (idx_name, idx_short, idx_pid, idx_eq, idx_min, idx_max, idx_units, idx_header) =
            if let Some(keys) = &header {
                let find = |needle: &str| keys.iter().position(|k| k == needle);
                (
                    find("name"),
                    find("shortname"),
                    find("modeandpid"),
                    find("equation"),
                    find("minvalue"),
                    find("maxvalue"),
                    find("units"),
                    find("header"),
                )
            } else {
                (
                    Some(0),
                    Some(1),
                    Some(2),
                    Some(3),
                    Some(4),
                    Some(5),
                    Some(6),
                    Some(7),
                )
            };
        let get = |idx: Option<usize>| -> &str {
            idx.and_then(|i| fields.get(i))
                .map(String::as_str)
                .unwrap_or("")
        };
        let name = get(idx_name).to_string();
        let mode_and_pid = get(idx_pid).to_string();
        let equation = get(idx_eq).to_string();
        if name.is_empty() || mode_and_pid.is_empty() || equation.is_empty() {
            continue;
        }
        let parse_opt = |idx: Option<usize>| -> Option<f64> {
            let text = get(idx);
            if text.is_empty() {
                None
            } else {
                text.parse::<f64>().ok()
            }
        };
        rows.push(TorquePid {
            name,
            short_name: get(idx_short).to_string(),
            mode_and_pid,
            equation,
            min: parse_opt(idx_min),
            max: parse_opt(idx_max),
            units: get(idx_units).to_string(),
            header: get(idx_header).to_string(),
        });
    }
    Ok(rows)
}

/// Result of scanning a directory tree of PID CSV files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TorquePidDirScan {
    pub root: String,
    pub files: usize,
    pub parsed_files: usize,
    pub skipped_files: usize,
    pub total_rows: usize,
    /// `(relative_path, rows)` sorted by relative path.
    pub entries: Vec<(String, Vec<TorquePid>)>,
}

fn collect_pid_csv_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            collect_pid_csv_files(&path, out)?;
        } else if meta.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
        {
            out.push(path);
        }
    }
    Ok(())
}

/// Recursively parse every `*.csv` file under `dir` (sorted). Malformed
/// files are counted in `skipped_files` and skipped; a missing/non-directory
/// path returns `Error::Io`.
pub fn scan_torque_pid_dir(dir: &str) -> Result<TorquePidDirScan> {
    let root = Path::new(dir);
    let mut files = Vec::new();
    collect_pid_csv_files(root, &mut files)?;
    files.sort();
    let mut scan = TorquePidDirScan {
        root: dir.to_string(),
        files: files.len(),
        ..TorquePidDirScan::default()
    };
    for path in files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let Ok(text) = std::fs::read_to_string(&path) else {
            scan.skipped_files += 1;
            continue;
        };
        match parse_torque_pid_csv(&text) {
            Ok(rows) => {
                scan.parsed_files += 1;
                scan.total_rows += rows.len();
                scan.entries.push((rel, rows));
            }
            Err(_) => scan.skipped_files += 1,
        }
    }
    Ok(scan)
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Number(f64),
    Var(Var),
    Unary(UnaryOp, Box<Node>),
    Binary(BinaryOp, Box<Node>, Box<Node>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Var {
    A,
    B,
    C,
    D,
}

impl Var {
    fn index(self) -> usize {
        match self {
            Var::A => 0,
            Var::B => 1,
            Var::C => 2,
            Var::D => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnaryOp {
    Plus,
    Neg,
    BitNot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BinaryOp {
    BitOr,
    BitXor,
    BitAnd,
    Shl,
    Shr,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

fn parse_expression(src: &str) -> Result<Node> {
    let mut parser = Parser::new(src);
    parser.skip_ws();
    if parser.peek().is_none() {
        return Err(parser.error("empty expression"));
    }
    let node = parser.parse_expr()?;
    parser.skip_ws();
    if let Some(byte) = parser.peek() {
        return Err(parser.error(format!(
            "unexpected trailing token starting with {:?}",
            byte as char
        )));
    }
    Ok(node)
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Parser { src, bytes: src.as_bytes(), pos: 0, depth: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.pos += 1;
        }
    }

    fn error(&self, msg: impl AsRef<str>) -> Error {
        Error::Protocol(format!(
            "equation {:?} at position {}: {}",
            self.src,
            self.pos,
            msg.as_ref()
        ))
    }

    fn parse_expr(&mut self) -> Result<Node> {
        self.parse_bit_or()
    }

    fn parse_bit_or(&mut self) -> Result<Node> {
        let mut lhs = self.parse_bit_xor()?;
        loop {
            self.skip_ws();
            if self.peek() != Some(b'|') {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_bit_xor()?;
            lhs = Node::Binary(BinaryOp::BitOr, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_bit_xor(&mut self) -> Result<Node> {
        let mut lhs = self.parse_bit_and()?;
        loop {
            self.skip_ws();
            if self.peek() != Some(b'^') {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_bit_and()?;
            lhs = Node::Binary(BinaryOp::BitXor, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_bit_and(&mut self) -> Result<Node> {
        let mut lhs = self.parse_shift()?;
        loop {
            self.skip_ws();
            if self.peek() != Some(b'&') {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_shift()?;
            lhs = Node::Binary(BinaryOp::BitAnd, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_shift(&mut self) -> Result<Node> {
        let mut lhs = self.parse_additive()?;
        loop {
            self.skip_ws();
            let op = match (self.peek(), self.peek_at(1)) {
                (Some(b'<'), Some(b'<')) => BinaryOp::Shl,
                (Some(b'>'), Some(b'>')) => BinaryOp::Shr,
                _ => break,
            };
            self.pos += 2;
            let rhs = self.parse_additive()?;
            lhs = Node::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_additive(&mut self) -> Result<Node> {
        let mut lhs = self.parse_multiplicative()?;
        loop {
            self.skip_ws();
            let op = match self.peek() {
                Some(b'+') => BinaryOp::Add,
                Some(b'-') => BinaryOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_multiplicative()?;
            lhs = Node::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_multiplicative(&mut self) -> Result<Node> {
        let mut lhs = self.parse_unary()?;
        loop {
            self.skip_ws();
            let op = match self.peek() {
                Some(b'*') => BinaryOp::Mul,
                Some(b'/') => BinaryOp::Div,
                Some(b'%') => BinaryOp::Rem,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_unary()?;
            lhs = Node::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Node> {
        self.skip_ws();
        let op = match self.peek() {
            Some(b'+') => Some(UnaryOp::Plus),
            Some(b'-') => Some(UnaryOp::Neg),
            Some(b'~') => Some(UnaryOp::BitNot),
            _ => None,
        };
        if let Some(op) = op {
            self.pos += 1;
            self.depth += 1;
            if self.depth > MAX_DEPTH {
                return Err(self.error(format!(
                    "nesting exceeds maximum depth of {MAX_DEPTH}"
                )));
            }
            let parsed = self.parse_unary();
            self.depth -= 1;
            let operand = parsed?;
            return Ok(Node::Unary(op, Box::new(operand)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Node> {
        self.skip_ws();
        let byte = match self.peek() {
            Some(byte) => byte,
            None => return Err(self.error("expected operand, found end of expression")),
        };
        match byte {
            b'(' => {
                self.pos += 1;
                self.depth += 1;
                if self.depth > MAX_DEPTH {
                    return Err(self.error(format!(
                        "nesting exceeds maximum depth of {MAX_DEPTH}"
                    )));
                }
                let parsed = self.parse_expr();
                self.depth -= 1;
                let node = parsed?;
                self.skip_ws();
                match self.peek() {
                    Some(b')') => {
                        self.pos += 1;
                        Ok(node)
                    }
                    Some(byte) => Err(self.error(format!(
                        "expected ')' to close '(', found {:?}",
                        byte as char
                    ))),
                    None => Err(self.error("unmatched '(' (missing ')')")),
                }
            }
            b'0'..=b'9' => self.parse_number().map(Node::Number),
            b'.' if matches!(self.peek_at(1), Some(b'0'..=b'9')) => {
                self.parse_number().map(Node::Number)
            }
            b'A'..=b'D' | b'a'..=b'd' => {
                self.pos += 1;
                let var = match byte.to_ascii_uppercase() {
                    b'A' => Var::A,
                    b'B' => Var::B,
                    b'C' => Var::C,
                    _ => Var::D,
                };
                Ok(Node::Var(var))
            }
            b'A'..=b'Z' | b'a'..=b'z' => Err(self.error(format!(
                "unknown variable {:?} (expected A, B, C, or D)",
                byte as char
            ))),
            _ => Err(self.error(format!("unexpected character {:?}", byte as char))),
        }
    }

    fn parse_number(&mut self) -> Result<f64> {
        if self.peek() == Some(b'0') && matches!(self.peek_at(1), Some(b'x' | b'X')) {
            self.pos += 2;
            let digits_start = self.pos;
            while matches!(self.peek(), Some(b) if b.is_ascii_hexdigit()) {
                self.pos += 1;
            }
            if self.pos == digits_start {
                return Err(self.error("hexadecimal literal requires at least one digit"));
            }
            let text = &self.src[digits_start..self.pos];
            let value = u64::from_str_radix(text, 16)
                .map_err(|_| self.error(format!("invalid hexadecimal literal 0x{text}")))?;
            return Ok(value as f64);
        }

        let start = self.pos;
        let mut saw_digit = false;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
            saw_digit = true;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
                saw_digit = true;
            }
        }
        if !saw_digit {
            return Err(self.error("invalid number literal"));
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == exp_start {
                return Err(self.error("exponent requires at least one digit"));
            }
        }
        let text = &self.src[start..self.pos];
        text.parse::<f64>()
            .map_err(|_| self.error(format!("invalid number literal {text:?}")))
    }
}

fn eval_node(node: &Node, vars: [f64; 4]) -> Result<f64> {
    match node {
        Node::Number(value) => Ok(*value),
        Node::Var(var) => Ok(vars[var.index()]),
        Node::Unary(op, operand) => {
            let value = eval_node(operand, vars)?;
            Ok(match op {
                UnaryOp::Plus => value,
                UnaryOp::Neg => -value,
                UnaryOp::BitNot => (!(value as i64)) as f64,
            })
        }
        Node::Binary(op, lhs, rhs) => {
            let left = eval_node(lhs, vars)?;
            let right = eval_node(rhs, vars)?;
            match op {
                BinaryOp::Add => Ok(left + right),
                BinaryOp::Sub => Ok(left - right),
                BinaryOp::Mul => Ok(left * right),
                BinaryOp::Div => {
                    if right == 0.0 {
                        Err(Error::Protocol("equation division by zero".to_string()))
                    } else {
                        Ok(left / right)
                    }
                }
                BinaryOp::Rem => {
                    if right == 0.0 {
                        Err(Error::Protocol("equation modulo by zero".to_string()))
                    } else {
                        Ok(left % right)
                    }
                }
                BinaryOp::BitOr => Ok(((left as i64) | (right as i64)) as f64),
                BinaryOp::BitXor => Ok(((left as i64) ^ (right as i64)) as f64),
                BinaryOp::BitAnd => Ok(((left as i64) & (right as i64)) as f64),
                BinaryOp::Shl => {
                    let count = (right as i64).clamp(0, 63) as u32;
                    Ok(((left as i64) << count) as f64)
                }
                BinaryOp::Shr => {
                    let count = (right as i64).clamp(0, 63) as u32;
                    Ok(((left as i64) >> count) as f64)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(expr: &str, bytes: &[u8]) -> f64 {
        evaluate(expr, bytes).unwrap()
    }

    fn assert_close(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-9, "got {got}, want {want}");
    }

    fn assert_protocol_err(result: Result<f64>) {
        match result {
            Err(Error::Protocol(_)) => {}
            other => panic!("expected Error::Protocol, got {other:?}"),
        }
    }

    #[test]
    fn rpm_formula() {
        assert_eq!(eval("(A*256+B)/4", &[0x0C, 0x30]), 780.0);
    }

    #[test]
    fn temperature_offset() {
        assert_eq!(eval("A-40", &[0x50]), 40.0);
    }

    #[test]
    fn maf_scaling() {
        let got = eval("((A*256)+B)*0.1", &[0x01, 0x00]);
        assert_close(got, 25.6);
    }

    #[test]
    fn hex_and_precedence() {
        let bytes = [0x2A];
        // `+` binds tighter than `&`: 0x0F + 1 == 16, 0x2A & 16 == 0.
        assert_eq!(eval("A & 0x0F + 1", &bytes), 0.0);
        assert_eq!(eval("A & (0x0F + 1)", &bytes), 0.0);
        assert_eq!(eval("(A & 0x0F) + 1", &bytes), 11.0);
        // With bit 4 set in A, `A & 16` yields 16 rather than 11.
        assert_eq!(eval("A & 0x0F + 1", &[0x1A]), 16.0);
        assert_eq!(eval("(A & 0x0F) + 1", &[0x1A]), 11.0);
        // `&` binds tighter than `|`: (0x2A & 0x0F) | 0x10 == 26.
        assert_eq!(eval("A & 0x0F | 0x10", &bytes), 26.0);
        assert_eq!(eval("A & (0x0F | 0x10)", &bytes), 10.0);
        assert_eq!(eval("0x0f + 0X10", &[]), 31.0);
        assert_eq!(eval("0x0f & 0Xff", &[]), 15.0);
    }

    #[test]
    fn bitwise_operators_and_not() {
        assert_eq!(eval("~A & 0xFF", &[0x0F]), 240.0);
        assert_eq!(eval("~0", &[]), -1.0);
        assert_eq!(eval("A | B", &[0x0F, 0xF0]), 255.0);
        assert_eq!(eval("A ^ B", &[0x0F, 0x03]), 12.0);
        assert_eq!(eval("A & B", &[0x0F, 0x03]), 3.0);
        assert_eq!(eval("~(~A)", &[7]), 7.0);
    }

    #[test]
    fn shifts_clamp_and_arithmetic() {
        assert_eq!(eval("A << 2", &[3]), 12.0);
        assert_eq!(eval("A >> 1", &[8]), 4.0);
        assert_eq!(eval("A >> 1", &[1]), 0.0);
        assert_eq!(eval("8 >> 100", &[]), 0.0);
        assert_eq!(eval("A << 100", &[1]), (i64::MIN as f64));
        assert_eq!(eval("A << -1", &[3]), 3.0);
        assert_eq!(eval("A >> -5", &[8]), 8.0);
        assert_eq!(eval("-8 >> 1", &[]), -4.0);
    }

    #[test]
    fn unary_operators() {
        assert_eq!(eval("-(A-B)", &[1, 4]), 3.0);
        assert_eq!(eval("-A", &[1]), -1.0);
        assert_eq!(eval("+A", &[5]), 5.0);
        assert_eq!(eval("A - -B", &[1, 2]), 3.0);
        assert_eq!(eval("--A", &[1]), 1.0);
        assert_eq!(eval("+-A", &[2]), -2.0);
    }

    #[test]
    fn missing_bytes_default_to_zero() {
        assert_eq!(evaluate("B", &[]).unwrap(), 0.0);
        assert_eq!(evaluate("D", &[1, 2]).unwrap(), 0.0);
        assert_eq!(evaluate("A+B+C+D", &[1, 2]).unwrap(), 3.0);
        assert_eq!(evaluate("A+B+C+D", &[1, 2, 3, 4, 5]).unwrap(), 10.0);
    }

    #[test]
    fn variables_are_case_insensitive() {
        assert_eq!(eval("a+b", &[2, 3]), 5.0);
        assert_eq!(eval("a*256+b", &[0x0C, 0x30]), 3120.0);
        assert_eq!(eval("d-c", &[0, 0, 3, 10]), 7.0);
    }

    #[test]
    fn numeric_literals() {
        assert_eq!(eval(".5", &[]), 0.5);
        assert_eq!(eval("1.5", &[]), 1.5);
        assert_eq!(eval("1.", &[]), 1.0);
        assert_eq!(eval("2.5e2", &[]), 250.0);
        assert_eq!(eval("0.25 + .25", &[]), 0.5);
        assert_eq!(eval("1e-5", &[]), 1e-5);
        assert_eq!(eval("1E+2", &[]), 100.0);
    }

    #[test]
    fn precedence_and_associativity() {
        assert_eq!(eval("2 + 3 * 4", &[]), 14.0);
        assert_eq!(eval("(2 + 3) * 4", &[]), 20.0);
        assert_eq!(eval("10 - 2 - 3", &[]), 5.0);
        assert_eq!(eval("100 / 5 / 2", &[]), 10.0);
        assert_eq!(eval("10 / 4", &[]), 2.5);
        assert_eq!(eval("1 + 2 << 1", &[]), 6.0);
        assert_eq!(eval("1 << 1 + 1", &[]), 4.0);
        assert_eq!(eval("8 >> 1 + 1", &[]), 2.0);
        // `^` binds tighter than `|`, `&` binds tighter than `^`.
        assert_eq!(eval("1 | 3 ^ 1", &[]), 3.0);
        assert_eq!(eval("2 ^ 3 & 1", &[]), 3.0);
        assert_eq!(eval("1 | 2 & 0", &[]), 1.0);
    }

    #[test]
    fn remainder_operator() {
        assert_eq!(eval("7 % 3", &[]), 1.0);
        assert_eq!(eval("-7 % 3", &[]), -1.0);
        assert_eq!(eval("7.5 % 2", &[]), 1.5);
        assert_eq!(eval("A % B", &[10, 4]), 2.0);
    }

    #[test]
    fn eval_vars_direct() {
        let eq = Equation::parse("A+B+C+D").unwrap();
        assert_eq!(eq.eval_vars(1.5, 2.5, 3.0, 4.0).unwrap(), 11.0);
    }

    #[test]
    fn source_returns_trimmed_text() {
        let eq = Equation::parse(" \t (A*256+B)/4 \n").unwrap();
        assert_eq!(eq.source(), "(A*256+B)/4");
        assert_eq!(eq.clone(), eq);
        assert_eq!(eq, Equation::parse("(A*256+B)/4").unwrap());
        assert_ne!(eq, Equation::parse("(A*256+B)/2").unwrap());
    }

    #[test]
    fn errors_empty_input() {
        assert_protocol_err(evaluate("", &[]));
        assert_protocol_err(evaluate("   ", &[]));
        assert_protocol_err(evaluate("\t\n", &[]));
    }

    #[test]
    fn errors_missing_operands() {
        assert_protocol_err(evaluate("A +", &[1]));
        assert_protocol_err(evaluate("1 + + ", &[]));
        assert_protocol_err(evaluate("*", &[]));
        assert_protocol_err(evaluate("()", &[]));
        assert_protocol_err(evaluate("A + * B", &[1]));
        assert_protocol_err(evaluate("~", &[]));
    }

    #[test]
    fn errors_unmatched_parentheses() {
        assert_protocol_err(evaluate("(A+B", &[1, 2]));
        assert_protocol_err(evaluate("A)", &[1]));
        assert_protocol_err(evaluate("((", &[]));
        assert_protocol_err(evaluate("A+((B)", &[1, 2]));
        assert_protocol_err(evaluate("(A))", &[1]));
    }

    #[test]
    fn errors_unknown_variables() {
        assert_protocol_err(evaluate("E+1", &[]));
        assert_protocol_err(evaluate("e", &[]));
        assert_protocol_err(evaluate("foo", &[]));
        assert_protocol_err(evaluate("A+F", &[1]));
        assert_protocol_err(evaluate("A X", &[1]));
    }

    #[test]
    fn errors_unknown_characters() {
        assert_protocol_err(evaluate("A # B", &[1, 2]));
        assert_protocol_err(evaluate("A $ B", &[1, 2]));
        assert_protocol_err(evaluate("A = 1", &[1]));
        assert_protocol_err(evaluate("A && B", &[1, 2]));
        assert_protocol_err(evaluate("A < B", &[1, 2]));
        assert_protocol_err(evaluate("A @ 1", &[1]));
    }

    #[test]
    fn errors_division_and_modulo_by_zero() {
        assert_protocol_err(evaluate("A/0", &[1]));
        assert_protocol_err(evaluate("A / B", &[1, 0]));
        assert_protocol_err(evaluate("1/(A-A)", &[5]));
        assert_protocol_err(evaluate("A%B", &[1, 0]));
        assert_protocol_err(evaluate("A % 0", &[1]));
        assert_protocol_err(evaluate("A / 0.0", &[1]));

        let eq = Equation::parse("A % B").unwrap();
        assert_eq!(eq.eval(&[7, 3]).unwrap(), 1.0);
        assert!(matches!(eq.eval(&[7, 0]), Err(Error::Protocol(_))));
    }

    #[test]
    fn errors_trailing_tokens() {
        assert_protocol_err(evaluate("1 2", &[]));
        assert_protocol_err(evaluate("A B", &[1, 2]));
        assert_protocol_err(evaluate("A + 1)", &[1]));
        assert_protocol_err(evaluate("1.5.2", &[]));
        assert_protocol_err(evaluate("A +* 2", &[1]));
    }

    #[test]
    fn errors_invalid_numbers() {
        assert_protocol_err(evaluate("0x", &[]));
        assert_protocol_err(evaluate("0X", &[]));
        assert_protocol_err(evaluate("0xZZ", &[]));
        assert_protocol_err(evaluate("1e", &[]));
        assert_protocol_err(evaluate("1e+", &[]));
        assert_protocol_err(evaluate("1e-", &[]));
        assert_protocol_err(evaluate(".", &[]));
    }

    #[test]
    fn length_limit_boundary() {
        // Exactly 500 characters: 249 "1+" pairs followed by "10" (valid).
        let ok_expr = format!("{}10", "1+".repeat(249));
        assert_eq!(ok_expr.len(), 500);
        assert_eq!(eval(&ok_expr, &[]), 259.0);

        let too_long = format!("{}1", "1+".repeat(250));
        assert_eq!(too_long.len(), 501);
        assert_protocol_err(evaluate(&too_long, &[]));

        let huge = "A".repeat(2000);
        assert_protocol_err(evaluate(&huge, &[]));
    }

    #[test]
    fn torque_pid_csv_parser_handles_standard_and_caruspex_formats() {
        let standard = "\
Name,ShortName,ModeAndPID,Equation,Min Value,Max Value,Units,Header
Bat Voltage,vlt,01B7,(A)*(20)/(255),0,20,V,84D5F1
Battery Block 1,R01,01CA,(A),0,255,mOhm,84D5F1
Missing Eq,ME,01CB,,0,1,V,84D5F1
,MN,01CC,(A),0,1,V,84D5F1
";
        let rows = parse_torque_pid_csv(standard).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "Bat Voltage");
        assert_eq!(rows[0].short_name, "vlt");
        assert_eq!(rows[0].mode_and_pid, "01B7");
        assert_eq!(rows[0].equation, "(A)*(20)/(255)");
        assert_eq!(rows[0].min, Some(0.0));
        assert_eq!(rows[0].max, Some(20.0));
        assert_eq!(rows[0].units, "V");
        assert_eq!(rows[0].header, "84D5F1");
        assert!(rows[0].eval_ok());
        assert_eq!(rows[0].eval_bytes(&[255]).unwrap(), 20.0);
        assert_eq!(rows[1].min, Some(0.0));

        // Quoted header + extra columns + comments + Caruspex response column.
        let caruspex = "\
# Caruspex comment
~ torch comment
\"Name\", \"ShortName\", \"ModeAndPID\", \"Equation\", \"Min Value\", \"Max Value\", \"Units\", \"Header\", \"Response\", \"Name DE\"
\"Particulate filter, soot load\",\"DPF soot\",\"2218E4\",\"INT16(A:B)*1000/65535\",0,1000,%,18DA10F1,18DAF110,\"Rußbeladung\"
\"State of charge\",SOC,2101,((AD<16)+(AE<8)+AF)/10000,0,100,%,79B,7BB,Ladestand
\"Simple PID\",SIMPLE,0x220104,INT16(AG:AH)/86.7,0,100,%,7D1,\"\",\"\"
\"Quoted, comma\",QC,22F190,A/2,0,10,km,7E4,,Quoted
";
        let rows = parse_torque_pid_csv(caruspex).unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].name, "Particulate filter, soot load");
        assert_eq!(rows[0].short_name, "DPF soot");
        assert_eq!(rows[0].header, "18DA10F1");
        assert!(!rows[0].eval_ok());
        assert!(rows[0].eval_bytes(&[1, 0]).is_err());
        assert_eq!(rows[1].name, "State of charge");
        assert!(!rows[1].eval_ok());
        assert_eq!(rows[2].equation, "INT16(AG:AH)/86.7");
        assert!(!rows[2].eval_ok());
        assert_eq!(rows[3].short_name, "QC");
        assert!(rows[3].eval_ok());
        assert_eq!(rows[3].eval_bytes(&[8]).unwrap(), 4.0);

        // Header-less file tolerated in standard order.
        let headerless = "Plain PID,P,2101,(A),0,255,raw,7E0\n";
        let rows = parse_torque_pid_csv(headerless).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "Plain PID");
        assert_eq!(rows[0].mode_and_pid, "2101");

        // Header-only file yields no rows; unterminated quote errors.
        assert!(parse_torque_pid_csv("Name,ShortName,ModeAndPID,Equation\n").unwrap().is_empty());
        assert!(parse_torque_pid_csv("Name,ShortName,ModeAndPID,Equation\n\"bad,x,2101,(A)\n").is_err());

        // Directory scan + real-data smoke (early-returns when data absent).
        for base in ["data", "../../data"] {
            let toyota = Path::new(base).join("toyota").join("pids");
            if toyota.is_dir() {
                let scan = scan_torque_pid_dir(&toyota.to_string_lossy()).unwrap();
                assert!(scan.files >= 5, "{scan:?}");
                assert!(scan.parsed_files >= 5, "{scan:?}");
                assert!(scan.total_rows > 100, "{scan:?}");
                eprintln!("pid csv smoke: toyota {scan:#?}");
                let mut all_rows = scan.total_rows;
                for rel in [
                    "hyundai/pids",
                    "stellantis/caruspex/pids",
                    "ev/pids",
                    "rising/pids",
                    "hyundai/jejusoul-hkmc-evs",
                ] {
                    let p = Path::new(base).join(rel);
                    if p.is_dir() {
                        let s = scan_torque_pid_dir(&p.to_string_lossy()).unwrap();
                        assert!(s.total_rows > 0, "{rel}: {s:?}");
                        all_rows += s.total_rows;
                    }
                }
                assert!(all_rows > 1000, "expected >1000 PID rows, got {all_rows}");
                eprintln!("pid csv smoke: total_rows={all_rows}");
                break;
            }
        }
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-pid-csv-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("nested")).unwrap();
        std::fs::write(
            dir.join("nested").join("a.csv"),
            "Name,ShortName,ModeAndPID,Equation,Min Value,Max Value,Units,Header\nPID A,A,2101,(A),0,255,raw,7E0\n",
        )
        .unwrap();
        std::fs::write(dir.join("broken.csv"), "Name,ShortName,ModeAndPID,Equation\n\"bad\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let scan = scan_torque_pid_dir(&dir.to_string_lossy()).unwrap();
        assert_eq!(scan.files, 2);
        assert_eq!(scan.parsed_files, 1);
        assert_eq!(scan.skipped_files, 1);
        assert_eq!(scan.total_rows, 1);
        assert_eq!(scan.entries[0].0, "nested/a.csv");
        assert!(scan_torque_pid_dir("/no-such-pid-dir").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nesting_depth_limit() {
        let ok_parens = format!("{}A{}", "(".repeat(32), ")".repeat(32));
        assert_eq!(eval(&ok_parens, &[1]), 1.0);

        let deep_parens = format!("{}A{}", "(".repeat(40), ")".repeat(40));
        assert_protocol_err(evaluate(&deep_parens, &[1]));

        let too_many_parens = format!("{}A{}", "(".repeat(33), ")".repeat(33));
        assert_protocol_err(evaluate(&too_many_parens, &[1]));

        let ok_unary = format!("{}A", "-".repeat(32));
        assert_eq!(eval(&ok_unary, &[1]), 1.0);

        let deep_unary = format!("{}A", "-".repeat(33));
        assert_protocol_err(evaluate(&deep_unary, &[1]));
    }
}
