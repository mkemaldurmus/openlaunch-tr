//! Minimal read-only DBC (CAN database) parser and frame decoder.
//!
//! This module understands the subset of Vector DBC needed to decode CAN
//! frames (for example from SocketCAN) into named, scaled signals. It only
//! parses `BO_` (message) and `SG_` (signal) lines and ignores every other
//! DBC statement (`VERSION`, `NS_`, `BS_`, `CM_`, `BA_`, `BA_DEF_`, `VAL_`,
//! `SIG_VALTYPE_`, ...). It is strictly read-only: there is no encoder or
//! transmit path.
//!
//! # Bit numbering convention
//!
//! `start_bit` uses standard DBC absolute bit numbering: bit `pos` lives in
//! byte `pos / 8` at bit index `pos % 8`, where bit index 0 is the LSB and
//! bit index 7 is the MSB of that byte.
//!
//! * **Little-endian (Intel, `@0`)**: `start_bit` is the LSB of the signal.
//!   Raw bit `i` is taken from `pos = start_bit + i`, so the signal grows
//!   toward higher bit positions (and higher bytes).
//! * **Big-endian (Motorola, `@1`)**: `start_bit` is the MSB of the signal
//!   as written in the DBC. Bits are consumed MSB-first: from bit index `b`
//!   in a byte the walk moves to `b - 1`; after bit index 0 it jumps to bit
//!   index 7 of the next byte (`pos + 15`). For example a 16-bit Motorola
//!   signal in bytes 0..2 is written `7|16@1+`, and with payload
//!   `[0x12, 0x34]` it decodes to `0x1234`.
//!
//! # Decoding
//!
//! [`DbcMessage::decode`] extracts each signal in declaration order and
//! returns one [`DbcReading`] per signal. The raw value is sign-extended
//! when the signal is signed, and `value = raw * scale + offset`. `text`
//! is a display string rounded to three decimals with trailing zeros
//! removed, suffixed with `" <unit>"` when the unit is non-empty.

use crate::transport::{Error, Result};

/// One signal definition (`SG_`) inside a DBC message.
#[derive(Clone, Debug, PartialEq)]
pub struct DbcSignal {
    pub name: String,
    pub start_bit: usize,
    pub length: usize,
    pub little_endian: bool,
    pub signed: bool,
    pub scale: f64,
    pub offset: f64,
    pub min: f64,
    pub max: f64,
    pub unit: String,
    pub receivers: Vec<String>,
}

/// One message definition (`BO_`) and its signals.
#[derive(Clone, Debug, PartialEq)]
pub struct DbcMessage {
    /// Frame id with the extended-message flag bit stripped.
    pub id: u32,
    /// True when the DBC id had bit 31 (`0x8000_0000`) set (29-bit CAN id).
    pub extended: bool,
    pub name: String,
    pub dlc: usize,
    pub sender: String,
    pub signals: Vec<DbcSignal>,
}

/// A parsed DBC database.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DbcDatabase {
    pub messages: Vec<DbcMessage>,
}

impl DbcDatabase {
    /// Parse the read-only subset of a DBC file.
    ///
    /// Recognised lines (leading whitespace allowed):
    ///
    /// * `BO_ <id> <name>: <dlc> <sender>`
    /// * `SG_ <name> [mux] : <start>|<len>@<byte_order><sign> (<scale>,<offset>) [<min>|<max>] "<unit>" <receivers>`
    ///
    /// `byte_order` is `0` for little-endian (Intel) or `1` for big-endian
    /// (Motorola); `sign` is `+` for unsigned or `-` for signed. An optional
    /// multiplexer token (`m0`, `M`, `m0M`, ...) between the signal name and
    /// `:` is skipped. Every other line and `//` comments are ignored, and
    /// `SG_` lines attach to the most recent `BO_` message.
    ///
    /// Malformed `BO_`/`SG_` lines, bad numbers, invalid signal lengths,
    /// invalid byte-order/sign characters and `SG_` lines before any `BO_`
    /// return [`Error::Protocol`].
    pub fn parse(input: &str) -> Result<Self> {
        Self::parse_impl(input, true)
    }

    /// Parse real-world community DBC files leniently.
    ///
    /// Vendor/community files occasionally contain a single unsupported
    /// signal (for example a 128-bit field this decoder cannot represent)
    /// next to hundreds of valid signals.  Lenient mode keeps every valid
    /// `BO_`/`SG_` definition but skips an individual malformed/unsupported
    /// `SG_` line instead of failing the whole file.  Malformed `BO_` lines
    /// still return an explicit error.
    pub fn parse_lenient(input: &str) -> Result<Self> {
        Self::parse_impl(input, false)
    }

    fn parse_impl(input: &str, strict: bool) -> Result<Self> {
        let mut db = DbcDatabase::default();
        let mut current_message: Option<usize> = None;

        for (index, raw_line) in input.lines().enumerate() {
            let line_no = index + 1;
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            if let Some(rest) = line.strip_prefix("BO_") {
                // `BO_TX_BU_` (transmitter list) is not a message definition.
                if rest.chars().next().is_some_and(|c| !c.is_whitespace()) {
                    continue;
                }
                let message = parse_bo_line(rest, line_no)?;
                db.messages.push(message);
                current_message = Some(db.messages.len() - 1);
            } else if let Some(rest) = line.strip_prefix("SG_") {
                // `SG_MUL_VAL_` (multiplexer range) is not a signal definition.
                if rest.chars().next().is_some_and(|c| !c.is_whitespace()) {
                    continue;
                }
                let msg_index = current_message
                    .ok_or_else(|| line_err(line_no, "SG_ signal appears before any BO_ message"))?;
                match parse_sg_line(rest, line_no) {
                    Ok(signal) => db.messages[msg_index].signals.push(signal),
                    Err(err) if !strict => {
                        // Community DBCs may carry >64-bit or otherwise
                        // unsupported signal definitions; keep the rest of
                        // the file usable rather than discarding it.
                        let _ = err;
                    }
                    Err(err) => return Err(err),
                }
            }
            // All other statements (VERSION, NS_, BS_, CM_, BA_, VAL_, ...)
            // are ignored; `SG_` still attaches to the most recent `BO_`.
        }
        Ok(db)
    }

    /// Find a message by its frame id (extended flag already stripped).
    pub fn message_by_id(&self, id: u32) -> Option<&DbcMessage> {
        self.messages.iter().find(|message| message.id == id)
    }

    /// Find a message by its DBC name (exact, case-sensitive match).
    pub fn message_by_name(&self, name: &str) -> Option<&DbcMessage> {
        self.messages.iter().find(|message| message.name == name)
    }
}

/// One decoded signal value from a CAN payload.
#[derive(Clone, Debug, PartialEq)]
pub struct DbcReading {
    pub name: String,
    /// Raw extracted value, sign-extended for signed signals.
    pub raw: i64,
    /// Physical value: `raw * scale + offset`.
    pub value: f64,
    pub unit: String,
    /// Display text: rounded value plus `" <unit>"` when the unit is set.
    pub text: String,
}

impl DbcMessage {
    /// Decode a payload; returns one reading per signal in declaration order.
    ///
    /// Errors with [`Error::Protocol`] if a signal needs more bytes than
    /// `data` provides (or if a signal definition has an invalid length).
    pub fn decode(&self, data: &[u8]) -> Result<Vec<DbcReading>> {
        let mut readings = Vec::with_capacity(self.signals.len());
        for signal in &self.signals {
            let raw = extract_raw(signal, data).map_err(|message| {
                Error::Protocol(format!(
                    "DBC message '{}' signal '{}': {message}",
                    self.name, signal.name
                ))
            })?;
            let value = raw as f64 * signal.scale + signal.offset;
            let text = if signal.unit.is_empty() {
                fmt_value(value)
            } else {
                format!("{} {}", fmt_value(value), signal.unit)
            };
            readings.push(DbcReading {
                name: signal.name.clone(),
                raw,
                value,
                unit: signal.unit.clone(),
                text,
            });
        }
        Ok(readings)
    }
}

fn line_err(line_no: usize, message: impl Into<String>) -> Error {
    Error::Protocol(format!("DBC line {line_no}: {}", message.into()))
}

/// Split off the first whitespace-delimited token, trimming leading spaces.
fn split_first_token(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    if text.is_empty() {
        return None;
    }
    match text.find(char::is_whitespace) {
        Some(end) => Some((&text[..end], &text[end..])),
        None => Some((text, "")),
    }
}

fn parse_bo_line(rest: &str, line_no: usize) -> Result<DbcMessage> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Err(line_err(
            line_no,
            "malformed BO_ line: expected '<id> <name>: <dlc> <sender>'",
        ));
    }
    let (id_token, after_id) = split_first_token(rest)
        .ok_or_else(|| line_err(line_no, "malformed BO_ line: missing message id"))?;
    let raw_id: u32 = id_token.parse().map_err(|_| {
        line_err(
            line_no,
            format!("malformed BO_ line: invalid message id '{id_token}'"),
        )
    })?;

    let (name_part, after_colon) = after_id.split_once(':').ok_or_else(|| {
        line_err(
            line_no,
            "malformed BO_ line: missing ':' after message name",
        )
    })?;
    let name = name_part.trim();
    if name.is_empty() || name.split_whitespace().count() != 1 {
        return Err(line_err(
            line_no,
            format!("malformed BO_ line: invalid message name '{name}'"),
        ));
    }

    let (dlc_token, after_dlc) = split_first_token(after_colon)
        .ok_or_else(|| line_err(line_no, "malformed BO_ line: missing DLC"))?;
    let dlc: usize = dlc_token.parse().map_err(|_| {
        line_err(
            line_no,
            format!("malformed BO_ line: invalid DLC '{dlc_token}'"),
        )
    })?;

    let sender = after_dlc.trim();
    if sender.is_empty() || sender.split_whitespace().count() != 1 {
        return Err(line_err(
            line_no,
            format!(
                "malformed BO_ line: expected a single sender name, found '{sender}'"
            ),
        ));
    }

    let (id, extended) = if raw_id & 0x8000_0000 != 0 {
        (raw_id & 0x7FFF_FFFF, true)
    } else {
        (raw_id, false)
    };

    Ok(DbcMessage {
        id,
        extended,
        name: name.to_string(),
        dlc,
        sender: sender.to_string(),
        signals: Vec::new(),
    })
}

fn parse_sg_line(rest: &str, line_no: usize) -> Result<DbcSignal> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Err(line_err(
            line_no,
            "malformed SG_ line: expected '<name> [mux] : <start>|<len>@<byte_order><sign> ...'",
        ));
    }
    let (header, layout) = rest.split_once(':').ok_or_else(|| {
        line_err(
            line_no,
            "malformed SG_ line: missing ':' after signal name",
        )
    })?;

    let mut header_tokens = header.split_whitespace();
    let name = header_tokens
        .next()
        .ok_or_else(|| line_err(line_no, "malformed SG_ line: missing signal name"))?;
    // Any remaining header tokens are optional multiplexer markers (`m0`,
    // `M`, `m0M`, ...). They are skipped; only plain value signals are
    // decoded by this read-only module.

    let mut cur = Cursor::new(layout.trim());

    let bit_spec = cur.take_token();
    if bit_spec.is_empty() {
        return Err(line_err(
            line_no,
            format!("malformed SG_ line for signal '{name}': missing bit layout"),
        ));
    }
    let (start_token, after_start) = bit_spec.split_once('|').ok_or_else(|| {
        line_err(
            line_no,
            format!("malformed bit layout '{bit_spec}' in signal '{name}': missing '|'"),
        )
    })?;
    let (len_token, after_len) = after_start.split_once('@').ok_or_else(|| {
        line_err(
            line_no,
            format!("malformed bit layout '{bit_spec}' in signal '{name}': missing '@'"),
        )
    })?;

    let start_bit: usize = start_token.parse().map_err(|_| {
        line_err(
            line_no,
            format!("invalid start bit '{start_token}' in signal '{name}'"),
        )
    })?;
    let length: usize = len_token.parse().map_err(|_| {
        line_err(
            line_no,
            format!("invalid length '{len_token}' in signal '{name}'"),
        )
    })?;
    // Scalar CAN signals are 1..=64 bits. Some vendor/tool DBC files also
    // declare byte-array fields longer than 64 bits (e.g. a 128-bit
    // `calculation_method` block); accept byte-aligned arrays up to 512 bits
    // so the rest of the database remains usable. Decoding such a wide field
    // still fails closed in `extract_raw` (no 64-bit raw value exists).
    if length == 0 || length > 512 || (length > 64 && !length.is_multiple_of(8)) {
        return Err(line_err(
            line_no,
            format!(
                "invalid length {length} in signal '{name}': must be 1..=64 or a byte-aligned array <=512"
            ),
        ));
    }

    let mut tail_chars = after_len.chars();
    let order_ch = tail_chars.next().ok_or_else(|| {
        line_err(
            line_no,
            format!("malformed bit layout '{bit_spec}' in signal '{name}': missing byte order"),
        )
    })?;
    let sign_ch = tail_chars.next().ok_or_else(|| {
        line_err(
            line_no,
            format!("malformed bit layout '{bit_spec}' in signal '{name}': missing sign"),
        )
    })?;
    if tail_chars.next().is_some() {
        return Err(line_err(
            line_no,
            format!("malformed bit layout '{bit_spec}' in signal '{name}': trailing characters"),
        ));
    }

    let little_endian = match order_ch {
        '0' => true,
        // Standard Motorola/big-endian ('1'). Some real-world exporter DBCs
        // emit '@4-' for Motorola byte order (seen in Mazda 6th-gen HSCAN);
        // accept it as big-endian while still rejecting other invalid digits.
        '1' | '4' => false,
        other => {
            return Err(line_err(
                line_no,
                format!("invalid byte order '{other}' in signal '{name}': expected '0' or '1'"),
            ))
        }
    };
    let signed = match sign_ch {
        '+' => false,
        '-' => true,
        other => {
            return Err(line_err(
                line_no,
                format!("invalid sign '{other}' in signal '{name}': expected '+' or '-'"),
            ))
        }
    };

    let scale_offset = cur.take_delimited('(', ')').map_err(|msg| {
        line_err(
            line_no,
            format!("malformed scale/offset in signal '{name}': {msg}"),
        )
    })?;
    let (scale_token, offset_token) = scale_offset.split_once(',').ok_or_else(|| {
        line_err(
            line_no,
            format!(
                "malformed scale/offset '({scale_offset})' in signal '{name}': expected '(<scale>,<offset>)'"
            ),
        )
    })?;
    if offset_token.contains(',') {
        return Err(line_err(
            line_no,
            format!("malformed scale/offset '({scale_offset})' in signal '{name}': too many fields"),
        ));
    }
    let scale = parse_f64_field(scale_token, "scale", name).map_err(|msg| line_err(line_no, msg))?;
    let offset =
        parse_f64_field(offset_token, "offset", name).map_err(|msg| line_err(line_no, msg))?;

    let min_max = cur.take_delimited('[', ']').map_err(|msg| {
        line_err(
            line_no,
            format!("malformed min/max in signal '{name}': {msg}"),
        )
    })?;
    let (min_token, max_token) = min_max.split_once('|').ok_or_else(|| {
        line_err(
            line_no,
            format!(
                "malformed min/max '[{min_max}]' in signal '{name}': expected '[<min>|<max>]'"
            ),
        )
    })?;
    if max_token.contains('|') {
        return Err(line_err(
            line_no,
            format!("malformed min/max '[{min_max}]' in signal '{name}': too many fields"),
        ));
    }
    let min = parse_f64_field(min_token, "min", name).map_err(|msg| line_err(line_no, msg))?;
    let max = parse_f64_field(max_token, "max", name).map_err(|msg| line_err(line_no, msg))?;

    let unit = cur
        .take_delimited('"', '"')
        .map_err(|msg| {
            line_err(
                line_no,
                format!("malformed unit in signal '{name}': {msg}"),
            )
        })?
        .to_string();

    let receivers: Vec<String> = cur
        .rest()
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();

    Ok(DbcSignal {
        name: name.to_string(),
        start_bit,
        length,
        little_endian,
        signed,
        scale,
        offset,
        min,
        max,
        unit,
        receivers,
    })
}

/// Small left-to-right cursor for parsing one signal layout suffix.
struct Cursor<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(src: &'a str) -> Self {
        Cursor { src, pos: 0 }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn skip_ws(&mut self) {
        let trimmed = self.rest().trim_start();
        self.pos = self.src.len() - trimmed.len();
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn take_token(&mut self) -> &'a str {
        self.skip_ws();
        let rest = self.rest();
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        self.pos += end;
        &rest[..end]
    }

    fn take_delimited(&mut self, open: char, close: char) -> std::result::Result<&'a str, String> {
        self.skip_ws();
        match self.peek() {
            Some(c) if c == open => {
                self.pos += c.len_utf8();
            }
            Some(c) => return Err(format!("expected '{open}', found '{c}'")),
            None => return Err(format!("expected '{open}', found end of line")),
        }
        let rest = self.rest();
        match rest.find(close) {
            Some(end) => {
                let inner = &rest[..end];
                self.pos += end + close.len_utf8();
                Ok(inner)
            }
            None => Err(format!("missing closing '{close}'")),
        }
    }
}

fn parse_f64_field(token: &str, what: &str, signal: &str) -> std::result::Result<f64, String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(format!(
            "malformed {what} in signal '{signal}': empty number"
        ));
    }
    let value: f64 = trimmed
        .parse()
        .map_err(|_| format!("malformed {what} '{trimmed}' in signal '{signal}': not a number"))?;
    if !value.is_finite() {
        return Err(format!(
            "malformed {what} '{trimmed}' in signal '{signal}': non-finite number"
        ));
    }
    Ok(value)
}

/// Extract one signal's raw value (sign-extended when signed) from `data`.
fn extract_raw(signal: &DbcSignal, data: &[u8]) -> std::result::Result<i64, String> {
    if signal.length == 0 || signal.length > 64 {
        return Err(format!("invalid signal length {}", signal.length));
    }

    let mut raw: u64 = 0;
    if signal.little_endian {
        for index in 0..signal.length {
            let pos = signal
                .start_bit
                .checked_add(index)
                .ok_or_else(|| "start bit overflow".to_string())?;
            let byte_index = pos / 8;
            let bit_index = pos % 8;
            let byte = *data.get(byte_index).ok_or_else(|| {
                format!(
                    "payload too short: needs byte {byte_index}, got {} bytes",
                    data.len()
                )
            })?;
            raw |= (((byte >> bit_index) & 1) as u64) << index;
        }
    } else {
        let mut pos = signal.start_bit;
        for _ in 0..signal.length {
            let byte_index = pos / 8;
            let bit_index = pos % 8;
            let byte = *data.get(byte_index).ok_or_else(|| {
                format!(
                    "payload too short: needs byte {byte_index}, got {} bytes",
                    data.len()
                )
            })?;
            raw = (raw << 1) | (((byte >> bit_index) & 1) as u64);
            if bit_index == 0 {
                pos = pos
                    .checked_add(15)
                    .ok_or_else(|| "start bit overflow".to_string())?;
            } else {
                pos -= 1;
            }
        }
    }

    let signed_raw = if signal.signed && signal.length < 64 {
        let sign_bit = 1u64 << (signal.length - 1);
        if raw & sign_bit != 0 {
            let mask = !0u64 << signal.length;
            (raw | mask) as i64
        } else {
            raw as i64
        }
    } else {
        raw as i64
    };
    Ok(signed_raw)
}

/// Format a physical value for [`DbcReading::text`]: round to three
/// decimals, strip trailing zeros and a trailing dot; non-finite values are
/// rendered as `"NaN"`, `"inf"` or `"-inf"`.
fn fmt_value(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    let rounded = if value.abs() < 1e300 {
        (value * 1000.0).round() / 1000.0
    } else {
        value
    };
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    let mut text = format!("{rounded:.3}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"
VERSION ""

NS_ :
    NS_DESC_
    CM_
    BA_DEF_
    BA_
    VAL_

BS_:

BU_: ECM ECU

// A comment containing fake DBC statements must be ignored:
// BO_ 999 Commented: 8 NO
BO_ 256 EngineData: 8 ECM
 SG_ EngineSpeed : 7|16@1+ (0.25,0) [0|16383.75] "rpm" ECM,Vector__XXX
 SG_ EngineTemp m0 : 23|8@1- (1,-40) [-40|215] "degC" ECM
 SG_ Throttle : 24|8@0+ (0.1,0) [0|25.5] "%" ECU
 SG_ MuxMarker M : 39|8@1+ (1,0) [0|255] ""
 SG_ MuxCombo m0M : 47|8@1+ (2,5) [0|100] ""

BO_ 2452903544 ExtMsg: 4 ECU
 SG_ ExtValue : 0|32@0+ (1,0) [0|4294967295] "raw" ECU

CM_ SG_ 256 EngineSpeed "Engine speed";
CM_ BO_ 256 "Engine data";
BA_ "GenMsgCycleTime" BO_ 256 100;
BA_DEF_ BO_ "GenMsgCycleTime" INT 0 65535;
VAL_ 256 EngineTemp 1 "cold" 2 "warm";
SIG_VALTYPE_ 256 EngineSpeed : 1;
"#;

    fn parse_db(src: &str) -> DbcDatabase {
        DbcDatabase::parse(src).expect("fixture should parse")
    }

    fn assert_protocol_error(result: Result<DbcDatabase>, case: &str) {
        match result {
            Err(Error::Protocol(message)) => {
                assert!(!message.is_empty(), "empty error message for {case:?}");
            }
            other => panic!("expected protocol error for {case:?}, got {other:?}"),
        }
    }

    /// Parse a one-signal message and decode it against `data`.
    fn single_signal(line: &str, data: &[u8]) -> Result<DbcReading> {
        let input = format!("BO_ 100 Test: 8 ECU\nSG_ {line}\n");
        let db = DbcDatabase::parse(&input)?;
        let msg = db.message_by_id(100).expect("test message present");
        let mut readings = msg.decode(data)?;
        assert_eq!(readings.len(), 1);
        Ok(readings.remove(0))
    }

    #[test]
    fn parses_fixture_messages_and_signals() {
        let db = parse_db(FIXTURE);
        assert_eq!(db.messages.len(), 2);

        let engine = &db.messages[0];
        assert_eq!(engine.id, 256);
        assert!(!engine.extended);
        assert_eq!(engine.name, "EngineData");
        assert_eq!(engine.dlc, 8);
        assert_eq!(engine.sender, "ECM");
        assert_eq!(engine.signals.len(), 5);

        let speed = &engine.signals[0];
        assert_eq!(speed.name, "EngineSpeed");
        assert_eq!(speed.start_bit, 7);
        assert_eq!(speed.length, 16);
        assert!(!speed.little_endian);
        assert!(!speed.signed);
        assert_eq!(speed.scale, 0.25);
        assert_eq!(speed.offset, 0.0);
        assert_eq!(speed.min, 0.0);
        assert_eq!(speed.max, 16383.75);
        assert_eq!(speed.unit, "rpm");
        assert_eq!(
            speed.receivers,
            vec!["ECM".to_string(), "Vector__XXX".to_string()]
        );

        // `m0` multiplexer token was skipped.
        let temp = &engine.signals[1];
        assert_eq!(temp.name, "EngineTemp");
        assert_eq!(temp.start_bit, 23);
        assert_eq!(temp.length, 8);
        assert!(!temp.little_endian);
        assert!(temp.signed);
        assert_eq!(temp.scale, 1.0);
        assert_eq!(temp.offset, -40.0);
        assert_eq!(temp.min, -40.0);
        assert_eq!(temp.max, 215.0);
        assert_eq!(temp.unit, "degC");
        assert_eq!(temp.receivers, vec!["ECM".to_string()]);

        let throttle = &engine.signals[2];
        assert_eq!(throttle.name, "Throttle");
        assert_eq!(throttle.start_bit, 24);
        assert_eq!(throttle.length, 8);
        assert!(throttle.little_endian);
        assert!(!throttle.signed);
        assert_eq!(throttle.scale, 0.1);
        assert_eq!(throttle.offset, 0.0);
        assert_eq!(throttle.min, 0.0);
        assert_eq!(throttle.max, 25.5);
        assert_eq!(throttle.unit, "%");
        assert_eq!(throttle.receivers, vec!["ECU".to_string()]);

        // `M` multiplexer token skipped, empty unit, no receivers.
        let mux_marker = &engine.signals[3];
        assert_eq!(mux_marker.name, "MuxMarker");
        assert_eq!(mux_marker.start_bit, 39);
        assert_eq!(mux_marker.length, 8);
        assert!(!mux_marker.little_endian);
        assert!(!mux_marker.signed);
        assert_eq!(mux_marker.scale, 1.0);
        assert_eq!(mux_marker.offset, 0.0);
        assert_eq!(mux_marker.unit, "");
        assert!(mux_marker.receivers.is_empty());

        // `m0M` combined multiplexer token skipped, empty unit, no receivers.
        let mux_combo = &engine.signals[4];
        assert_eq!(mux_combo.name, "MuxCombo");
        assert_eq!(mux_combo.start_bit, 47);
        assert_eq!(mux_combo.length, 8);
        assert!(!mux_combo.little_endian);
        assert_eq!(mux_combo.scale, 2.0);
        assert_eq!(mux_combo.offset, 5.0);
        assert_eq!(mux_combo.min, 0.0);
        assert_eq!(mux_combo.max, 100.0);
        assert_eq!(mux_combo.unit, "");
        assert!(mux_combo.receivers.is_empty());

        let ext = &db.messages[1];
        assert_eq!(ext.id, 0x1234_5678);
        assert!(ext.extended);
        assert_eq!(ext.name, "ExtMsg");
        assert_eq!(ext.dlc, 4);
        assert_eq!(ext.sender, "ECU");
        assert_eq!(ext.signals.len(), 1);

        let ext_value = &ext.signals[0];
        assert_eq!(ext_value.name, "ExtValue");
        assert_eq!(ext_value.start_bit, 0);
        assert_eq!(ext_value.length, 32);
        assert!(ext_value.little_endian);
        assert!(!ext_value.signed);
        assert_eq!(ext_value.scale, 1.0);
        assert_eq!(ext_value.offset, 0.0);
        assert_eq!(ext_value.min, 0.0);
        assert_eq!(ext_value.max, 4294967295.0);
        assert_eq!(ext_value.unit, "raw");
        assert_eq!(ext_value.receivers, vec!["ECU".to_string()]);
    }

    #[test]
    fn lookups_by_id_and_name() {
        let db = parse_db(FIXTURE);

        assert_eq!(
            db.message_by_id(256).map(|m| m.name.as_str()),
            Some("EngineData")
        );
        assert_eq!(
            db.message_by_id(0x1234_5678).map(|m| m.name.as_str()),
            Some("ExtMsg")
        );
        // The raw extended id (with bit 31 set) is not the stored id.
        assert!(db.message_by_id(0x9234_5678).is_none());
        assert!(db.message_by_id(0x1234_5679).is_none());

        assert_eq!(
            db.message_by_name("ExtMsg").map(|m| m.id),
            Some(0x1234_5678)
        );
        assert_eq!(
            db.message_by_name("EngineData").map(|m| m.extended),
            Some(false)
        );
        assert!(db.message_by_name("engineData").is_none());
        assert!(db.message_by_name("Missing").is_none());
    }

    #[test]
    fn decodes_little_endian_16_bit() {
        let reading = single_signal(
            r#"Little16 : 0|16@0+ (1,0) [0|65535] "raw" ECU"#,
            &[0x34, 0x12],
        )
        .unwrap();
        assert_eq!(reading.name, "Little16");
        assert_eq!(reading.raw, 0x1234);
        assert_eq!(reading.value, 4660.0);
        assert_eq!(reading.unit, "raw");
        assert_eq!(reading.text, "4660 raw");
    }

    #[test]
    fn decodes_big_endian_16_bit() {
        let reading = single_signal(
            r#"Big16 : 7|16@1+ (1,0) [0|65535] "raw" ECU"#,
            &[0x12, 0x34],
        )
        .unwrap();
        assert_eq!(reading.name, "Big16");
        assert_eq!(reading.raw, 0x1234);
        assert_eq!(reading.value, 4660.0);
        assert_eq!(reading.unit, "raw");
        assert_eq!(reading.text, "4660 raw");

        // Same value in bytes 1..3 (start bit 15 = byte 1 MSB).
        let shifted = single_signal(
            r#"Big16AtByte1 : 15|16@1+ (1,0) [0|65535] "" ECU"#,
            &[0xAA, 0x12, 0x34],
        )
        .unwrap();
        assert_eq!(shifted.raw, 0x1234);
        assert_eq!(shifted.text, "4660");

        // Unaligned 12-bit Motorola signal crossing a byte boundary:
        // start bit 3 -> byte0 bits 3,2,1,0 then byte1 bits 7..0.
        let unaligned = single_signal(
            r#"Big12 : 3|12@1+ (1,0) [0|4095] "" ECU"#,
            &[0xAB, 0xCD],
        )
        .unwrap();
        assert_eq!(unaligned.raw, 0x0BCD);
        assert_eq!(unaligned.value, 3021.0);
        assert_eq!(unaligned.text, "3021");

        // Big-endian bit fields inside one byte.
        let high_nibble =
            single_signal(r#"BeHighNibble : 7|4@1+ (1,0) [0|15] "" ECU"#, &[0xAB]).unwrap();
        assert_eq!(high_nibble.raw, 0xA);
        let mid_bits =
            single_signal(r#"BeMidBits : 5|3@1+ (1,0) [0|7] "" ECU"#, &[0xB4]).unwrap();
        // 0xB4 = 1011_0100; bits 5,4,3 = 1,1,0 -> 0b110 = 6.
        assert_eq!(mid_bits.raw, 6);
    }

    #[test]
    fn decodes_signed_negative() {
        // 8-bit big-endian signed, 0xFE -> -2, scale 0.5 -> -1.0.
        let reading = single_signal(
            r#"Signed8Be : 7|8@1- (0.5,0) [-64|63.5] "" ECU"#,
            &[0xFE],
        )
        .unwrap();
        assert_eq!(reading.raw, -2);
        assert_eq!(reading.value, -1.0);
        assert_eq!(reading.unit, "");
        assert_eq!(reading.text, "-1");

        // 8-bit little-endian signed, same value.
        let le8 = single_signal(
            r#"Signed8Le : 0|8@0- (0.5,0) [-64|63.5] "" ECU"#,
            &[0xFE],
        )
        .unwrap();
        assert_eq!(le8.raw, -2);
        assert_eq!(le8.value, -1.0);
        assert_eq!(le8.text, "-1");

        // 16-bit little-endian signed: 0xFFFE -> -2.
        let le16 = single_signal(
            r#"Signed16Le : 0|16@0- (1,0) [-32768|32767] "" ECU"#,
            &[0xFE, 0xFF],
        )
        .unwrap();
        assert_eq!(le16.raw, -2);
        assert_eq!(le16.value, -2.0);
        assert_eq!(le16.text, "-2");

        // 16-bit big-endian signed: 0xFFFE -> -2.
        let be16 = single_signal(
            r#"Signed16Be : 7|16@1- (1,0) [-32768|32767] "" ECU"#,
            &[0xFF, 0xFE],
        )
        .unwrap();
        assert_eq!(be16.raw, -2);
        assert_eq!(be16.value, -2.0);

        // 64-bit signed (two's complement cast), all ones -> -1.
        let s64 = single_signal(
            r#"Signed64 : 0|64@0- (1,0) [-9223372036854775808|9223372036854775807] "" ECU"#,
            &[0xFF; 8],
        )
        .unwrap();
        assert_eq!(s64.raw, -1);
        assert_eq!(s64.value, -1.0);
        assert_eq!(s64.text, "-1");
    }

    #[test]
    fn decodes_scaled_offset_and_formatting() {
        // rpm with scale 0.25: raw 800 -> 200 rpm.
        let rpm = single_signal(
            r#"Rpm : 0|16@0+ (0.25,0) [0|16383.75] "rpm" ECU"#,
            &[0x20, 0x03],
        )
        .unwrap();
        assert_eq!(rpm.raw, 800);
        assert_eq!(rpm.value, 200.0);
        assert_eq!(rpm.text, "200 rpm");

        // Temperature with offset -40: raw 80 -> 40 degC.
        let coolant = single_signal(
            r#"Coolant : 0|8@0+ (1,-40) [-40|215] "degC" ECU"#,
            &[0x50],
        )
        .unwrap();
        assert_eq!(coolant.raw, 80);
        assert_eq!(coolant.value, 40.0);
        assert_eq!(coolant.unit, "degC");
        assert_eq!(coolant.text, "40 degC");

        // Scale 0.1: raw 125 -> 12.5 km/h.
        let speed = single_signal(
            r#"Speed : 0|16@0+ (0.1,0) [0|250] "km/h" ECU"#,
            &[125, 0],
        )
        .unwrap();
        assert_eq!(speed.raw, 125);
        assert!((speed.value - 12.5).abs() < 1e-9);
        assert_eq!(speed.text, "12.5 km/h");

        // Fractional scale and offset: 125 * 0.1 + 0.05 = 12.55.
        let fractional = single_signal(
            r#"Fractional : 0|8@0+ (0.1,0.05) [0|30] "" ECU"#,
            &[125],
        )
        .unwrap();
        assert_eq!(fractional.text, "12.55");

        // Units may contain spaces.
        let spaced_unit = single_signal(
            r#"Temp : 0|8@0+ (1,-40) [-40|215] "deg C" ECU"#,
            &[0x50],
        )
        .unwrap();
        assert_eq!(spaced_unit.unit, "deg C");
        assert_eq!(spaced_unit.text, "40 deg C");

        // Rounding to three decimals.
        let tiny = single_signal(r#"Tiny : 0|8@0+ (0.0001,0) [0|1] "" ECU"#, &[123]).unwrap();
        assert_eq!(tiny.text, "0.012");
    }

    #[test]
    fn decodes_bit_fields_inside_byte() {
        // High nibble of 0xAB is 0xA (10).
        let high = single_signal(
            r#"HighNibble : 4|4@0+ (1,0) [0|15] "" ECU"#,
            &[0xAB],
        )
        .unwrap();
        assert_eq!(high.raw, 0xA);
        assert_eq!(high.value, 10.0);
        assert_eq!(high.text, "10");

        // 0xB4 = 1011_0100; little-endian bits 2..=4 are 1,0,1 -> raw 5.
        let mid = single_signal(r#"MidBits : 2|3@0+ (1,0) [0|7] "" ECU"#, &[0xB4]).unwrap();
        assert_eq!(mid.raw, 5);
        assert_eq!(mid.value, 5.0);
        assert_eq!(mid.text, "5");
    }

    #[test]
    fn decode_preserves_signal_order() {
        let src = r#"BO_ 200 Multi: 8 ECU
SG_ Zeta : 8|8@0+ (1,0) [0|255] "z" ECU
SG_ Alpha : 0|8@0+ (2,0) [0|510] "a" ECU
SG_ Mid : 16|8@0- (1,0) [-128|127] "m" ECU
"#;
        let db = parse_db(src);
        let msg = db.message_by_name("Multi").unwrap();
        let readings = msg.decode(&[3, 7, 0xFF]).unwrap();
        assert_eq!(
            readings
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Zeta", "Alpha", "Mid"]
        );
        assert_eq!(readings[0].raw, 7);
        assert_eq!(readings[0].value, 7.0);
        assert_eq!(readings[0].text, "7 z");
        assert_eq!(readings[1].raw, 3);
        assert_eq!(readings[1].value, 6.0);
        assert_eq!(readings[1].text, "6 a");
        assert_eq!(readings[2].raw, -1);
        assert_eq!(readings[2].value, -1.0);
        assert_eq!(readings[2].text, "-1 m");
    }

    #[test]
    fn decode_errors_when_payload_too_short() {
        let db = parse_db(
            r#"BO_ 300 Short: 8 ECU
SG_ Word : 0|16@0+ (1,0) [0|65535] "" ECU
"#,
        );
        let msg = db.message_by_id(300).unwrap();
        assert_eq!(msg.decode(&[0x34, 0x12]).unwrap()[0].raw, 0x1234);
        for payload in [&[][..], &[0x12][..]] {
            match msg.decode(payload).unwrap_err() {
                Error::Protocol(message) => {
                    assert!(message.contains("payload too short"), "{message}");
                }
                other => panic!("expected protocol error, got {other:?}"),
            }
        }

        let be_db = parse_db(
            r#"BO_ 301 Big: 8 ECU
SG_ Big16 : 7|16@1+ (1,0) [0|65535] "" ECU
"#,
        );
        let be_msg = be_db.message_by_id(301).unwrap();
        assert_eq!(be_msg.decode(&[0x12, 0x34]).unwrap()[0].raw, 0x1234);
        for payload in [&[][..], &[0x12][..]] {
            match be_msg.decode(payload).unwrap_err() {
                Error::Protocol(message) => {
                    assert!(message.contains("payload too short"), "{message}");
                }
                other => panic!("expected protocol error, got {other:?}"),
            }
        }

        // A message without signals decodes to an empty reading list.
        let empty = parse_db("BO_ 302 Empty: 0 ECU\n");
        assert_eq!(
            empty.message_by_id(302).unwrap().decode(&[]).unwrap(),
            Vec::new()
        );
    }

    #[test]
    fn rejects_malformed_bo_lines() {
        let cases = [
            "BO_",
            "BO_ EngineData: 8 ECM",
            "BO_ abc EngineData: 8 ECM",
            "BO_ -1 EngineData: 8 ECM",
            "BO_ 99999999999999999999 EngineData: 8 ECM",
            "BO_ 256 EngineData 8 ECM",
            "BO_ 256 : 8 ECM",
            "BO_ 256 Engine Data: 8 ECM",
            "BO_ 256 EngineData: eight ECM",
            "BO_ 256 EngineData: 8",
            "BO_ 256 EngineData: 8 ECM Extra",
        ];
        for case in cases {
            assert_protocol_error(DbcDatabase::parse(case), case);
        }
    }

    #[test]
    fn rejects_malformed_sg_lines() {
        let prefix = "BO_ 400 Msg: 8 ECU\n";
        let cases = [
            "SG_",
            "SG_ Sig 0|8@1+ (1,0) [0|255] \"\" ECU",
            "SG_ : 0|8@1+ (1,0) [0|255] \"\" ECU",
            "SG_ Sig : -1|8@1+ (1,0) [0|255] \"\" ECU",
            "SG_ Sig : |8@1+ (1,0) [0|255] \"\" ECU",
            "SG_ Sig : x|8@1+ (1,0) [0|255] \"\" ECU",
            "SG_ Sig : 0|abc@1+ (1,0) [0|255] \"\" ECU",
            "SG_ Sig : 0|8 (1,0) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@2+ (1,0) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@1* (1,0) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@1 (1,0) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@ (1,0) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@1++ (1,0) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@1+ 1,0 [0|255] \"\" ECU",
            "SG_ Sig : 0|8@1+ (1) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@1+ (1,0,2) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@1+ (abc,0) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@1+ (1;0) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@1+ (NaN,0) [0|255] \"\" ECU",
            "SG_ Sig : 0|8@1+ (1,0) [0|255 \"\" ECU",
            "SG_ Sig : 0|8@1+ (1,0) [0] \"\" ECU",
            "SG_ Sig : 0|8@1+ (1,0) [0|abc] \"\" ECU",
            "SG_ Sig : 0|8@1+ (1,0) [inf|1] \"\" ECU",
            "SG_ Sig : 0|8@1+ (1,0) 0|255 \"\" ECU",
            "SG_ Sig : 0|8@1+ (1,0) [0|255] ECU",
            "SG_ Sig : 0|8@1+ (1,0) [0|255] \"unterminated ECU",
        ];
        for line in cases {
            let input = format!("{prefix}{line}\n");
            assert_protocol_error(DbcDatabase::parse(&input), line);
        }
    }

    #[test]
    fn rejects_invalid_signal_lengths() {
        for length in ["0", "65", "129", "520"] {
            let input = format!(
                "BO_ 500 Msg: 8 ECU\nSG_ Sig : 0|{length}@1+ (1,0) [0|255] \"\" ECU\n"
            );
            assert_protocol_error(DbcDatabase::parse(&input), &input);
        }
        for length in [1usize, 64] {
            let input = format!(
                "BO_ 500 Msg: 8 ECU\nSG_ Sig : 0|{length}@0+ (1,0) [0|255] \"\" ECU\n"
            );
            let db = parse_db(&input);
            assert_eq!(db.messages[0].signals[0].length, length);
        }
        // Byte-aligned multi-byte array fields (>64 bits) parse but fail
        // closed on decode (no 64-bit raw representation).
        let wide = parse_db("BO_ 501 Wide: 8 ECU\nSG_ Arr : 0|128@0+ (1,0) [0|0] \"\" ECU\n");
        assert_eq!(wide.messages[0].signals[0].length, 128);
        assert!(matches!(
            wide.messages[0].decode(&[0u8; 16]),
            Err(Error::Protocol(_))
        ));
        // Nonstandard '@4' Motorola byte-order spelling is accepted as big-endian.
        let legacy = parse_db("BO_ 502 Legacy: 8 ECU\nSG_ Vin : 23|48@4- (1,0) [0|1] \"\" ECU\n");
        assert!(!legacy.messages[0].signals[0].little_endian);
        assert!(legacy.messages[0].signals[0].signed);
    }

    #[test]
    fn lenient_parse_skips_unsupported_signals_and_accepts_byte_order_4() {
        let src = "BO_ 500 Msg: 8 ECU\n\
                   SG_ Good : 0|8@0+ (1,0) [0|255] \"\" ECU\n\
                   SG_ Bad : 0|129@0+ (1,0) [0|0] \"\" ECU\n\
                   SG_ Vin : 23|48@4- (1,0) [0|1] \"\" ECU\n";
        assert!(DbcDatabase::parse(src).is_err());
        let db = DbcDatabase::parse_lenient(src).expect("lenient parse");
        assert_eq!(db.messages.len(), 1);
        assert_eq!(db.messages[0].signals.len(), 2);
        assert_eq!(db.messages[0].signals[0].name, "Good");
        assert_eq!(db.messages[0].signals[1].name, "Vin");
        assert!(!db.messages[0].signals[1].little_endian);
    }

    #[test]
    fn rejects_signal_before_message() {
        let input = "VERSION \"\"\nSG_ Foo : 0|8@1+ (1,0) [0|255] \"\" ECU\n";
        match DbcDatabase::parse(input) {
            Err(Error::Protocol(message)) => {
                assert!(message.contains("before any BO_"), "{message}");
            }
            other => panic!("expected protocol error, got {other:?}"),
        }
    }

    #[test]
    fn ignores_other_lines_and_allows_whitespace_variations() {
        let src = "  VERSION \"\"\n\
                   \tNS_ :\n\
                   \x20  CM_ BO_ 999 \"not a message\";\n\
                   \x20 BO_ 600 Trimmed: 8 ECU\n\
                   \x20 CM_ BO_ 600 \"note\";\n\
                   \tBA_ \"x\" BO_ 600 1;\n\
                   \x20  SG_ First\t:\t0|8@1+\t(1,0)\t[0|255]\t\"\"\tECU\n\
                   \tSG_ Second m0 : 8|8@0- (0.5,-1) [-65|62.5] \"u\" A,B\n";
        let db = parse_db(src);
        assert_eq!(db.messages.len(), 1);
        let msg = &db.messages[0];
        assert_eq!(msg.id, 600);
        assert_eq!(msg.name, "Trimmed");
        assert_eq!(msg.dlc, 8);
        assert_eq!(msg.sender, "ECU");
        assert_eq!(msg.signals.len(), 2);
        assert_eq!(msg.signals[0].name, "First");
        assert_eq!(msg.signals[0].receivers, vec!["ECU".to_string()]);
        assert_eq!(msg.signals[1].name, "Second");
        assert!(msg.signals[1].little_endian);
        assert!(msg.signals[1].signed);
        assert_eq!(msg.signals[1].scale, 0.5);
        assert_eq!(msg.signals[1].offset, -1.0);
        assert_eq!(msg.signals[1].min, -65.0);
        assert_eq!(msg.signals[1].max, 62.5);
        assert_eq!(
            msg.signals[1].receivers,
            vec!["A".to_string(), "B".to_string()]
        );
    }

    #[test]
    fn parses_scientific_notation_and_id_flag() {
        let src = "BO_ 800 Sci: 8 ECU\n\
                   SG_ Tiny : 0|8@0+ (1e-005,-1e-3) [-1.0e2|1.5E+2] \"u\" ECU\n";
        let db = parse_db(src);
        let sig = &db.messages[0].signals[0];
        assert_eq!(sig.scale, 1e-5);
        assert_eq!(sig.offset, -1e-3);
        assert_eq!(sig.min, -100.0);
        assert_eq!(sig.max, 150.0);

        let standard = parse_db("BO_ 2047 MaxStd: 8 ECU\n");
        assert_eq!(standard.messages[0].id, 2047);
        assert!(!standard.messages[0].extended);

        let extended = parse_db("BO_ 2147483904 ExtStd: 8 ECU\n");
        assert_eq!(extended.messages[0].id, 0x100);
        assert!(extended.messages[0].extended);
    }

    #[test]
    fn formats_values_for_display() {
        assert_eq!(fmt_value(12.5), "12.5");
        assert_eq!(fmt_value(12.0), "12");
        assert_eq!(fmt_value(-1.0), "-1");
        assert_eq!(fmt_value(-0.0), "0");
        assert_eq!(fmt_value(0.12345), "0.123");
        assert_eq!(fmt_value(f64::NAN), "NaN");
        assert_eq!(fmt_value(f64::INFINITY), "inf");
        assert_eq!(fmt_value(f64::NEG_INFINITY), "-inf");
    }

    #[test]
    fn ignores_bo_tx_bu_and_sg_mul_val_statements() {
        let src = r#"VERSION ""

NS_ :
    NS_DESC_
    BO_TX_BU_
    SG_MUL_VAL_

BS_:

BU_: ECU GATEWAY

BO_ 256 Engine: 8 ECU
 SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] "rpm" GATEWAY
 SG_ Load : 16|8@0+ (1,0) [0|255] "%" GATEWAY

BO_TX_BU_ 256 : ECU,GATEWAY;
SG_MUL_VAL_ 256 Rpm RpmMux 0-7, 8-15;

BO_ 512 Body: 8 GATEWAY
 SG_ Door : 0|1@0+ (1,0) [0|1] "" ECU
"#;
        let db = DbcDatabase::parse(src).unwrap();
        assert_eq!(db.messages.len(), 2);
        assert_eq!(db.messages[0].name, "Engine");
        assert_eq!(
            db.messages[0]
                .signals
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Rpm", "Load"]
        );
        assert_eq!(db.messages[1].name, "Body");
        assert_eq!(db.messages[1].signals.len(), 1);
    }
}
