//! WiCAN vehicle profiles, WiCAN expression evaluator and EV PID CSV loaders.
//!
//! Sources are local-only copies under `data/`:
//! - `global/meatpi-wican-fw/vehicle_profiles.json` (90 vehicles)
//! - `ev/mg-ev-obd-pid/extendedpids/*.csv` (MG ZS EV / MG5 EV Torque PIDs)
//! - `ev/mgzsev-uk-torque-pids/*.csv` (UK MG ZS EV Torque PID revisions)
//! - `ev/byd-pid-list/README.md` (BYD PID table, 16 PIDs / 7 expressions)
//!
//! The expression language mirrors the WiCAN firmware parser in
//! `data/global/meatpi-wican-fw/main/expression_parser.c`: byte access is
//! zero-based over the ELM327/CAN data buffer (including the ISO-TP PCI
//! byte), `B<n>` is unsigned, `S<n>` is signed, `B<n>:<bit>` extracts one
//! bit, `[B<a>:B<b>]` / `[S<a>:S<b>]` are big-endian byte ranges (up to 8
//! bytes), `V` is the optional external value, and `+ - * / & | ^ << >>`
//! with parentheses are supported. Unlike the firmware, out-of-range byte
//! reads and malformed input return `Error::Protocol` instead of reading
//! stale buffer bytes.

use crate::equation::{parse_torque_pid_csv, TorquePid};
use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Relative path of the bundled WiCAN vehicle profile database.
pub const WICAN_PROFILES_REL_PATH: &str = "global/meatpi-wican-fw/vehicle_profiles.json";
/// Relative path of the BYD PID list markdown table.
pub const BYD_PID_README_REL_PATH: &str = "ev/byd-pid-list/README.md";
/// Relative path of the MG EV OBD PID CSV directory.
pub const MG_EV_PID_DIR_REL_PATH: &str = "ev/mg-ev-obd-pid";
/// Relative path of the UK MG ZS EV Torque PID CSV directory.
pub const MGZSEV_UK_PID_DIR_REL_PATH: &str = "ev/mgzsev-uk-torque-pids";

// ---------------------------------------------------------------------------
// WiCAN expression evaluator
// ---------------------------------------------------------------------------

const MAX_EXPR_LEN: usize = 500;
const MAX_DEPTH: usize = 32;

/// A parsed WiCAN parameter expression.
#[derive(Clone, Debug, PartialEq)]
pub struct WicanExpression {
    source: String,
    root: ExprNode,
}

#[derive(Clone, Debug, PartialEq)]
enum ExprNode {
    Number(f64),
    ExternalV,
    Byte(u32),
    SignedByte(u32),
    Bit { byte: u32, bit: u8 },
    Range { start: u32, end: u32, signed: bool },
    Binary(BinOp, Box<ExprNode>, Box<ExprNode>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

impl WicanExpression {
    /// Parse a WiCAN expression. Whitespace between tokens is ignored.
    pub fn parse(expr: &str) -> Result<Self> {
        let source = expr.trim();
        if source.chars().count() > MAX_EXPR_LEN {
            return Err(Error::Protocol(format!(
                "wican expression exceeds maximum length of {MAX_EXPR_LEN} characters"
            )));
        }
        if source.is_empty() {
            return Err(Error::Protocol("wican expression is empty".into()));
        }
        let mut parser = ExprParser::new(source);
        let root = parser.parse_expr()?;
        parser.skip_ws();
        if let Some(ch) = parser.peek() {
            return Err(parser.err(format!(
                "unexpected trailing token starting with {:?}",
                ch as char
            )));
        }
        Ok(WicanExpression { source: source.to_string(), root })
    }

    /// Evaluate against a raw response byte buffer (zero-based indices,
    /// including the ELM327/ISO-TP PCI byte when present).
    pub fn eval(&self, bytes: &[u8]) -> Result<f64> {
        self.eval_with_v(bytes, 0.0)
    }

    /// Evaluate with an explicit value for the `V` identifier.
    pub fn eval_with_v(&self, bytes: &[u8], v: f64) -> Result<f64> {
        eval_node(&self.root, bytes, v, &self.source)
    }

    /// Trimmed source text.
    pub fn source(&self) -> &str {
        &self.source
    }
}

/// Parse and evaluate a WiCAN expression against response bytes.
pub fn eval_wican_expr(expr: &str, bytes: &[u8]) -> Result<f64> {
    WicanExpression::parse(expr)?.eval(bytes)
}

/// Parse and evaluate a WiCAN expression with an explicit `V` value.
pub fn eval_wican_expr_with_v(expr: &str, bytes: &[u8], v: f64) -> Result<f64> {
    WicanExpression::parse(expr)?.eval_with_v(bytes, v)
}

struct ExprParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> ExprParser<'a> {
    fn new(src: &'a str) -> Self {
        ExprParser { src, bytes: src.as_bytes(), pos: 0, depth: 0 }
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

    fn err(&self, msg: impl AsRef<str>) -> Error {
        Error::Protocol(format!(
            "wican expression {:?} at position {}: {}",
            self.src,
            self.pos,
            msg.as_ref()
        ))
    }

    fn parse_expr(&mut self) -> Result<ExprNode> {
        self.parse_bitor()
    }

    fn parse_bitor(&mut self) -> Result<ExprNode> {
        let mut lhs = self.parse_bitxor()?;
        loop {
            self.skip_ws();
            if self.peek() != Some(b'|') {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_bitxor()?;
            lhs = ExprNode::Binary(BinOp::BitOr, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_bitxor(&mut self) -> Result<ExprNode> {
        let mut lhs = self.parse_bitand()?;
        loop {
            self.skip_ws();
            if self.peek() != Some(b'^') {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_bitand()?;
            lhs = ExprNode::Binary(BinOp::BitXor, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_bitand(&mut self) -> Result<ExprNode> {
        let mut lhs = self.parse_shift()?;
        loop {
            self.skip_ws();
            if self.peek() != Some(b'&') {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_shift()?;
            lhs = ExprNode::Binary(BinOp::BitAnd, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_shift(&mut self) -> Result<ExprNode> {
        let mut lhs = self.parse_additive()?;
        loop {
            self.skip_ws();
            let op = match (self.peek(), self.peek_at(1)) {
                (Some(b'<'), Some(b'<')) => BinOp::Shl,
                (Some(b'>'), Some(b'>')) => BinOp::Shr,
                _ => break,
            };
            self.pos += 2;
            let rhs = self.parse_additive()?;
            lhs = ExprNode::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_additive(&mut self) -> Result<ExprNode> {
        let mut lhs = self.parse_multiplicative()?;
        loop {
            self.skip_ws();
            let op = match self.peek() {
                Some(b'+') => BinOp::Add,
                Some(b'-') => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_multiplicative()?;
            lhs = ExprNode::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_multiplicative(&mut self) -> Result<ExprNode> {
        let mut lhs = self.parse_primary()?;
        loop {
            self.skip_ws();
            let op = match self.peek() {
                Some(b'*') => BinOp::Mul,
                Some(b'/') => BinOp::Div,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_primary()?;
            lhs = ExprNode::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_primary(&mut self) -> Result<ExprNode> {
        self.skip_ws();
        let byte = match self.peek() {
            Some(b) => b,
            None => return Err(self.err("expected operand, found end of expression")),
        };
        match byte {
            b'(' => {
                self.pos += 1;
                self.depth += 1;
                if self.depth > MAX_DEPTH {
                    return Err(self.err(format!(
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
                    Some(other) => Err(self.err(format!(
                        "expected ')' to close '(', found {:?}",
                        other as char
                    ))),
                    None => Err(self.err("unmatched '(' (missing ')')")),
                }
            }
            b'0'..=b'9' | b'.' => self.parse_number().map(ExprNode::Number),
            b'[' => self.parse_range(),
            b'B' => self.parse_byte_ref(),
            b'S' => {
                self.pos += 1;
                let index = self.parse_index()?;
                Ok(ExprNode::SignedByte(index))
            }
            b'V' => {
                self.pos += 1;
                Ok(ExprNode::ExternalV)
            }
            b'A'..=b'Z' | b'a'..=b'z' => Err(self.err(format!(
                "unknown identifier {:?} (expected B, S, V or a bracketed range)",
                byte as char
            ))),
            other => Err(self.err(format!("unexpected character {:?}", other as char))),
        }
    }

    fn parse_number(&mut self) -> Result<f64> {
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
            return Err(self.err("invalid number literal"));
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
                return Err(self.err("exponent requires at least one digit"));
            }
        }
        let text = &self.src[start..self.pos];
        let value = text
            .parse::<f64>()
            .map_err(|_| self.err(format!("invalid number literal {text:?}")))?;
        if !value.is_finite() {
            return Err(self.err(format!("non-finite number literal {text:?}")));
        }
        Ok(value)
    }

    fn parse_index(&mut self) -> Result<u32> {
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(b) = self.peek() {
            if !b.is_ascii_digit() {
                break;
            }
            self.pos += 1;
            value = value
                .checked_mul(10)
                .and_then(|v| v.checked_add((b - b'0') as u32))
                .ok_or_else(|| self.err("byte index overflow"))?;
        }
        if self.pos == start {
            return Err(self.err("expected byte index digits"));
        }
        Ok(value)
    }

    fn parse_byte_ref(&mut self) -> Result<ExprNode> {
        // Caller saw 'B'.
        self.pos += 1;
        let byte = self.parse_index()?;
        self.skip_ws();
        if self.peek() == Some(b':') {
            self.pos += 1;
            self.skip_ws();
            let bit_start = self.pos;
            let bit = self.parse_index()?;
            if self.pos == bit_start || self.pos - bit_start != 1 || bit > 7 {
                return Err(self.err(format!(
                    "invalid bit index {:?} (expected single digit 0..=7)",
                    &self.src[bit_start..self.pos]
                )));
            }
            Ok(ExprNode::Bit { byte, bit: bit as u8 })
        } else {
            Ok(ExprNode::Byte(byte))
        }
    }

    fn parse_range(&mut self) -> Result<ExprNode> {
        // Caller saw '['.
        self.pos += 1;
        let signed = match self.peek() {
            Some(b'B') => false,
            Some(b'S') => true,
            _ => {
                return Err(self.err(
                    "expected byte range [B<start>:B<end>] or [S<start>:S<end>]",
                ))
            }
        };
        self.pos += 1;
        let start = self.parse_index()?;
        if self.peek() != Some(b':') {
            return Err(self.err("expected ':' in byte range"));
        }
        self.pos += 1;
        let end_kind = self.peek();
        if end_kind != Some(if signed { b'S' } else { b'B' }) {
            return Err(self.err(format!(
                "range end must repeat {:?}",
                if signed { 'S' } else { 'B' }
            )));
        }
        self.pos += 1;
        let end = self.parse_index()?;
        if self.peek() != Some(b']') {
            return Err(self.err("expected ']' to close byte range"));
        }
        self.pos += 1;
        if end < start {
            return Err(self.err(format!(
                "byte range end {end} is before start {start}"
            )));
        }
        let width = end - start + 1;
        if width > 8 {
            return Err(self.err(format!(
                "byte range width {width} exceeds 8-byte (64-bit) limit"
            )));
        }
        Ok(ExprNode::Range { start, end, signed })
    }
}

fn read_byte(bytes: &[u8], index: u32, source: &str) -> Result<u8> {
    bytes.get(index as usize).copied().ok_or_else(|| {
        Error::Protocol(format!(
            "wican expression {:?}: byte index {index} out of range for {} response byte(s)",
            source,
            bytes.len()
        ))
    })
}

fn eval_node(node: &ExprNode, bytes: &[u8], v: f64, source: &str) -> Result<f64> {
    match node {
        ExprNode::Number(n) => Ok(*n),
        ExprNode::ExternalV => Ok(v),
        ExprNode::Byte(i) => Ok(read_byte(bytes, *i, source)? as f64),
        ExprNode::SignedByte(i) => {
            Ok((read_byte(bytes, *i, source)? as i8) as f64)
        }
        ExprNode::Bit { byte, bit } => {
            let value = read_byte(bytes, *byte, source)?;
            Ok(((value >> bit) & 1) as f64)
        }
        ExprNode::Range { start, end, signed } => {
            let mut raw: u64 = 0;
            for index in *start..=*end {
                let byte = read_byte(bytes, index, source)?;
                raw = (raw << 8) | byte as u64;
            }
            let width = end - start + 1;
            if !signed {
                Ok(raw as f64)
            } else {
                let signed_value: i64 = match width {
                    1 => raw as u8 as i8 as i64,
                    2 => raw as u16 as i16 as i64,
                    3 => {
                        let shifted = (raw << 40) as i64;
                        shifted >> 40
                    }
                    4 => raw as u32 as i32 as i64,
                    _ => raw as i64,
                };
                Ok(signed_value as f64)
            }
        }
        ExprNode::Binary(op, lhs, rhs) => {
            let left = eval_node(lhs, bytes, v, source)?;
            let right = eval_node(rhs, bytes, v, source)?;
            match op {
                BinOp::Add => Ok(left + right),
                BinOp::Sub => Ok(left - right),
                BinOp::Mul => Ok(left * right),
                BinOp::Div => {
                    if right == 0.0 {
                        Err(Error::Protocol(format!(
                            "wican expression {:?}: division by zero",
                            source
                        )))
                    } else {
                        Ok(left / right)
                    }
                }
                BinOp::BitAnd => Ok(((left as i64) & (right as i64)) as f64),
                BinOp::BitOr => Ok(((left as i64) | (right as i64)) as f64),
                BinOp::BitXor => Ok(((left as i64) ^ (right as i64)) as f64),
                BinOp::Shl => {
                    let count = (right as i64).clamp(0, 63) as u32;
                    Ok(((left as i64) << count) as f64)
                }
                BinOp::Shr => {
                    let count = (right as i64).clamp(0, 63) as u32;
                    Ok(((left as i64) >> count) as f64)
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// WiCAN vehicle_profiles.json parser
// ---------------------------------------------------------------------------

/// One parameter of a WiCAN PID or CAN filter.
#[derive(Clone, Debug, PartialEq)]
pub struct WicanParameter {
    pub name: String,
    pub expression: String,
    pub unit: String,
    pub class: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Optional WiCAN sensor type, e.g. `"binary_sensor"`.
    pub sensor_type: Option<String>,
}

impl WicanParameter {
    /// Evaluate this parameter's expression with response bytes.
    pub fn eval(&self, bytes: &[u8]) -> Result<f64> {
        eval_wican_expr(&self.expression, bytes)
    }

    /// Parse this parameter's expression.
    pub fn expression_parsed(&self) -> Result<WicanExpression> {
        WicanExpression::parse(&self.expression)
    }

    /// Whether a value lies inside the optional `min`/`max` bounds.
    pub fn in_range(&self, value: f64) -> bool {
        self.min.is_none_or(|m| value >= m) && self.max.is_none_or(|m| value <= m)
    }
}

/// One UDS/OBD PID entry inside a vehicle profile.
#[derive(Clone, Debug, PartialEq)]
pub struct WicanPid {
    pub pid: String,
    pub pid_init: Option<String>,
    pub parameters: Vec<WicanParameter>,
}

/// One CAN-filter entry (`cars[].filters[]`) with its monitored parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct WicanFilter {
    pub frame_id: String,
    pub monitor_ms: Option<u64>,
    pub period_ms: Option<u64>,
    pub parameters: Vec<WicanParameter>,
}

/// One vehicle profile (`cars[]`).
#[derive(Clone, Debug, PartialEq)]
pub struct WicanCarProfile {
    pub car_model: String,
    pub init: String,
    pub pids: Vec<WicanPid>,
    pub filters: Vec<WicanFilter>,
}

/// Parsed `vehicle_profiles.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct WicanProfileFile {
    pub cars: Vec<WicanCarProfile>,
}

/// Aggregate counts for a parsed profile file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WicanStats {
    pub cars: usize,
    pub pids: usize,
    pub parameters: usize,
    pub pid_inits: usize,
    pub cars_with_filters: usize,
    pub filters: usize,
    pub filter_parameters: usize,
    pub unique_expressions: usize,
    pub binary_sensors: usize,
    /// Parameter counts per WiCAN class (PID and CAN-filter parameters).
    pub class_counts: BTreeMap<String, usize>,
}

impl WicanStats {
    /// Human-readable one-line summary for CLI output.
    pub fn summary_line(&self) -> String {
        format!(
            "cars={} pids={} parameters={} pid_inits={} filters={} (cars_with_filters={}, filter_parameters={}) unique_expressions={} binary_sensors={} classes={}",
            self.cars,
            self.pids,
            self.parameters,
            self.pid_inits,
            self.filters,
            self.cars_with_filters,
            self.filter_parameters,
            self.unique_expressions,
            self.binary_sensors,
            self.class_counts.len(),
        )
    }
}

/// One flat search hit (a parameter, either PID or CAN filter).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileMatch {
    pub car_model: String,
    /// PID string (`22...`/`01...`) for PID parameters, frame id for filters.
    pub pid: String,
    pub pid_init: Option<String>,
    /// `Some(frame_id)` when the hit came from a `cars[].filters[]` entry.
    pub frame_id: Option<String>,
    pub name: String,
    pub expression: String,
    pub unit: String,
    pub class: String,
}

fn parse_str_field(obj: &Json, key: &str, ctx: &str) -> Result<String> {
    obj.get(key)
        .and_then(Json::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            Error::Protocol(format!("wican profiles: {ctx}: missing string field {key:?}"))
        })
}

fn parse_opt_str_field(obj: &Json, key: &str, ctx: &str) -> Result<Option<String>> {
    match obj.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(v) => v.as_str().map(|s| Some(s.to_string())).ok_or_else(|| {
            Error::Protocol(format!(
                "wican profiles: {ctx}: field {key:?} must be a string"
            ))
        }),
    }
}

fn parse_opt_bound(obj: &Json, key: &str, ctx: &str) -> Result<Option<f64>> {
    let value = match obj.get(key) {
        None | Some(Json::Null) => return Ok(None),
        Some(v) => v,
    };
    let text = match value {
        Json::String(s) => s.trim().to_string(),
        Json::Number(n) => return Ok(Some(*n)),
        _ => {
            return Err(Error::Protocol(format!(
                "wican profiles: {ctx}: field {key:?} must be a number or numeric string"
            )))
        }
    };
    if text.is_empty() {
        return Ok(None);
    }
    let parsed = text.parse::<f64>().map_err(|_| {
        Error::Protocol(format!(
            "wican profiles: {ctx}: field {key:?} has invalid number {text:?}"
        ))
    })?;
    if !parsed.is_finite() {
        return Err(Error::Protocol(format!(
            "wican profiles: {ctx}: field {key:?} is not finite"
        )));
    }
    Ok(Some(parsed))
}

fn parse_opt_u64(obj: &Json, key: &str, ctx: &str) -> Result<Option<u64>> {
    match obj.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Number(n)) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => {
            Ok(Some(*n as u64))
        }
        Some(_) => Err(Error::Protocol(format!(
            "wican profiles: {ctx}: field {key:?} must be a non-negative integer"
        ))),
    }
}

fn parse_parameter(value: &Json, ctx: &str) -> Result<WicanParameter> {
    if value.as_object().is_none() {
        return Err(Error::Protocol(format!(
            "wican profiles: {ctx}: parameter must be an object"
        )));
    }
    let name = parse_str_field(value, "name", ctx)?;
    let pctx = format!("{ctx} parameter {name:?}");
    let expression = parse_str_field(value, "expression", &pctx)?;
    let unit = parse_opt_str_field(value, "unit", &pctx)?.unwrap_or_default();
    let class = parse_opt_str_field(value, "class", &pctx)?.unwrap_or_default();
    let min = parse_opt_bound(value, "min", &pctx)?;
    let max = parse_opt_bound(value, "max", &pctx)?;
    let sensor_type = parse_opt_str_field(value, "type", &pctx)?;
    Ok(WicanParameter { name, expression, unit, class, min, max, sensor_type })
}

fn parse_parameters(value: &Json, ctx: &str) -> Result<Vec<WicanParameter>> {
    let items = value.as_array().ok_or_else(|| {
        Error::Protocol(format!("wican profiles: {ctx}: parameters must be an array"))
    })?;
    items
        .iter()
        .enumerate()
        .map(|(i, item)| parse_parameter(item, &format!("{ctx} parameters[{i}]")))
        .collect()
}

fn parse_pid(value: &Json, ctx: &str) -> Result<WicanPid> {
    if value.as_object().is_none() {
        return Err(Error::Protocol(format!(
            "wican profiles: {ctx}: pid entry must be an object"
        )));
    }
    let pid = parse_str_field(value, "pid", ctx)?;
    let pctx = format!("{ctx} pid {pid:?}");
    let pid_init = parse_opt_str_field(value, "pid_init", &pctx)?;
    let parameters = match value.get("parameters") {
        Some(params) => parse_parameters(params, &pctx)?,
        None => {
            return Err(Error::Protocol(format!(
                "wican profiles: {pctx}: missing parameters array"
            )))
        }
    };
    Ok(WicanPid { pid, pid_init, parameters })
}

fn parse_filter(value: &Json, ctx: &str) -> Result<WicanFilter> {
    if value.as_object().is_none() {
        return Err(Error::Protocol(format!(
            "wican profiles: {ctx}: filter entry must be an object"
        )));
    }
    let frame_id = match value.get("frame_id") {
        Some(Json::String(s)) => s.clone(),
        Some(Json::Number(n)) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => {
            format!("0x{:X}", *n as u64)
        }
        _ => {
            return Err(Error::Protocol(format!(
                "wican profiles: {ctx}: filter requires frame_id string or number"
            )))
        }
    };
    let fctx = format!("{ctx} filter {frame_id:?}");
    let monitor_ms = parse_opt_u64(value, "monitor_ms", &fctx)?;
    let period_ms = parse_opt_u64(value, "period_ms", &fctx)?;
    let parameters = match value.get("parameters") {
        Some(params) => parse_parameters(params, &fctx)?,
        None => {
            return Err(Error::Protocol(format!(
                "wican profiles: {fctx}: missing parameters array"
            )))
        }
    };
    Ok(WicanFilter { frame_id, monitor_ms, period_ms, parameters })
}

impl WicanProfileFile {
    /// Build a profile file from an already-parsed JSON value.
    pub fn from_json(root: &Json) -> Result<Self> {
        if root.as_object().is_none() {
            return Err(Error::Protocol(
                "wican profiles: JSON root must be an object".into(),
            ));
        }
        let cars_json = root.get("cars").ok_or_else(|| {
            Error::Protocol("wican profiles: missing required \"cars\" array".into())
        })?;
        let cars_arr = cars_json.as_array().ok_or_else(|| {
            Error::Protocol("wican profiles: \"cars\" must be an array".into())
        })?;
        let mut cars = Vec::with_capacity(cars_arr.len());
        for (i, car_json) in cars_arr.iter().enumerate() {
            let ctx = format!("cars[{i}]");
            if car_json.as_object().is_none() {
                return Err(Error::Protocol(format!(
                    "wican profiles: {ctx}: car entry must be an object"
                )));
            }
            let car_model = parse_str_field(car_json, "car_model", &ctx)?;
            let cctx = format!("cars[{i}] {car_model:?}");
            let init = parse_str_field(car_json, "init", &cctx)?;
            let pids_json = car_json.get("pids").ok_or_else(|| {
                Error::Protocol(format!("wican profiles: {cctx}: missing pids array"))
            })?;
            let pids_arr = pids_json.as_array().ok_or_else(|| {
                Error::Protocol(format!("wican profiles: {cctx}: pids must be an array"))
            })?;
            let mut pids = Vec::with_capacity(pids_arr.len());
            for (pi, pid_json) in pids_arr.iter().enumerate() {
                pids.push(parse_pid(pid_json, &format!("{cctx} pids[{pi}]"))?);
            }
            let mut filters = Vec::new();
            if let Some(filters_json) = car_json.get("filters") {
                let filters_arr = filters_json.as_array().ok_or_else(|| {
                    Error::Protocol(format!(
                        "wican profiles: {cctx}: filters must be an array"
                    ))
                })?;
                for (fi, filter_json) in filters_arr.iter().enumerate() {
                    filters.push(parse_filter(
                        filter_json,
                        &format!("{cctx} filters[{fi}]"),
                    )?);
                }
            }
            cars.push(WicanCarProfile { car_model, init, pids, filters });
        }
        Ok(WicanProfileFile { cars })
    }

    /// Parse `vehicle_profiles.json` text.
    pub fn parse_json(input: &str) -> Result<Self> {
        let root = json::parse(input)?;
        Self::from_json(&root)
    }

    /// Load and parse a `vehicle_profiles.json` file.
    pub fn load(path: &str) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
        Self::parse_json(&text)
    }

    /// Aggregate counts over all cars, PIDs, parameters and filters.
    pub fn stats(&self) -> WicanStats {
        let mut stats = WicanStats::default();
        let mut expressions: BTreeSet<&str> = BTreeSet::new();
        stats.cars = self.cars.len();
        for car in &self.cars {
            if !car.filters.is_empty() {
                stats.cars_with_filters += 1;
                stats.filters += car.filters.len();
            }
            for pid in &car.pids {
                stats.pids += 1;
                if pid.pid_init.as_deref().is_some_and(|s| !s.is_empty()) {
                    stats.pid_inits += 1;
                }
                for param in &pid.parameters {
                    stats.parameters += 1;
                    if param.sensor_type.as_deref() == Some("binary_sensor") {
                        stats.binary_sensors += 1;
                    }
                    expressions.insert(param.expression.as_str());
                    *stats.class_counts.entry(param.class.clone()).or_insert(0) += 1;
                }
            }
            for filter in &car.filters {
                for param in &filter.parameters {
                    stats.filter_parameters += 1;
                    if param.sensor_type.as_deref() == Some("binary_sensor") {
                        stats.binary_sensors += 1;
                    }
                    expressions.insert(param.expression.as_str());
                    *stats.class_counts.entry(param.class.clone()).or_insert(0) += 1;
                }
            }
        }
        stats.unique_expressions = expressions.len();
        stats
    }

    /// Alias of [`stats`](Self::stats) matching the WP9 summary helper name.
    pub fn summary(&self) -> WicanStats {
        self.stats()
    }

    /// One-line stats summary.
    pub fn summary_text(&self) -> String {
        self.stats().summary_line()
    }

    /// Find a car by exact `car_model`, or fall back to the first
    /// case-insensitive substring match.
    pub fn find_car(&self, query: &str) -> Option<&WicanCarProfile> {
        let trimmed = query.trim();
        if let Some(car) = self.cars.iter().find(|c| c.car_model == trimmed) {
            return Some(car);
        }
        let needle = trimmed.to_lowercase();
        if needle.is_empty() {
            return None;
        }
        self.cars
            .iter()
            .find(|c| c.car_model.to_lowercase().contains(&needle))
    }

    /// Case-insensitive substring search over car model/init, PID strings,
    /// PID init strings and parameter metadata. An empty filter returns all
    /// parameter matches. Results preserve profile order.
    pub fn search_profiles(&self, filter: &str) -> Vec<ProfileMatch> {
        let needle = filter.trim().to_lowercase();
        let matches = |fields: &[&str]| -> bool {
            needle.is_empty()
                || fields
                    .iter()
                    .any(|f| f.to_lowercase().contains(needle.as_str()))
        };
        let mut out = Vec::new();
        for car in &self.cars {
            for pid in &car.pids {
                let pid_init = pid.pid_init.as_deref().unwrap_or("");
                for param in &pid.parameters {
                    if matches(&[
                        car.car_model.as_str(),
                        car.init.as_str(),
                        pid.pid.as_str(),
                        pid_init,
                        param.name.as_str(),
                        param.expression.as_str(),
                        param.unit.as_str(),
                        param.class.as_str(),
                    ]) {
                        out.push(ProfileMatch {
                            car_model: car.car_model.clone(),
                            pid: pid.pid.clone(),
                            pid_init: pid.pid_init.clone(),
                            frame_id: None,
                            name: param.name.clone(),
                            expression: param.expression.clone(),
                            unit: param.unit.clone(),
                            class: param.class.clone(),
                        });
                    }
                }
            }
            for filter_entry in &car.filters {
                for param in &filter_entry.parameters {
                    if matches(&[
                        car.car_model.as_str(),
                        car.init.as_str(),
                        filter_entry.frame_id.as_str(),
                        param.name.as_str(),
                        param.expression.as_str(),
                        param.unit.as_str(),
                        param.class.as_str(),
                    ]) {
                        out.push(ProfileMatch {
                            car_model: car.car_model.clone(),
                            pid: filter_entry.frame_id.clone(),
                            pid_init: None,
                            frame_id: Some(filter_entry.frame_id.clone()),
                            name: param.name.clone(),
                            expression: param.expression.clone(),
                            unit: param.unit.clone(),
                            class: param.class.clone(),
                        });
                    }
                }
            }
        }
        out
    }
}

/// Parse `vehicle_profiles.json` text.
pub fn parse_wican_profiles(input: &str) -> Result<WicanProfileFile> {
    WicanProfileFile::parse_json(input)
}

/// Load and parse a `vehicle_profiles.json` file.
pub fn load_wican_profiles(path: &str) -> Result<WicanProfileFile> {
    WicanProfileFile::load(path)
}

/// Search a parsed profile file for matching parameters.
pub fn search_profiles(profiles: &WicanProfileFile, filter: &str) -> Vec<ProfileMatch> {
    profiles.search_profiles(filter)
}

// ---------------------------------------------------------------------------
// MG / BYD Torque PID CSV loaders
// ---------------------------------------------------------------------------

/// One CSV file's parsed Torque PID rows.
#[derive(Clone, Debug, PartialEq)]
pub struct PidCsvFile {
    pub rel_path: String,
    pub rows: Vec<TorquePid>,
}

/// Result of loading a directory of MG EV Torque PID CSV files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EvPidCsvCatalog {
    pub root: String,
    pub files: usize,
    pub total_rows: usize,
    /// Rows whose equation is accepted by [`crate::equation::Equation`].
    pub evaluable_equations: usize,
    pub unique_names: usize,
    pub entries: Vec<PidCsvFile>,
}

impl EvPidCsvCatalog {
    /// All parsed rows across files in deterministic path order.
    pub fn all_rows(&self) -> impl Iterator<Item = &TorquePid> {
        self.entries.iter().flat_map(|entry| entry.rows.iter())
    }

    /// Find one entry by exact relative path or path suffix.
    pub fn file(&self, rel_path: &str) -> Option<&PidCsvFile> {
        self.entries
            .iter()
            .find(|e| e.rel_path == rel_path)
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|e| e.rel_path.ends_with(rel_path))
            })
    }

    /// Find rows by exact PID name (case-sensitive).
    pub fn row_by_name(&self, name: &str) -> Option<&TorquePid> {
        self.all_rows().find(|row| row.name == name)
    }
}

/// Read and parse one Torque/Caruspex CSV file.
pub fn load_torque_pid_csv_file(path: &str) -> Result<Vec<TorquePid>> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
    parse_torque_pid_csv(&text).map_err(|e| {
        Error::Protocol(format!("pid csv {path}: {e}"))
    })
}

fn collect_csv_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let file_type = std::fs::symlink_metadata(&path)
            .map_err(|e| Error::Io(format!("metadata {}: {e}", path.display())))?
            .file_type();
        if file_type.is_dir() {
            collect_csv_files(&path, out)?;
        } else if file_type.is_file() {
            let is_csv = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"));
            if is_csv {
                out.push(path);
            }
        }
    }
    Ok(())
}

/// Recursively load every `*.csv` file under `dir` (sorted by path) using
/// [`parse_torque_pid_csv`]. Malformed CSV or IO errors are returned with
/// the relative file path in the error message.
pub fn load_ev_pid_csv_dir(dir: &str) -> Result<EvPidCsvCatalog> {
    let root = Path::new(dir);
    let mut files = Vec::new();
    collect_csv_files(root, &mut files)?;
    files.sort();
    let mut catalog = EvPidCsvCatalog {
        root: dir.to_string(),
        files: files.len(),
        ..EvPidCsvCatalog::default()
    };
    let mut unique_names: BTreeSet<String> = BTreeSet::new();
    for path in files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let text = std::fs::read_to_string(&path)
            .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
        let rows = parse_torque_pid_csv(&text)
            .map_err(|e| Error::Protocol(format!("pid csv {rel}: {e}")))?;
        for row in &rows {
            unique_names.insert(row.name.clone());
            if row.eval_ok() {
                catalog.evaluable_equations += 1;
            }
        }
        catalog.total_rows += rows.len();
        catalog.entries.push(PidCsvFile { rel_path: rel, rows });
    }
    catalog.unique_names = unique_names.len();
    Ok(catalog)
}

/// Load a single MG Torque PID CSV file (alias of
/// [`load_torque_pid_csv_file`]).
pub fn load_mg_pid_csv(path: &str) -> Result<Vec<TorquePid>> {
    load_torque_pid_csv_file(path)
}

// ---------------------------------------------------------------------------
// BYD PID list markdown table
// ---------------------------------------------------------------------------

/// One row of the BYD PID list markdown table
/// (`data/ev/byd-pid-list/README.md`).
#[derive(Clone, Debug, PartialEq)]
pub struct BydPidEntry {
    pub model: String,
    pub years: String,
    pub name: String,
    pub description: String,
    pub pid: String,
    pub class: String,
    pub unit: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub expression: String,
    pub init: String,
    pub remarks: String,
}

impl BydPidEntry {
    /// Whether this row carries a non-empty expression.
    pub fn has_expression(&self) -> bool {
        !self.expression.trim().is_empty()
    }

    /// Evaluate this row's expression with WiCAN response bytes.
    pub fn eval(&self, bytes: &[u8]) -> Result<f64> {
        eval_wican_expr(&self.expression, bytes)
    }
}

fn markdown_cells(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix('|')?;
    let inner = rest.strip_suffix('|').unwrap_or(rest);
    Some(inner.split('|').map(|cell| cell.trim().to_string()).collect())
}

fn markdown_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn parse_optional_numeric_cell(cell: &str) -> Option<f64> {
    let text = cell.trim();
    if text.is_empty() || text == "?" || text == "-" {
        return None;
    }
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// Parse the BYD PID markdown table from `data/ev/byd-pid-list/README.md`.
///
/// Looks for a pipe table whose header contains `Model`, `Name`, `PID #`,
/// `Expression` and the other README columns. Rows without a PID are
/// skipped. Returns `Error::Protocol` when no matching table header exists.
pub fn parse_byd_pid_readme(input: &str) -> Result<Vec<BydPidEntry>> {
    let mut header: Option<Vec<String>> = None;
    let mut entries = Vec::new();
    for line in input.lines() {
        let Some(cells) = markdown_cells(line) else {
            continue;
        };
        let keys: Vec<String> = cells.iter().map(|c| markdown_key(c)).collect();
        if header.is_none() {
            let has_required = keys.iter().any(|k| k == "model")
                && keys.iter().any(|k| k == "name")
                && (keys.iter().any(|k| k == "pid") || keys.iter().any(|k| k == "pid5"));
            if has_required {
                header = Some(keys);
            }
            continue;
        }
        if cells.iter().all(|c| {
            !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')
        }) {
            continue;
        }
        let keys = header.as_ref().unwrap();
        let get = |names: &[&str]| -> String {
            for name in names {
                if let Some(idx) = keys.iter().position(|k| k == name) {
                    if let Some(cell) = cells.get(idx) {
                        return cell.clone();
                    }
                }
            }
            String::new()
        };
        let pid = get(&["pid", "pid5", "pidnum"]);
        if pid.is_empty() {
            continue;
        }
        let min_text = get(&["min"]);
        let max_text = get(&["max"]);
        entries.push(BydPidEntry {
            model: get(&["model"]),
            years: get(&["years", "year"]),
            name: get(&["name"]),
            description: get(&["description"]),
            pid,
            class: get(&["class"]),
            unit: get(&["unit"]),
            min: parse_optional_numeric_cell(&min_text),
            max: parse_optional_numeric_cell(&max_text),
            expression: get(&["expression"]),
            init: get(&["init"]),
            remarks: get(&["remarks"]),
        });
    }
    if header.is_none() {
        return Err(Error::Protocol(
            "byd pid list: markdown table header with Model/Name/PID columns not found".into(),
        ));
    }
    Ok(entries)
}

/// Read and parse a BYD PID markdown file.
pub fn load_byd_pid_readme(path: &str) -> Result<Vec<BydPidEntry>> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
    parse_byd_pid_readme(&text)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ddt4all_ecu::{simulate_read_did, EcuDatabase, ImportedTransport};
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;
    use std::path::PathBuf;

    fn data_file(rel: &str) -> Option<PathBuf> {
        for base in ["data", "../../data", "../data"] {
            let path = Path::new(base).join(rel);
            if path.exists() {
                return Some(path);
            }
        }
        None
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

    fn eval(expr: &str, bytes: &[u8]) -> f64 {
        eval_wican_expr(expr, bytes).unwrap()
    }

    #[test]
    fn eval_real_wican_expressions() {
        // AAA: Generic 010C1 ENGINE_RPM `[B3:B4]*0.25`.
        // ELM327 CAN data: PCI 04, mode 01 pid 0C, bytes 0C 30 => 780 rpm.
        assert_close(eval("[B3:B4]*0.25", &[0x04, 0x41, 0x0C, 0x0C, 0x30]), 780.0);
        // AAA: Generic 01051 COOLANT_TMP `B3-40`: 0x7B (123) - 40 = 83 C.
        assert_close(eval("B3-40", &[0x03, 0x41, 0x05, 0x7B]), 83.0);
        // AAA: Generic 010D1 SPEED `B3`: 50 km/h.
        assert_close(eval("B3", &[0x03, 0x41, 0x0D, 0x32]), 50.0);

        // BYD: Atto 3 221FFC1 SOC `((B5*256)+B4)/100`.
        // UDS response for DID 1FFC: 62 1F FC 10 27 => little endian 0x2710=10000 -> 100%.
        assert_close(
            eval("((B5*256)+B4)/100", &[0x05, 0x62, 0x1F, 0xFC, 0x10, 0x27]),
            100.0,
        );
        // BYD: Atto 3 220008 HV_V `[B4:B5]` big endian: 0x01 0x4D = 333 V.
        assert_close(eval("[B4:B5]", &[0x05, 0x62, 0x00, 0x08, 0x01, 0x4D]), 333.0);
        // BYD: Atto 3 220032 BATT_TEMP `B4-40`: 0x5A (90) -> 50 C.
        assert_close(eval("B4-40", &[0x04, 0x62, 0x00, 0x32, 0x5A]), 50.0);

        // MG: MG5/Marvel/ZS 22B042 HV_V `[B4:B5]*0.25`: 0x05DC = 1500 -> 375 V.
        assert_close(
            eval("[B4:B5]*0.25", &[0x05, 0x62, 0xB0, 0x42, 0x05, 0xDC]),
            375.0,
        );

        // Audi/VW MEB 22028C SOC `(B4/2.5)`: 0xFA = 250 -> 100%.
        assert_close(eval("(B4/2.5)", &[0x05, 0x62, 0x02, 0x8C, 0xFA, 0x00]), 100.0);
        // MEB 222AB6 RANGE `(B5*256)+B6` where B4 is padding: 0x01 0x86 = 390 km.
        assert_close(
            eval("(B5*256)+B6", &[0x06, 0x62, 0x2A, 0xB6, 0x00, 0x01, 0x86]),
            390.0,
        );
        // MEB 2242DB CO2 `B5*100`: B5 = 0x05 -> 500 ppm.
        assert_close(eval("B5*100", &[0x05, 0x62, 0x42, 0xDB, 0x00, 0x05]), 500.0);

        // Bit / bitwise forms from real profiles.
        // Hyundai/Kia 220101 CHARGING `B15:7`.
        let mut hyundai = [0u8; 16];
        hyundai[15] = 0x80;
        assert_close(eval("B15:7", &hyundai), 1.0);
        hyundai[15] = 0x7F;
        assert_close(eval("B15:7", &hyundai), 0.0);
        // MEB 227448 CHARGING `B4:2`: 0x04 -> 1, 0xFB -> 0.
        assert_close(eval("B4:2", &[0x04, 0x62, 0x74, 0x48, 0x04]), 1.0);
        assert_close(eval("B4:2", &[0x04, 0x62, 0x74, 0x48, 0xFB]), 0.0);
        // Porsche 0101 MIL_ON `B3:7` / DTC_COUNT `B3&127`.
        assert_close(eval("B3:7", &[0x03, 0x41, 0x01, 0x81]), 1.0);
        assert_close(eval("B3&127", &[0x03, 0x41, 0x01, 0x81]), 1.0);
        // MEB 222A0B1 BATT_TEMP `(B4&15)/2`: 0x1A & 15 = 10 -> 5 C.
        assert_close(eval("(B4&15)/2", &[0x05, 0x62, 0x2A, 0x0B, 0x1A]), 5.0);

        // Shift forms: Hyundai 220101 HV_AH_CHARGED `((B39<<24)+(B41<<16)+(B42<<8)+B43)/10`.
        let mut shift_bytes = [0u8; 44];
        shift_bytes[39] = 0x01;
        shift_bytes[41] = 0x02;
        shift_bytes[42] = 0x03;
        shift_bytes[43] = 0x04;
        let expr = "((B39<<24)+(B41<<16)+(B42<<8)+B43)/10";
        assert_close(eval(expr, &shift_bytes), (0x01020304_u32 as f64) / 10.0);
        // MEB 221E3B1E3D HV_AV `(((150000-[B10:B13])/100)*([B5:B6]/4))/1000`.
        let mut av_bytes = vec![0u8; 14];
        av_bytes[5..=6].copy_from_slice(&400u16.to_be_bytes());
        av_bytes[10..=13].copy_from_slice(&140000u32.to_be_bytes());
        // ((150000-140000)/100) * (400/4) / 1000 = 100 * 100 / 1000 = 10 kW.
        assert_close(
            eval("(((150000-[B10:B13])/100)*([B5:B6]/4))/1000", &av_bytes),
            10.0,
        );

        // Signed byte / signed ranges.
        // Hyundai 220105 HV_T_11 `(S21)`: 0xF6 = -10 C.
        let mut hyundai105 = [0u8; 22];
        hyundai105[21] = 0xF6;
        assert_close(eval("(S21)", &hyundai105), -10.0);
        // Toyota bZ4X 221F9A2 HV_A `[S10:S11]*0.1`: 0xFFF6 = -10 -> -1.0 A.
        let mut toyota = [0u8; 12];
        toyota[10] = 0xFF;
        toyota[11] = 0xF6;
        assert_close(eval("[S10:S11]*0.1", &toyota), -1.0);
        // Nissan Leaf ZE1 21018 HV_A `(0-[S11:S14])/1024`.
        let mut leaf = vec![0u8; 15];
        leaf[11..=14].copy_from_slice(&1024i32.to_be_bytes());
        assert_close(eval("(0-[S11:S14])/1024", &leaf), -1.0);
        leaf[11..=14].copy_from_slice(&(-1024i32).to_be_bytes());
        assert_close(eval("(0-[S11:S14])/1024", &leaf), 1.0);

        // External V value is supported like upstream firmware.
        assert_close(eval_wican_expr_with_v("V*2+B0", &[3], 5.0).unwrap(), 13.0);
        assert_close(eval_wican_expr_with_v("V+1", &[], 4.0).unwrap(), 5.0);

        // Non-trivial arithmetic with negative literal produced via 0-.
        assert_close(eval("(0-[S4:S5])/20", &[0; 6]), 0.0);
    }

    #[test]
    fn eval_malformed_expressions_error() {
        assert_protocol_err(eval_wican_expr("", &[]));
        assert_protocol_err(eval_wican_expr("   ", &[]));
        assert_protocol_err(eval_wican_expr("B", &[0]));
        assert_protocol_err(eval_wican_expr("S", &[0]));
        assert_protocol_err(eval_wican_expr("[B4:B5", &[0; 8]));
        assert_protocol_err(eval_wican_expr("[B4:B5]x", &[0; 8]));
        assert_protocol_err(eval_wican_expr("[B4]", &[0; 8]));
        assert_protocol_err(eval_wican_expr("[X4:X5]", &[0; 8]));
        assert_protocol_err(eval_wican_expr("[B5:B4]", &[0; 8]));
        // 9-byte range exceeds 64-bit storage.
        assert_protocol_err(eval_wican_expr("[B0:B8]", &[0; 16]));
        assert_protocol_err(eval_wican_expr("[B0:S1]", &[0; 8]));
        assert_protocol_err(eval_wican_expr("B4:8", &[0; 8]));
        assert_protocol_err(eval_wican_expr("B4:99", &[0; 8]));
        assert_protocol_err(eval_wican_expr("B4:", &[0; 8]));
        assert_protocol_err(eval_wican_expr("B4+", &[0; 8]));
        assert_protocol_err(eval_wican_expr("*B4", &[0; 8]));
        assert_protocol_err(eval_wican_expr("(B4", &[0; 8]));
        assert_protocol_err(eval_wican_expr("B4)", &[0; 8]));
        assert_protocol_err(eval_wican_expr("B4 B5", &[0; 8]));
        assert_protocol_err(eval_wican_expr("B4 $ B5", &[0; 8]));
        assert_protocol_err(eval_wican_expr("E4", &[0; 8]));
        // Division by zero.
        assert_protocol_err(eval_wican_expr("B4/0", &[0; 8]));
        // Out-of-range byte accesses.
        assert_protocol_err(eval_wican_expr("B4", &[0; 4]));
        assert_protocol_err(eval_wican_expr("[B3:B4]", &[0; 4]));
        assert_protocol_err(eval_wican_expr("S4", &[]));
        // Length limit.
        let huge = "B0+".repeat(200);
        assert_protocol_err(eval_wican_expr(&huge, &[1]));
        // Parsing via struct is the same path.
        assert!(WicanExpression::parse("[B3:B4]*0.25").is_ok());
        assert!(WicanExpression::parse("B3:B4").is_err());
    }

    #[test]
    fn parse_real_wican_profiles() {
        let Some(path) = data_file(WICAN_PROFILES_REL_PATH) else {
            eprintln!("skip: real WiCAN vehicle_profiles.json not present");
            return;
        };
        let profiles = load_wican_profiles(&path.to_string_lossy()).unwrap();
        let stats = profiles.stats();
        assert_eq!(stats.cars, 90);
        assert_eq!(stats.pids, 456);
        assert_eq!(stats.parameters, 1902);
        assert_eq!(stats.pid_inits, 314);
        assert_eq!(stats.cars_with_filters, 2);
        assert_eq!(stats.filters, 4);
        assert_eq!(stats.filter_parameters, 4);
        assert_eq!(stats.unique_expressions, 758);
        assert_eq!(stats.binary_sensors, 44);
        assert_eq!(stats.class_counts.get("battery"), Some(&1072));
        assert_eq!(stats.class_counts.get("temperature"), Some(&305));
        assert_eq!(stats.class_counts.get("none"), Some(&192));
        assert_eq!(stats.class_counts.get("voltage"), Some(&67));
        assert_eq!(stats.class_counts.get("distance"), Some(&63));
        assert_eq!(stats.class_counts.get("pressure"), Some(&52));
        assert_eq!(stats.class_counts.get("current"), Some(&39));
        assert_eq!(stats.class_counts.get("energy"), Some(&37));
        assert_eq!(stats.class_counts.get("power"), Some(&35));
        assert_eq!(stats.class_counts.get("speed"), Some(&12));
        assert_eq!(stats.class_counts.get("plug"), Some(&13));
        assert_eq!(stats.class_counts.get("battery_charging"), Some(&10));
        assert_eq!(stats.class_counts.len(), 16);
        assert_eq!(stats.class_counts.values().sum::<usize>(), 1906);
        assert_eq!(profiles.summary(), stats);
        assert!(stats.summary_line().contains("cars=90"));
        assert!(stats.summary_line().contains("parameters=1902"));

        let generic = profiles.find_car("AAA: Generic").unwrap();
        assert_eq!(generic.init, "ATSP6;");
        assert_eq!(generic.pids.len(), 10);
        assert_eq!(generic.pids[0].pid, "010C1");
        assert_eq!(generic.pids[0].parameters.len(), 1);
        let rpm = &generic.pids[0].parameters[0];
        assert_eq!(rpm.name, "ENGINE_RPM");
        assert_eq!(rpm.expression, "[B3:B4]*0.25");
        assert_eq!(rpm.unit, "RPM");
        assert_eq!(rpm.class, "frequency");
        assert_eq!(rpm.min, None);
        assert_eq!(rpm.max, None);
        assert_eq!(rpm.sensor_type, None);
        assert_close(rpm.eval(&[0x04, 0x41, 0x0C, 0x0C, 0x30]).unwrap(), 780.0);
        assert!(rpm.expression_parsed().is_ok());

        // BYD Atto 3 profile.
        let byd = profiles.find_car("BYD: Atto 3").unwrap();
        assert_eq!(
            byd.init,
            "ATAT1;ATST96;ATSH7E7;ATFCSH7E7;ATFCSD300000;ATFCSM1;"
        );
        assert_eq!(byd.pids.len(), 3);
        assert_eq!(byd.filters.len(), 0);
        let byd_pids: Vec<&str> =
            byd.pids.iter().map(|p| p.pid.as_str()).collect();
        assert_eq!(byd_pids, vec!["221FFC1", "220008", "220032"]);
        let soc = &byd.pids[0].parameters[0];
        assert_eq!(soc.name, "SOC");
        assert_eq!(soc.expression, "((B5*256)+B4)/100");
        assert_eq!(soc.min, Some(0.0));
        assert_eq!(soc.max, Some(100.0));
        assert_close(soc.eval(&[0x05, 0x62, 0x1F, 0xFC, 0x10, 0x27]).unwrap(), 100.0);
        assert!(soc.in_range(100.0));
        assert!(!soc.in_range(100.01));
        let hv_v = &byd.pids[1].parameters[0];
        assert_eq!(hv_v.expression, "[B4:B5]");
        assert_close(hv_v.eval(&[0x05, 0x62, 0x00, 0x08, 0x01, 0x4D]).unwrap(), 333.0);
        let temp = &byd.pids[2].parameters[0];
        assert_eq!(temp.expression, "B4-40");
        assert_eq!(temp.unit, "°C");
        assert_eq!(temp.min, Some(-40.0));
        assert_eq!(temp.max, Some(80.0));

        // MG: MG5/Marvel/ZS profile.
        let mg = profiles.find_car("MG: MG5/Marvel/ZS").unwrap();
        assert_eq!(mg.init, "ATSP6;ATST64;");
        assert_eq!(mg.pids.len(), 4);
        assert_eq!(mg.pids[0].pid, "22B0461");
        assert_eq!(mg.pids[0].pid_init.as_deref(), Some("ATSH7E5;ATCRA7ED;"));
        assert_eq!(
            mg.pids[0].parameters[0].expression,
            "[B4:B5]*1.035/10"
        );
        assert_eq!(mg.pids[3].pid, "22B042");
        assert_eq!(mg.pids[3].parameters[0].expression, "[B4:B5]*0.25");

        // VW/Audi MEB profile.
        let meb = profiles.find_car("Audi: EV MEB").unwrap();
        assert_eq!(meb.init, "ATAT1;ATST96;");
        assert_eq!(meb.pids.len(), 13);
        assert_eq!(meb.pids.iter().map(|p| p.parameters.len()).sum::<usize>(), 14);
        assert_eq!(meb.pids[0].pid, "22028C");
        assert_eq!(
            meb.pids[0].pid_init.as_deref(),
            Some("ATSP7;ATCP17;ATSHFC007B;ATFCSH17FC007B;ATCRA17FE007B;")
        );
        let meb_soc = &meb.pids[0].parameters[0];
        assert_eq!(meb_soc.name, "SOC");
        assert_eq!(meb_soc.expression, "(B4/2.5)");
        assert_eq!(meb.pids[0].parameters[1].name, "SOC_D");
        assert_eq!(meb.pids[0].parameters[1].expression, "(((B4*20.4)/46)-6.4)");
        let meb_filter = meb.pids.iter().find(|p| p.pid == "227448").unwrap();
        assert_eq!(meb_filter.parameters[0].expression, "B4:2");
        assert_eq!(
            meb_filter.parameters[0].sensor_type.as_deref(),
            Some("binary_sensor")
        );

        // Filters present in two cars: Chevrolet Volt/Ampera + Nissan Leaf ZE1.
        let volt = profiles.find_car("Chevrolet: Volt/Ampera").unwrap();
        assert_eq!(volt.filters.len(), 1);
        let vf = &volt.filters[0];
        assert_eq!(vf.frame_id, "0x120");
        assert_eq!(vf.monitor_ms, Some(2000));
        assert_eq!(vf.period_ms, Some(60000));
        assert_eq!(vf.parameters[0].name, "ODOMETER");
        assert_eq!(vf.parameters[0].expression, "[B0:B3]/64");
        let leaf = profiles.find_car("Nissan: Leaf ZE1 (2018-)").unwrap();
        assert_eq!(leaf.filters.len(), 3);
        let frame_ids: Vec<&str> =
            leaf.filters.iter().map(|f| f.frame_id.as_str()).collect();
        assert_eq!(frame_ids, vec!["0x284", "0x1DA", "0x5C5"]);
        assert_eq!(leaf.filters[1].parameters[0].name, "DM_F_RPM");
        assert_eq!(leaf.filters[1].parameters[0].expression, "[S4:S5]/2");
        assert_eq!(leaf.filters[1].parameters[0].min, Some(-10100.0));
        assert_eq!(leaf.filters[1].parameters[0].max, Some(10100.0));
        assert_eq!(leaf.filters[2].parameters[0].expression, "[B1:B3]");

        // Every expression present in the real file parses and evaluates on a
        // fixed 256-byte zeroed buffer (all denominators are constants).
        let zeroes = vec![0u8; 256];
        let mut parsed = 0usize;
        for car in &profiles.cars {
            for pid in &car.pids {
                for param in &pid.parameters {
                    assert!(
                        WicanExpression::parse(&param.expression).is_ok(),
                        "parse failed for {:?} / {:?} / {:?}: {}",
                        car.car_model,
                        pid.pid,
                        param.name,
                        param.expression
                    );
                    assert!(
                        param.eval(&zeroes).is_ok(),
                        "eval failed for {:?} / {:?} / {:?}: {}",
                        car.car_model,
                        pid.pid,
                        param.name,
                        param.expression
                    );
                    parsed += 1;
                }
            }
        }
        assert_eq!(parsed, 1902);
    }

    #[test]
    fn search_profiles_smoke() {
        let Some(path) = data_file(WICAN_PROFILES_REL_PATH) else {
            eprintln!("skip: real WiCAN vehicle_profiles.json not present");
            return;
        };
        let profiles = load_wican_profiles(&path.to_string_lossy()).unwrap();

        let atto = profiles.search_profiles("Atto 3");
        assert_eq!(atto.len(), 9);
        assert!(atto.iter().any(|m| m.car_model == "BYD: Atto 3"));
        assert!(atto
            .iter()
            .any(|m| m.car_model.starts_with("BYD: Atto 2/Atto 3") && m.pid == "221FFC"));
        assert!(atto.iter().all(|m| m.frame_id.is_none()));

        let pid_hits = search_profiles(&profiles, "221FFC");
        assert_eq!(pid_hits.len(), 4);
        assert_eq!(pid_hits[0].pid, "221FFC");
        assert_eq!(pid_hits[0].name, "SOC");
        assert!(pid_hits
            .iter()
            .any(|m| m.car_model == "BYD: Atto 3" && m.pid == "221FFC1"));

        let temp_hits = profiles.search_profiles("BATT_TEMP");
        assert_eq!(temp_hits.len(), 14);

        let meb_hits = profiles.search_profiles("MEB");
        assert_eq!(meb_hits.len(), 14);
        assert!(meb_hits.iter().all(|m| m.car_model.contains("EV MEB")));

        // Filter hits carry frame_id.
        let odometer = profiles.search_profiles("0x1da");
        assert_eq!(odometer.len(), 1);
        assert_eq!(odometer[0].frame_id.as_deref(), Some("0x1DA"));
        assert_eq!(odometer[0].name, "DM_F_RPM");

        // Empty filter returns all PID + filter parameters.
        assert_eq!(profiles.search_profiles("").len(), 1902 + 4);
        assert!(profiles.search_profiles("no-such-profile-xyz").is_empty());
        assert!(profiles.find_car("no-such-car").is_none());
    }

    #[test]
    fn malformed_profile_inputs_error() {
        assert!(parse_wican_profiles("").is_err());
        assert!(parse_wican_profiles("{").is_err());
        assert!(parse_wican_profiles("[]").is_err());
        assert!(parse_wican_profiles("{}").is_err());
        assert!(parse_wican_profiles(r#"{"cars":{}}"#).is_err());
        assert!(parse_wican_profiles(r#"{"cars":[42]}"#).is_err());
        assert!(parse_wican_profiles(r#"{"cars":[{"init":"ATSP6;","pids":[]}]}"#).is_err());
        assert!(parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":{}}]}"#
        )
        .is_err());
        assert!(parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":[{"parameters":[]}]}]}"#
        )
        .is_err());
        assert!(parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":[{"pid":"010C1"}]}]}"#
        )
        .is_err());
        assert!(parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":[{"pid":"010C1","parameters":[{"name":"RPM"}]}]}]}"#
        )
        .is_err());
        assert!(parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":[{"pid":"010C1","parameters":[{"name":"RPM","expression":"B3","min":"abc"}]}]}]}"#
        )
        .is_err());
        assert!(parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":[{"pid":"010C1","parameters":[{"name":"RPM","expression":"B3","min":true}]}]}]}"#
        )
        .is_err());
        assert!(parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":[],"filters":{}}]}"#
        )
        .is_err());
        assert!(parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":[],"filters":[{"monitor_ms":100,"parameters":[]}]}]}"#
        )
        .is_err());
        assert!(parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":[],"filters":[{"frame_id":"0x120","parameters":{}}]}]}"#
        )
        .is_err());
        assert!(parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":[],"filters":[{"frame_id":"0x120","monitor_ms":1.5,"parameters":[]}]}]}"#
        )
        .is_err());

        // Valid minimal profile with a PID and a CAN filter + numeric frame_id.
        let ok = parse_wican_profiles(
            r#"{"cars":[{"car_model":"X","init":"ATSP6;","pids":[{"pid":"010C1","parameters":[{"name":"RPM","expression":"[B3:B4]*0.25","unit":"RPM","class":"frequency"}]}],"filters":[{"frame_id":288,"monitor_ms":500,"parameters":[{"name":"SPEED","expression":"B0","unit":"km/h","class":"speed"}]}]}]}"#,
        )
        .unwrap();
        let stats = ok.stats();
        assert_eq!(stats.cars, 1);
        assert_eq!(stats.pids, 1);
        assert_eq!(stats.parameters, 1);
        assert_eq!(stats.filters, 1);
        assert_eq!(stats.filter_parameters, 1);
        assert_eq!(stats.unique_expressions, 2);
        assert_eq!(ok.cars[0].filters[0].frame_id, "0x120");
        // Empty cars array is structurally valid.
        let empty = parse_wican_profiles(r#"{"cars":[]}"#).unwrap();
        assert_eq!(empty.stats(), WicanStats::default());
        assert!(empty.find_car("anything").is_none());
        assert!(empty.search_profiles("x").is_empty());
    }

    #[test]
    fn mg_ev_csv_catalog_real_data() {
        let Some(dir) = data_file(MG_EV_PID_DIR_REL_PATH) else {
            eprintln!("skip: real MG EV PID CSV directory not present");
            return;
        };
        let catalog = load_ev_pid_csv_dir(&dir.to_string_lossy()).unwrap();
        assert_eq!(catalog.files, 4);
        assert_eq!(catalog.total_rows, 201);
        assert_eq!(catalog.unique_names, 201);
        let paths: Vec<&str> = catalog.entries.iter().map(|e| e.rel_path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "extendedpids/MG ZS EV (Imperial).csv",
                "extendedpids/MG ZS EV.csv",
                "extendedpids/MG5 EV.csv",
                "extendedpids/extra/ZS_EV 104PIDS_Fixed.csv",
            ]
        );
        let row_counts: Vec<(&str, usize)> = catalog
            .entries
            .iter()
            .map(|e| (e.rel_path.as_str(), e.rows.len()))
            .collect();
        assert_eq!(
            row_counts,
            vec![
                ("extendedpids/MG ZS EV (Imperial).csv", 0),
                ("extendedpids/MG ZS EV.csv", 101),
                ("extendedpids/MG5 EV.csv", 7),
                ("extendedpids/extra/ZS_EV 104PIDS_Fixed.csv", 93),
            ]
        );

        let zs = catalog.file("extendedpids/MG ZS EV.csv").unwrap();
        let first = &zs.rows[0];
        assert_eq!(first.name, "MG DC Bus Voltage");
        assert_eq!(first.short_name, "DC Bus Volts");
        assert_eq!(first.mode_and_pid, "0x22b041");
        assert_eq!(first.equation, "INT16(A:B) * 0.25");
        assert_eq!(first.min, Some(0.0));
        assert_eq!(first.max, Some(456.0));
        assert_eq!(first.units, "V");
        assert_eq!(first.header, "781");
        assert!(!first.eval_ok());

        let batt_temp = zs
            .rows
            .iter()
            .find(|r| r.name == "MG HV Battery Temp")
            .unwrap();
        assert_eq!(batt_temp.mode_and_pid, "0x22b056");
        assert_eq!(batt_temp.equation, "(A/2)-40");
        assert_eq!(batt_temp.units, "c");
        assert!(batt_temp.eval_ok());

        let mg5 = catalog.file("extendedpids/MG5 EV.csv").unwrap();
        assert_eq!(mg5.rows[0].name, "Z_MG_SoC_RAW");
        assert_eq!(mg5.rows[0].mode_and_pid, "22B046");
        assert_eq!(
            mg5.rows[0].equation,
            "((A*256)+B)*(sqrt(B)/sqrt(B))*0.1"
        );
        assert_eq!(mg5.rows[0].units, "%");

        let zs_fixed = catalog
            .file("extendedpids/extra/ZS_EV 104PIDS_Fixed.csv")
            .unwrap();
        assert_eq!(zs_fixed.rows[0].name, "..eZS Air Comp");
        assert_eq!(zs_fixed.rows[0].mode_and_pid, "0x22bb01");
        assert_eq!(zs_fixed.rows[0].equation, "INT16(A:B)/100");
        assert_eq!(zs_fixed.rows[0].units, "kW");
        assert_eq!(zs_fixed.rows[0].header, "7E3");

        // Exact derived stats from the real files.
        let eval_ok = catalog.all_rows().filter(|r| r.eval_ok()).count();
        assert_eq!(catalog.evaluable_equations, eval_ok);
        assert_eq!(eval_ok, 71);
        // `A*4` row from the ZS_EV 104PIDS_Fixed.csv data: 50 * 4 = 200 kPa.
        let simple = catalog
            .all_rows()
            .find(|r| r.equation == "A*4")
            .expect("A*4 row present in ZS_EV 104PIDS_Fixed.csv");
        assert_eq!(simple.eval_bytes(&[50]).unwrap(), 200.0);

        // Single-file loader alias.
        let single = load_mg_pid_csv(
            &dir.join("extendedpids/MG5 EV.csv").to_string_lossy(),
        )
        .unwrap();
        assert_eq!(single.len(), 7);
        assert!(load_torque_pid_csv_file("/no-such-file.csv").is_err());
        assert!(load_ev_pid_csv_dir("/no-such-dir").is_err());

        // Malformed CSV file inside a temporary directory errors with path.
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-wican-csv-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("bad.csv"), "Name,ShortName,ModeAndPID,Equation\n\"bad,x,2101,(A)\n")
            .unwrap();
        std::fs::write(tmp.join("notes.txt"), "ignored").unwrap();
        let err = load_ev_pid_csv_dir(&tmp.to_string_lossy()).unwrap_err();
        match err {
            Error::Protocol(msg) => assert!(msg.contains("bad.csv"), "{msg}"),
            other => panic!("expected protocol error, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn mgzsev_uk_torque_csv_real_data() {
        let Some(dir) = data_file(MGZSEV_UK_PID_DIR_REL_PATH) else {
            eprintln!("skip: real MGZSEV UK PID CSV directory not present");
            return;
        };
        let catalog = load_ev_pid_csv_dir(&dir.to_string_lossy()).unwrap();
        assert_eq!(catalog.files, 2);
        assert_eq!(catalog.total_rows, 55);
        // Ver 3a repeats the Ver 2a PIDs plus nine more, so 32 unique names.
        assert_eq!(catalog.unique_names, 32);
        let counts: Vec<(&str, usize)> = catalog
            .entries
            .iter()
            .map(|e| (e.rel_path.as_str(), e.rows.len()))
            .collect();
        assert_eq!(
            counts,
            vec![
                ("MGZSEV PIDs Ver 3a.csv", 32),
                ("MGZSEV PIDs Ver2a.csv", 23),
            ]
        );
        let v3 = catalog.file("MGZSEV PIDs Ver 3a.csv").unwrap();
        let first = &v3.rows[0];
        assert_eq!(first.name, "MGZSEV_HV_Current");
        assert_eq!(first.short_name, "Current");
        assert_eq!(first.mode_and_pid, "0x22b043");
        assert_eq!(first.equation, "(INT16(A:B)-40000)/40");
        assert_eq!(first.min, Some(-100.0));
        assert_eq!(first.max, Some(100.0));
        assert_eq!(first.units, "A");
        assert_eq!(first.header, "781");

        let tp = v3
            .rows
            .iter()
            .find(|r| r.name == "MGZSEV_Tyre_Pressure_Front_Left")
            .unwrap();
        assert_eq!(tp.mode_and_pid, "0x22b001");
        assert_eq!(tp.equation, "A*4");
        assert_eq!(tp.units, "kPa");
        assert_eq!(tp.header, "724");
        assert!(tp.eval_ok());
        assert_eq!(tp.eval_bytes(&[50]).unwrap(), 200.0);

        let v2 = catalog.file("MGZSEV PIDs Ver2a.csv").unwrap();
        assert_eq!(v2.rows[0].name, "MGZSEV_HV_Current");
        assert_eq!(v2.rows[0].mode_and_pid, "0x22b043");
        assert_eq!(v2.rows[0].equation, "(INT16(A:B)-40000)/40");

        let eval_ok = catalog.all_rows().filter(|r| r.eval_ok()).count();
        assert_eq!(catalog.evaluable_equations, eval_ok);
        assert_eq!(eval_ok, 14);
        // Ver 3a includes the simple evaluable `A*4` tyre pressure row.
        let any_eval = catalog
            .all_rows()
            .find(|r| r.eval_ok() && r.equation == "A*4");
        assert!(any_eval.is_some());
    }

    #[test]
    fn byd_pid_readme_real_data() {
        let Some(path) = data_file(BYD_PID_README_REL_PATH) else {
            eprintln!("skip: real BYD PID README not present");
            return;
        };
        let entries = load_byd_pid_readme(&path.to_string_lossy()).unwrap();
        assert_eq!(entries.len(), 16);
        let unique_pids: BTreeSet<&str> = entries.iter().map(|e| e.pid.as_str()).collect();
        assert_eq!(unique_pids.len(), 16);
        let with_expr: Vec<&BydPidEntry> =
            entries.iter().filter(|e| e.has_expression()).collect();
        assert_eq!(with_expr.len(), 7);

        let first = &entries[0];
        assert_eq!(first.model, "Atto 3, Dolphin");
        assert_eq!(first.years, "2023-2025");
        assert_eq!(first.name, "SoC");
        assert_eq!(first.pid, "221FFC1");
        assert_eq!(first.class, "Battery");
        assert_eq!(first.unit, "%");
        assert_eq!(first.min, Some(0.0));
        assert_eq!(first.max, Some(100.0));
        assert_eq!(first.expression, "((B5*256)+B4)/100");
        assert_eq!(first.remarks, "confirmed working");
        assert_close(
            first.eval(&[0x05, 0x62, 0x1F, 0xFC, 0x10, 0x27]).unwrap(),
            100.0,
        );

        let temp = entries
            .iter()
            .find(|e| e.name == "BATT_TEMP")
            .unwrap();
        assert_eq!(temp.pid, "220032");
        assert_eq!(temp.expression, "B4-40");
        assert_eq!(temp.min, Some(-40.0));
        assert_eq!(temp.max, Some(80.0));

        let unknown = entries
            .iter()
            .find(|e| e.name == "MAX_DISCHARGE_POWER")
            .unwrap();
        assert_eq!(unknown.pid, "22000E");
        assert!(!unknown.has_expression());
        assert_eq!(unknown.min, None);
        assert_eq!(unknown.max, None);
        assert_eq!(unknown.remarks, "to be investigated");
        assert!(unknown.eval(&[0; 8]).is_err());

        // Six of the seven non-empty README expressions use WiCAN B<n>
        // byte syntax and parse; CURRENT uses Torque-style A/B variables
        // (`((A + B*256) - 5000) / 10`) and is rejected as a WiCAN expression.
        let mut parseable = 0usize;
        let mut rejected = Vec::new();
        for entry in &with_expr {
            match WicanExpression::parse(&entry.expression) {
                Ok(_) => parseable += 1,
                Err(_) => rejected.push(entry.name.as_str()),
            }
        }
        assert_eq!(parseable, 6);
        assert_eq!(rejected, vec!["CURRENT"]);
        // Notes are preserved honestly without inventing verification flags.
        assert_eq!(
            entries
                .iter()
                .find(|e| e.name == "VOLTAGE")
                .unwrap()
                .remarks,
            "needs confirmation"
        );
        assert_eq!(
            entries
                .iter()
                .find(|e| e.name == "CURRENT")
                .unwrap()
                .remarks,
            "working"
        );

        assert!(parse_byd_pid_readme("# no table here\n").is_err());
        assert!(load_byd_pid_readme("/no-such-byd-readme.md").is_err());
        let empty_table = parse_byd_pid_readme(
            "|Model|Year(s)|Name|Description|PID #|Class|Unit|Min|Max|Expression|Init|Remarks|\n|-|-|-|-|-|-|-|-|-|-|-|-|\n",
        )
        .unwrap();
        assert!(empty_table.is_empty());
    }

    #[test]
    fn simulator_smoke_grounded_wican_ev_profiles() {
        // Grounded from data/global/meatpi-wican-fw/vehicle_profiles.json:
        // - BYD: Atto 3 init `ATSH7E7;`, PID `221FFC1` => DID 0x1FFC.
        //   ISO 15765-4 physical OBD requests 7E0..7E7 answer at +8 (see
        //   data/ev/caruspex/renault-ecus.csv comment).
        // - MG: MG5/Marvel/ZS pid_init `ATSH7E5;ATCRA7ED;` PID `22B042`
        //   => tx 0x7E5, rx 0x7ED, DID 0xB042.
        // - Audi/VW MEB pid_init `ATSHFC007B;...;ATCRA17FE007B;` PID `22028C`
        //   => tx 0xFC007B, rx 0x17FE007B, DID 0x028C.
        let byd = simulate_read_did(0x7E7, 0x7E8, 0x1FFC).unwrap();
        assert_eq!(byd, vec![0x01]);
        let mg = simulate_read_did(0x7E5, 0x7ED, 0xB042).unwrap();
        assert_eq!(mg, vec![0x01]);
        let vw = simulate_read_did(0xFC007B, 0x17FE007B, 0x028C).unwrap();
        assert_eq!(vw, vec![0x01]);

        // Explicit ImportedTransport + UdsClient round-trip for the VW MEB
        // extended-ID ECU, using the same grounded tx/rx/DID.
        let db_json = r#"{
            "endian": "Big",
            "ecuname": "WICAN_MEB",
            "obd": {"protocol": "CAN", "send_id": "FC007B", "recv_id": "17FE007B"},
            "devices": [],
            "requests": [
                {
                    "name": "ReadMebSoc",
                    "sentbytes": "22 02 8C",
                    "receivebyte_dataitems": {"Value": {"firstbyte": 3}}
                }
            ],
            "data": {"Value": {"bitscount": 8, "bytescount": 1}}
        }"#;
        let db = EcuDatabase::parse_json(db_json).unwrap();
        let mut transport = ImportedTransport::new(db);
        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
        client.set_response_id(0xFC007B, 0x17FE007B);
        let record = client.read_did(0xFC007B, 0x028C).unwrap();
        assert_eq!(record, vec![0x01]);

        // Unknown DID on the same grounded ECU yields NRC 0x31 from the
        // imported simulator (not a panic or fabricated value).
        let err = client.read_did(0xFC007B, 0x2AB6).unwrap_err();
        match err {
            Error::Nrc { service, code } => {
                assert_eq!(service, 0x22);
                assert_eq!(code, 0x31);
            }
            // SafetyMode::Simulation allows 0x22; an NRC is expected.
            other => panic!("expected NRC 0x31, got {other:?}"),
        }

        // Evaluate the grounded profile expressions against full UDS
        // response buffers for those DIDs (PCI byte + 62 DID + data bytes).
        let Some(path) = data_file(WICAN_PROFILES_REL_PATH) else {
            eprintln!("skip: real WiCAN vehicle_profiles.json not present");
            return;
        };
        let profiles = load_wican_profiles(&path.to_string_lossy()).unwrap();
        let byd_profile = profiles.find_car("BYD: Atto 3").unwrap();
        let byd_soc = &byd_profile.pids[0].parameters[0];
        assert_eq!(byd_soc.name, "SOC");
        assert_close(
            byd_soc
                .eval(&[0x05, 0x62, 0x1F, 0xFC, 0x10, 0x27])
                .unwrap(),
            100.0,
        );
        let mg_profile = profiles.find_car("MG: MG5/Marvel/ZS").unwrap();
        let mg_hv = &mg_profile
            .pids
            .iter()
            .find(|p| p.pid == "22B042")
            .unwrap()
            .parameters[0];
        assert_eq!(mg_hv.name, "HV_V");
        assert_close(
            mg_hv.eval(&[0x05, 0x62, 0xB0, 0x42, 0x05, 0xDC]).unwrap(),
            375.0,
        );
        let meb_profile = profiles.find_car("Audi: EV MEB").unwrap();
        let meb_soc = &meb_profile
            .pids
            .iter()
            .find(|p| p.pid == "22028C")
            .unwrap()
            .parameters[0];
        assert_eq!(meb_soc.name, "SOC");
        assert_close(
            meb_soc.eval(&[0x05, 0x62, 0x02, 0x8C, 0xFA, 0x00]).unwrap(),
            100.0,
        );
    }
}
