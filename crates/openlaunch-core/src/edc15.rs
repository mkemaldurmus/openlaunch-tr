//! EDC15 V4.1 verify-driver checksum model ported from
//! `vag-kw1281test/EDC15/Edc15Checksum.cs` + `C166Decoder.cs` (MIT,
//! BitFab.KW1281Test). This ports the classic V4.1 driver-dataset model,
//! standalone high-half check, unexplained worker-call audit and shared-tail
//! correction used by the upstream golden tests; the late-PD driver parser
//! and stale unrelated cluster helpers are not included.
//!
//! All functions are pure/std-only: `verify` never mutates its input,
//! `verify_and_correct` only writes the 4-byte correction words into the
//! caller's buffer.
//!
//! **Not vehicle-tested** (`vehicle_verified: false`); vectors are synthetic
//! images exactly as built by `Edc15ChecksumTests.cs`.

use std::collections::{BTreeSet, HashMap};

pub const IMAGE_SIZE: usize = 0x80000;
pub const TARGET_STATE: u32 = 0xEFCD8631;

const FLASH_BASE: i32 = 0x80000;
const PAGE_SIZE: i32 = 0x4000;
const MASK: i32 = 0xFFFF;
const SEED_R6: i32 = 0xEFCD;
const SEED_R1: i32 = 0x8631;
const PAD_L_BIAS: i32 = 0xAB85;
const PAD_H_XOR: i32 = 0xDF9B;
const DRIVER_SPAN: i32 = 0x200;

const SEED_PATTERN: [u8; 8] = [0xE6, 0xF1, 0x31, 0x86, 0xE6, 0xF6, 0xCD, 0xEF];
const DATASET_SIGNATURE: [u8; 12] = [
    0xF9, 0x67, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, b'V', b'4', b'.', b'1',
];
const WORKER_CALL: [u8; 4] = [0xDA, 0x00, 0x84, 0x15];

const CLASSIC_SWEEP_PATTERN: [i32; 20] = [
    0x16, 0x02, 0x00, 0x00, 0xEE, 0xF3, 0xDA, 0x00, 0x84, 0x15,
    0x46, 0x02, -1, -1, 0x8D, -1, 0xE6, 0x02, -1, -1,
];
const STANDALONE_HIGH_HALF_PATTERN: [i32; 42] = [
    0xC6, 0x00, -1, 0x00, 0xC6, 0x01, -1, 0x00, 0xEC, 0xF1, 0xC6, 0xF3, 0x00, 0x00,
    0xC6, 0xF0, -1, -1, 0xEC, 0xF6, 0xD4, 0x13, 0x00, 0x00, 0xD4, 0x63, 0x02, 0x00,
    0xDA, 0x00, 0x84, 0x15, 0x26, 0xF1, -1, -1, 0x36, 0xF6, -1, -1, 0xDB, 0x00,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EdcErr {
    OutOfImage,
    Model,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
    pub start: usize,
    pub end: usize,
    pub stop: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Adj {
    mnemonic: &'static str,
    group: char,
    value: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    dpp: [Option<i32>; 4],
    start: i32,
    end: i32,
    pre_adjust: Vec<Adj>,
}

/// One condition the ECU's checksum driver verifies.
#[derive(Clone, Debug)]
pub struct Check {
    pub ranges: Vec<Range>,
    pub state: u32,
    pub fix_at: Option<usize>,
    pub want: Option<[u8; 4]>,
    pub have: Option<[u8; 4]>,
    pub satisfied: Option<bool>,
    pub label: String,
    header_of: Option<usize>,
    body_of: Option<usize>,
    steps: Vec<Step>,
    post_adjust: Vec<Adj>,
}

impl Check {
    pub fn ok(&self) -> bool {
        self.satisfied.unwrap_or(self.state == TARGET_STATE)
    }
}

/// Result of [`verify`] / [`verify_and_correct`].
#[derive(Clone, Debug, Default)]
pub struct Result {
    pub supported: bool,
    pub reason: String,
    pub checks: Vec<Check>,
    pub datasets: Vec<usize>,
    pub valid: bool,
    pub corrected: bool,
    pub words_corrected: usize,
    pub refused_reason: String,
}

impl Result {
    pub fn checks_total(&self) -> usize {
        self.checks.len()
    }
    pub fn checks_failed(&self) -> usize {
        self.checks.iter().filter(|c| !c.ok()).count()
    }
}

#[derive(Clone)]
struct Memory<'a> {
    data: &'a [u8],
    pages: [Option<i32>; 4],
}

impl<'a> Memory<'a> {
    fn new(data: &'a [u8], pages: [Option<i32>; 4]) -> Self {
        Memory { data, pages }
    }
    fn consecutive(page: i32) -> [Option<i32>; 4] {
        [
            Some(page),
            Some(page + 1),
            Some(page + 2),
            Some(page + 3),
        ]
    }
    fn absolute(&self, a16: i32) -> Option<i32> {
        let idx = ((a16 >> 14) & 3) as usize;
        let page = self.pages[idx]?;
        Some(page * PAGE_SIZE + (a16 & 0x3FFF))
    }
    fn file_offset(&self, a16: i32) -> core::result::Result<usize, EdcErr> {
        let abs = self.absolute(a16).ok_or(EdcErr::Model)?;
        let off = abs - FLASH_BASE;
        if off < 0 {
            return Err(EdcErr::Model);
        }
        Ok(off as usize)
    }
    fn word(&self, a16: i32) -> core::result::Result<i32, EdcErr> {
        let o = self.file_offset(a16)?;
        if o + 1 >= self.data.len() {
            return Err(EdcErr::OutOfImage);
        }
        Ok(self.data[o] as i32 | ((self.data[o + 1] as i32) << 8))
    }
}

#[derive(Clone, Debug)]
struct Decoded {
    len: usize,
    mnemonic: &'static str,
    operands: String,
}

fn fmt_hex(v: u32, width: Option<usize>) -> String {
    let h = match width {
        Some(w) => format!("{:0w$X}", v, w = w),
        None => format!("{:X}", v),
    };
    let h = if h.starts_with(|c: char| ('A'..='F').contains(&c)) {
        format!("0{h}")
    } else {
        h
    };
    format!("{h}H")
}

fn imm(v: i32) -> String {
    format!("#{}", fmt_hex(v as u32, None))
}

fn mem_name(addr: u16) -> String {
    match addr {
        0xFEB0 => "S0TBUF".into(),
        0xFEB2 => "S0RBUF".into(),
        0xFEB4 => "S0BG".into(),
        0xFE00 => "DPP0".into(),
        0xFE02 => "DPP1".into(),
        0xFE04 => "DPP2".into(),
        0xFE06 => "DPP3".into(),
        0xFE10 => "CP".into(),
        0xFF6C => "S0TIC".into(),
        0xFF6E => "S0RIC".into(),
        0xFF10 => "PSW".into(),
        0xFFB0 => "S0CON".into(),
        0xFFC0 => "P2".into(),
        0xFFC2 => "DP2".into(),
        _ => fmt_hex(addr as u32, Some(4)),
    }
}

fn bit_name(bitoff: u8, bit: u8) -> String {
    match (bitoff, bit) {
        (0x88, 11) => "IEN".into(),
        (0x88, 1) => "C".into(),
        (0xD8, 4) => "S0REN".into(),
        (0xB7, 7) => "S0RIR".into(),
        (0xB6, 7) => "S0TIR".into(),
        _ => {
            if bitoff >= 0xF0 {
                format!("R{}.{}", bitoff - 0xF0, bit)
            } else {
                let addr = if bitoff >= 0x80 {
                    0xFF00u16 + 2 * ((bitoff as u16) - 0x80)
                } else {
                    0xFD00u16 + 2 * bitoff as u16
                };
                format!("{}.{}", fmt_hex(addr as u32, Some(4)), bit)
            }
        }
    }
}

fn reg8(r: u8, is_byte: bool) -> String {
    if r >= 0xF0 {
        if is_byte {
            const RB: [&str; 16] = [
                "RL0", "RH0", "RL1", "RH1", "RL2", "RH2", "RL3", "RH3", "RL4", "RH4", "RL5",
                "RH5", "RL6", "RH6", "RL7", "RH7",
            ];
            RB[(r - 0xF0) as usize].to_string()
        } else {
            format!("R{}", r - 0xF0)
        }
    } else {
        let addr = if r < 0x80 {
            0xFE00u16 + 2 * r as u16
        } else {
            0xFF00u16 + 2 * (r as u16 - 0x80)
        };
        mem_name(addr)
    }
}

fn rw(n: u8) -> String {
    format!("R{n}")
}

fn decode_one(data: &[u8], pos: usize, _base: u32) -> Decoded {
    let b = |i: usize| -> u8 { data.get(pos + i).copied().unwrap_or(0) };
    let op = b(0);
    let hi = op >> 4;
    let lo = op & 0xF;
    let mk = |mnemonic: &'static str, len: usize, operands: String| Decoded {
        len: len.min(data.len().saturating_sub(pos)).max(1),
        mnemonic,
        operands,
    };
    let b1 = b(1);
    let d16 = b(2) as i32 | ((b(3) as i32) << 8);
    if lo == 0xD {
        return mk("JMPR", 2, format!("cc_{:X}, {}", hi, fmt_hex(0, Some(4))));
    }
    if lo == 0xE {
        return mk("BCLR", 2, bit_name(b1, hi));
    }
    if lo == 0xF {
        return mk("BSET", 2, bit_name(b1, hi));
    }
    let mm = b1 & 0xF;
    let n = b1 >> 4;
    match op {
        0xE6 | 0x26 | 0x36 | 0x06 | 0x16 => {
            let mn = match op {
                0xE6 => "MOV",
                0x26 => "SUB",
                0x36 => "SUBC",
                0x06 => "ADD",
                _ => "ADDC",
            };
            mk(mn, 4, format!("{}, {}", reg8(b1, false), imm(d16)))
        }
        0xE0 => mk("MOV", 2, format!("{}, {}", rw(mm), imm(n as i32))),
        0xDA => mk("CALLS", 4, format!("{}, {}", fmt_hex(b1 as u32, Some(2)), fmt_hex(d16 as u32, Some(4)))),
        0xDB => mk("RETS", 2, String::new()),
        0xCC => mk("NOP", 2, String::new()),
        0xC6 => mk("SCXT", 4, format!("{}, {}", reg8(b1, false), imm(d16))),
        0xEC => mk("PUSH", 2, reg8(b1, false)),
        0xFC => mk("POP", 2, reg8(b1, false)),
        0xD4 => mk("MOV", 4, format!("{}, [{} +{}]", rw(n), rw(mm), imm(d16))),
        0xF2 => mk("MOV", 4, format!("{}, {}", reg8(b1, false), mem_name(d16 as u16))),
        0xF6 => mk("MOV", 4, format!("{}, {}", mem_name(d16 as u16), reg8(b1, false))),
        0x22 => mk("SUB", 4, format!("{}, {}", reg8(b1, false), mem_name(d16 as u16))),
        0x04 => mk("ADD", 4, format!("{}, {}", mem_name(d16 as u16), reg8(b1, false))),
        _ => mk("DB", 1, fmt_hex(op as u32, Some(2))),
    }
}

fn decode_all(data: &[u8], base: u32, start: usize, end: usize) -> Vec<(usize, Decoded)> {
    let mut out = Vec::new();
    let mut pos = start;
    let end = end.min(data.len());
    while pos < end {
        let ins = decode_one(data, pos, base);
        let len = ins.len.max(1);
        out.push((pos, ins));
        pos += len;
    }
    out
}

fn parse_dpp_imm(ops: &str) -> Option<(usize, i32)> {
    let rest = ops.strip_prefix("DPP")?;
    let bytes = rest.as_bytes();
    if bytes.len() < 5 {
        return None;
    }
    let idx = (bytes[0] as char).to_digit(10)? as usize;
    if bytes[1] != b',' || bytes[2] != b' ' || bytes[3] != b'#' || *bytes.last()? != b'H' {
        return None;
    }
    let digits = &rest[4..rest.len() - 1];
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()) {
        return None;
    }
    Some((idx, i32::from_str_radix(digits, 16).ok()?))
}

fn parse_dpp_only(ops: &str) -> Option<usize> {
    let rest = ops.strip_prefix("DPP")?;
    if rest.len() == 1 {
        rest.chars().next()?.to_digit(10).map(|v| v as usize)
    } else {
        None
    }
}

fn parse_reg_imm(ops: &str, reg: &str) -> Option<i32> {
    let prefix = format!("{reg}, #");
    let rest = ops.strip_prefix(&prefix)?;
    let digits = rest.strip_suffix('H')?;
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()) {
        return None;
    }
    i32::from_str_radix(digits, 16).ok()
}

fn parse_r16_imm(ops: &str) -> Option<(char, i32)> {
    let rest = ops.strip_prefix('R')?;
    let mut chars = rest.chars();
    let reg = chars.next()?;
    if reg != '1' && reg != '6' {
        return None;
    }
    let rest = rest.strip_prefix(reg)?.strip_prefix(", #")?.strip_suffix('H')?;
    if rest.is_empty() || !rest.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()) {
        return None;
    }
    Some((reg, i32::from_str_radix(rest, 16).ok()?))
}

fn ror(v: i32, n: i32) -> i32 {
    let n = (n & 0xF) as u32;
    ((v >> n) | (v << (16 - n))) & MASK
}

fn rol(v: i32, n: i32) -> (i32, i32) {
    let n = (n & 0xF) as u32;
    let v = ((v << n) | (v >> (16 - n))) & MASK;
    (v, if (v & 1) == 0 || n == 0 { 0 } else { 1 })
}

fn run(mem: &Memory, start: i32, end: i32, mut r6: i32, mut r1: i32) -> core::result::Result<(i32, i32, i32), EdcErr> {
    let mut a = start;
    loop {
        r1 ^= mem.word(a)?;
        a += 2;
        let (nr1, c) = rol(r1, r6);
        r1 = nr1;
        r6 = (r6 - mem.word(a)? - c) & MASK;
        a += 2;
        r6 ^= r1;
        if a >= end {
            break;
        }
        r1 = (r1 - mem.word(a)? - 1) & MASK;
        a += 2;
        r1 = (r1 + 0xDAAD) & MASK;
        r6 ^= mem.word(a)?;
        a += 2;
        r6 = ror(r6, r1);
        if a >= end {
            break;
        }
    }
    Ok((r6, r1, a))
}

fn solve_tail(mem: &Memory, start: i32, stop: i32, r6s: i32, r1s: i32, r6t: i32, r1t: i32) -> core::result::Result<[u8; 4], EdcErr> {
    let (r6b, r1b, _) = run(mem, start, stop - 4, r6s, r1s)?;
    Ok(pack((r1b - 1 + 0xDAAD - r1t) & MASK, r6b ^ rol(r6t, r1t).0))
}

fn pack(lo: i32, hi: i32) -> [u8; 4] {
    [(lo & 0xFF) as u8, ((lo >> 8) & 0xFF) as u8, (hi & 0xFF) as u8, ((hi >> 8) & 0xFF) as u8]
}

fn slice4(data: &[u8], at: usize) -> core::result::Result<[u8; 4], EdcErr> {
    data.get(at..at + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or(EdcErr::Model)
}

fn find_all(data: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    let mut i = 0;
    while i + needle.len() <= data.len() {
        if data[i..i + needle.len()] == *needle {
            out.push(i);
            i += needle.len();
        } else {
            i += 1;
        }
    }
    out
}

fn find_pattern(data: &[u8], pattern: &[i32]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + pattern.len() <= data.len() {
        let ok = pattern
            .iter()
            .enumerate()
            .all(|(k, p)| *p < 0 || data[i + k] as i32 == *p);
        if ok {
            out.push(i);
            i += pattern.len();
        } else {
            i += 1;
        }
    }
    out
}

fn driver_offsets(data: &[u8]) -> Vec<usize> {
    find_all(data, &SEED_PATTERN)
}

fn driver_entries(data: &[u8]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for off in driver_offsets(data) {
        if out.last().is_some_and(|prev| (off as i32 - *prev as i32) < DRIVER_SPAN) {
            continue;
        }
        out.push(off);
    }
    out
}

fn dataset_bases(data: &[u8]) -> Vec<usize> {
    let n = DATASET_SIGNATURE.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i + n <= data.len() {
        if data[i..i + n] == DATASET_SIGNATURE {
            out.push(i);
        }
        i += 0x1000;
    }
    out
}

fn pop(stack: &mut Vec<Option<i32>>) -> Option<i32> {
    stack.pop().flatten()
}

fn checks_for(
    data: &[u8],
    driver: usize,
    dataset_base: usize,
    bases: &BTreeSet<usize>,
) -> core::result::Result<Vec<Check>, EdcErr> {
    let page = ((FLASH_BASE as usize + dataset_base) >> 14) as i32;
    let mut dpp = Memory::consecutive(page);
    let mut stack: [Vec<Option<i32>>; 4] = Default::default();
    let mut src: Option<i32> = None;
    let mut dst: Option<i32> = None;
    let mut r1 = SEED_R1;
    let mut r6 = SEED_R6;
    let mut r3: Option<i32> = None;
    let mut r0: Option<i32> = None;
    let mut pending: Vec<Range> = Vec::new();
    let mut steps: Vec<Step> = Vec::new();
    let mut last_pre: Option<(usize, i32, i32)> = None;
    let mut post: Vec<Adj> = Vec::new();
    let mut output: Vec<Check> = Vec::new();
    let end = (driver as i32 + DRIVER_SPAN).min(data.len() as i32) as usize;

    for (_off, ins) in decode_all(data, FLASH_BASE as u32, driver, end) {
        let m = ins.mnemonic;
        let ops = ins.operands.as_str();
        if let Some((n, v)) = parse_dpp_imm(ops) {
            if n < 4 {
                if m == "SCXT" {
                    stack[n].push(dpp[n]);
                    dpp[n] = Some(v);
                    continue;
                }
                if m == "MOV" {
                    dpp[n] = Some(v);
                    continue;
                }
                if (m == "ADD" || m == "SUB") && dpp[n].is_some() {
                    dpp[n] = dpp[n].map(|old| if m == "ADD" { old + v } else { old - v });
                    continue;
                }
            }
        }
        if m == "POP" {
            if let Some(n) = parse_dpp_only(ops) {
                if n < 4 {
                    dpp[n] = pop(&mut stack[n]);
                    continue;
                }
            }
        }
        if m == "MOV" && ops == "R1, DPP0" {
            src = dpp[0];
            continue;
        }
        if m == "ADD" {
            if let Some(v) = parse_reg_imm(ops, "R1") {
                if let Some(s) = src {
                    dst = Some(s + v);
                    continue;
                }
            }
        }
        if m == "MOV" && ops == "DPP2, R1" {
            if let Some(d) = dst {
                dpp[2] = Some(d);
                continue;
            }
        }
        if m == "MOV" {
            if let Some(v) = parse_reg_imm(ops, "R3") {
                r3 = Some(v);
                continue;
            }
            if let Some(v) = parse_reg_imm(ops, "R0") {
                r0 = Some(v);
                continue;
            }
        }
        if let Some((g, v)) = parse_r16_imm(ops) {
            if m == "MOV" {
                if g == '1' {
                    r1 = v;
                } else {
                    r6 = v;
                }
                continue;
            }
            if m == "SUB" && g == '1' && v == SEED_R1 {
                if pending.is_empty() {
                    last_pre = None;
                    continue;
                }
                let mut fix_at = None;
                let mut want = None;
                let mut have = None;
                if let Some((pre_at, r6b, r1b)) = last_pre {
                    let mut t1 = SEED_R1;
                    let mut t6 = SEED_R6;
                    for adj in post.iter().rev() {
                        let apply = |x: i32| -> i32 {
                            match adj.mnemonic {
                                "XOR" => x ^ adj.value,
                                "ADD" => (x - adj.value) & MASK,
                                _ => (x + adj.value) & MASK,
                            }
                        };
                        if adj.group == '1' {
                            t1 = apply(t1);
                        } else {
                            t6 = apply(t6);
                        }
                    }
                    fix_at = Some(pre_at);
                    let w = pack((r1b - 1 + 0xDAAD - t1) & MASK, r6b ^ rol(t6, t1).0);
                    want = Some(w);
                    have = Some(slice4(data, pre_at)?);
                }
                output.push(Check {
                    ranges: pending.clone(),
                    state: ((r6 as u32) << 16) | (r1 as u32 & 0xFFFF),
                    fix_at,
                    want,
                    have,
                    satisfied: None,
                    label: String::new(),
                    header_of: None,
                    body_of: None,
                    steps: steps.clone(),
                    post_adjust: post.clone(),
                });
                pending.clear();
                steps.clear();
                last_pre = None;
                post.clear();
                continue;
            }
            if m == "XOR" || m == "ADD" || m == "SUB" || m == "SUBC" {
                if g == '1' {
                    r1 = match m {
                        "XOR" => r1 ^ v,
                        "ADD" => (r1 + v) & MASK,
                        _ => (r1 - v) & MASK,
                    };
                } else {
                    r6 = match m {
                        "XOR" => r6 ^ v,
                        "ADD" => (r6 + v) & MASK,
                        _ => (r6 - v) & MASK,
                    };
                }
                post.push(Adj { mnemonic: m, group: g, value: v });
                continue;
            }
        }
        if m == "CALLS" && ops.starts_with("00H") {
            if let Some(r0_val) = r0 {
                let start = r3.unwrap_or(0);
                let mem = Memory::new(data, dpp);
                let (lo, hi) = match (mem.absolute(start), mem.absolute(r0_val)) {
                    (Some(lo), Some(hi)) if hi > lo => (lo, hi),
                    _ => {
                        r3 = None;
                        r0 = None;
                        continue;
                    }
                };
                let r6_in = r6;
                let r1_in = r1;
                let (nr6, nr1, stop) = match run(&mem, start, r0_val, r6, r1) {
                    Ok(v) => v,
                    Err(_) => {
                        r3 = None;
                        r0 = None;
                        continue;
                    }
                };
                r6 = nr6;
                r1 = nr1;
                let (r6_before, r1_before) = if stop - 4 > start {
                    match run(&mem, start, stop - 4, r6_in, r1_in) {
                        Ok((a, b, _)) => (a, b),
                        Err(_) => (r6_in, r1_in),
                    }
                } else {
                    (r6_in, r1_in)
                };
                let stop_abs = if stop > start {
                    match mem.absolute(stop - 2) {
                        Some(v) => v + 2,
                        None => {
                            r3 = None;
                            r0 = None;
                            continue;
                        }
                    }
                } else {
                    lo
                };
                let f_lo = (lo - FLASH_BASE) as usize;
                let f_stop = (stop_abs - FLASH_BASE) as usize;
                if bases.contains(&f_lo) {
                    let (sr6, sr1, sstop) = run(&mem, start, r0_val, SEED_R6, SEED_R1)?;
                    let (pr6, pr1, _) = run(&mem, start, sstop - 4, SEED_R6, SEED_R1)?;
                    let fix_abs = mem.absolute(sstop - 2).ok_or(EdcErr::Model)? + 2;
                    let fix = fix_abs - FLASH_BASE - 4;
                    let fix_usize = fix as usize;
                    output.push(Check {
                        ranges: vec![Range {
                            start: f_lo,
                            end: (hi - FLASH_BASE) as usize,
                            stop: f_stop,
                        }],
                        state: ((sr6 as u32) << 16) | (sr1 as u32 & 0xFFFF),
                        satisfied: Some(sr1 == SEED_R1 && sr6 == SEED_R6),
                        label: format!("dataset header @0x{f_lo:05X}"),
                        header_of: Some(f_lo),
                        body_of: None,
                        fix_at: Some(fix_usize),
                        want: Some(pack((pr1 - PAD_L_BIAS) & MASK, (PAD_H_XOR ^ pr6) & MASK)),
                        have: Some(slice4(data, fix_usize)?),
                        steps: Vec::new(),
                        post_adjust: Vec::new(),
                    });
                    r3 = Some(stop);
                    r0 = None;
                    continue;
                }
                pending.push(Range {
                    start: f_lo,
                    end: (hi - FLASH_BASE) as usize,
                    stop: f_stop,
                });
                steps.push(Step {
                    dpp,
                    start,
                    end: r0_val,
                    pre_adjust: post.clone(),
                });
                last_pre = Some((f_stop.saturating_sub(4), r6_before, r1_before));
                post.clear();
                r3 = Some(stop);
                r0 = None;
            }
        }
    }
    Ok(output)
}

fn late_check(
    data: &[u8],
    dpps: &[[Option<i32>; 4]],
    bounds: &[(i32, i32)],
    seed: (i32, i32),
    target: (i32, i32),
    label: &str,
) -> core::result::Result<Check, EdcErr> {
    let mut r6 = seed.1;
    let mut r1 = seed.0;
    let mut ranges = Vec::new();
    let mut last_mem: Option<Memory> = None;
    let mut last_start = 0;
    let mut last_stop = 0;
    let mut r6b = 0;
    let mut r1b = 0;
    for (k, &(start, end)) in bounds.iter().enumerate() {
        let mem = Memory::new(data, dpps[k]);
        r6b = r6;
        r1b = r1;
        let (nr6, nr1, stop) = run(&mem, start, end, r6, r1)?;
        r6 = nr6;
        r1 = nr1;
        let stop_off = mem.file_offset(stop - 2)? + 2;
        let start_off = mem.file_offset(start)?;
        let end_off = mem.file_offset(end)?;
        ranges.push(Range {
            start: start_off,
            end: end_off,
            stop: stop_off,
        });
        last_start = start;
        last_stop = stop;
        last_mem = Some(mem);
    }
    let last = last_mem.ok_or(EdcErr::Model)?;
    let fix_at = last.file_offset(last_stop - 4)?;
    Ok(Check {
        ranges,
        state: ((r6 as u32) << 16) | (r1 as u32 & 0xFFFF),
        satisfied: Some(r1 == target.0 && r6 == target.1),
        label: label.to_string(),
        header_of: None,
        body_of: None,
        fix_at: Some(fix_at),
        want: Some(solve_tail(&last, last_start, last_stop, r6b, r1b, target.1, target.0)?),
        have: Some(slice4(data, fix_at)?),
        steps: Vec::new(),
        post_adjust: Vec::new(),
    })
}

fn add_standalone_high_half_checks(data: &[u8], checks: &mut Vec<Check>, explained_sites: &mut BTreeSet<usize>) {
    for at in find_pattern(data, &STANDALONE_HIGH_HALF_PATTERN) {
        let p0 = data[at + 2] as i32;
        let p1 = data[at + 6] as i32;
        let end = data[at + 16] as i32 | ((data[at + 17] as i32) << 8);
        let a = data[at + 34] as i32 | ((data[at + 35] as i32) << 8);
        let b = data[at + 38] as i32 | ((data[at + 39] as i32) << 8);
        if p1 != p0 + 1 || !(8..=0x7FFE).contains(&end) {
            continue;
        }
        let dpp = [Some(p0), Some(p1), Some(p1), Some(p1)];
        let mem = Memory::new(data, dpp);
        let Ok(seed_at) = mem.file_offset(0) else {
            continue;
        };
        if seed_at + 4 > data.len() {
            continue;
        }
        let seed_r1 = data[seed_at] as i32 | ((data[seed_at + 1] as i32) << 8);
        let seed_r6 = data[seed_at + 2] as i32 | ((data[seed_at + 3] as i32) << 8);
        let Ok(check) = late_check(data, &[dpp], &[(0, end)], (seed_r1, seed_r6), (a, b), "code high half") else {
            continue;
        };
        let duplicate = checks.iter().any(|c| {
            c.fix_at == check.fix_at
                && c.want == check.want
                && c.ranges == check.ranges
        });
        if duplicate {
            continue;
        }
        checks.push(check);
        explained_sites.insert(at + 28);
    }
}

type ChecksResult = (Vec<Check>, Vec<usize>, BTreeSet<usize>);
type ReportMeta = (Vec<usize>, BTreeSet<usize>);

fn all_checks(data: &[u8]) -> core::result::Result<ChecksResult, EdcErr> {
    let datasets = dataset_bases(data);
    let mut checks = Vec::new();
    let mut explained_sites = BTreeSet::new();
    add_standalone_high_half_checks(data, &mut checks, &mut explained_sites);
    let bases: BTreeSet<usize> = datasets.iter().copied().collect();
    let mut seen = BTreeSet::new();
    for driver in driver_entries(data) {
        for &b in &datasets {
            for c in checks_for(data, driver, b, &bases)? {
                let key = format!(
                    "{}|{:?}|{}",
                    c.label,
                    c.fix_at,
                    c.ranges
                        .iter()
                        .map(|r| format!("{}-{}", r.start, r.stop))
                        .collect::<Vec<_>>()
                        .join(",")
                );
                if seen.insert(key) {
                    checks.push(c);
                }
            }
        }
    }
    Ok((checks, datasets, explained_sites))
}

fn unexplained_worker_calls(
    data: &[u8],
    checks: &[Check],
    explained_sites: &BTreeSet<usize>,
) -> core::result::Result<Vec<usize>, EdcErr> {
    let mut out = Vec::new();
    let drivers = driver_offsets(data);
    let sweep = find_pattern(data, &CLASSIC_SWEEP_PATTERN);
    for site in find_all(data, &WORKER_CALL) {
        if explained_sites.contains(&site) {
            continue;
        }
        if site + 6 <= data.len() && data[site + 4] == 0xDB && data[site + 5] == 0x00 {
            continue;
        }
        if drivers.iter().any(|d0| {
            let d0 = *d0 as i32;
            let site = site as i32;
            d0 - 0x40 <= site && site <= d0 + DRIVER_SPAN
        }) {
            continue;
        }
        if sweep.iter().any(|s0| {
            let s0 = *s0 as i32;
            let site = site as i32;
            s0 - 0x20 <= site && site <= s0 + CLASSIC_SWEEP_PATTERN.len() as i32
        }) {
            continue;
        }
        // A call already covered by a modelled check range adds no constraint.
        let covered = checks.iter().any(|c| {
            c.ranges.iter().any(|r| {
                // resolve absolute page is approximated only for the exact
                // synthetic standalone calls already recorded above.
                r.start <= site && site < r.end && !c.label.is_empty()
            })
        });
        if covered {
            continue;
        }
        out.push(site);
    }
    Ok(out)
}

fn unchecked_datasets(data: &[u8], checks: &[Check], datasets: &[usize]) -> Vec<(usize, String)> {
    let _ = data;
    let bases: Vec<usize> = {
        let mut v = datasets.to_vec();
        v.sort_unstable();
        v
    };
    let mut have_header = BTreeSet::new();
    let mut have_body = BTreeSet::new();
    for c in checks {
        if let Some(h) = c.header_of {
            have_header.insert(h);
            continue;
        }
        if let Some(b) = c.body_of {
            have_body.insert(b);
            continue;
        }
        if !c.label.is_empty() || c.ranges.is_empty() {
            continue;
        }
        let start = c.ranges[0].start;
        if let Some(base) = bases.iter().rev().find(|b| **b <= start) {
            if start > *base {
                have_body.insert(*base);
            }
        }
    }
    let mut out = Vec::new();
    for b in bases {
        let mut missing = Vec::new();
        if !have_header.contains(&b) {
            missing.push("header");
        }
        if !have_body.contains(&b) {
            missing.push("body");
        }
        if !missing.is_empty() {
            out.push((b, missing.join(" and ")));
        }
    }
    out
}

fn shared_tail_pair(checks: &[Check], at: usize) -> Option<(usize, usize)> {
    let group: Vec<usize> = checks
        .iter()
        .enumerate()
        .filter(|(_, c)| c.fix_at == Some(at))
        .map(|(i, _)| i)
        .collect();
    if group.len() != 2 {
        return None;
    }
    let standalone = group
        .iter()
        .copied()
        .find(|&i| checks[i].label == "code high half" && checks[i].ranges.len() == 1)?;
    let chain = group
        .iter()
        .copied()
        .find(|&i| checks[i].ranges.len() >= 2 && checks[i].label.is_empty())?;
    if checks[standalone].ranges[0].stop != checks[chain].ranges.last()?.stop {
        return None;
    }
    checks[standalone].want?;
    Some((standalone, chain))
}

fn adjust(state: (i32, i32), adj: &Adj, inverse: bool) -> (i32, i32) {
    let apply = |x: i32| -> i32 {
        if adj.mnemonic == "XOR" {
            x ^ adj.value
        } else {
            let add = adj.mnemonic == "ADD";
            if add != inverse {
                (x + adj.value) & MASK
            } else {
                (x - adj.value) & MASK
            }
        }
    };
    if adj.group == '1' {
        (state.0, apply(state.1))
    } else {
        (apply(state.0), state.1)
    }
}

fn run_back(mem: &Memory, start: i32, end: i32, r6: i32, r1: i32) -> Vec<(i32, i32)> {
    let mut steps: Vec<(bool, i32, i32)> = Vec::new();
    let mut a = start;
    loop {
        steps.push((true, a, a + 2));
        a += 4;
        if a >= end {
            break;
        }
        steps.push((false, a, a + 2));
        a += 4;
        if a >= end {
            break;
        }
    }
    let mut states: Vec<(i32, i32)> = vec![(r6, r1)];
    for &(first, a0, a1) in steps.iter().rev() {
        let Ok(w0) = mem.word(a0) else { break };
        let Ok(w1) = mem.word(a1) else { break };
        let mut next: Vec<(i32, i32)> = Vec::new();
        for &(s6, s1) in &states {
            if first {
                let mid = s6 ^ s1;
                for c in 0..=1 {
                    let before6 = (mid + w1 + c) & MASK;
                    let n = before6 & 0xF;
                    let expected_c = if (s1 & 1) == 0 || n == 0 { 0 } else { 1 };
                    if expected_c == c {
                        next.push((before6, ror(s1, n) ^ w0));
                    }
                }
            } else {
                let before1 = (s1 - 0xDAAD + w0 + 1) & MASK;
                next.push((rol(s6, s1).0 ^ w1, before1));
            }
        }
        next.sort_unstable();
        next.dedup();
        next.truncate(1 << 18);
        states = next;
    }
    states
}

fn solve_shared_tail(buf: &mut [u8], checks: &[Check], at: usize) -> bool {
    let Some((standalone_idx, chain_idx)) = shared_tail_pair(checks, at) else {
        return false;
    };
    let standalone = &checks[standalone_idx];
    let chain = &checks[chain_idx];
    let mut changed = false;
    if let Some(want) = standalone.want {
        if buf.get(at..at + 4) != Some(want.as_slice()) {
            if let Some(dst) = buf.get_mut(at..at + 4) {
                dst.copy_from_slice(&want);
                changed = true;
            }
        }
    }
    let steps = &chain.steps;
    if steps.len() != chain.ranges.len() || steps.len() < 2 {
        return changed;
    }
    let n = steps.len();
    let forward = |data: &[u8], from: usize, to: usize, mut state: (i32, i32)| -> (i32, i32) {
        for step in steps.iter().take(to).skip(from) {
            for adj in &step.pre_adjust {
                state = adjust(state, adj, false);
            }
            let mem = Memory::new(data, step.dpp);
            if let Ok((r6, r1, _)) = run(&mem, step.start, step.end, state.0, state.1) {
                state = (r6, r1);
            }
        }
        state
    };
    let mut end = (SEED_R6, SEED_R1);
    for adj in chain.post_adjust.iter().rev() {
        end = adjust(end, adj, true);
    }
    let last_step = &steps[n - 1];
    let spare_at = (chain.ranges[n - 2].stop as isize - 4).max(0) as usize;
    let mut before = forward(buf, 0, n - 2, (SEED_R6, SEED_R1));
    for adj in &steps[n - 2].pre_adjust {
        before = adjust(before, adj, false);
    }
    let last_mem = Memory::new(buf, last_step.dpp);
    for &(b6, b1) in &run_back(&last_mem, last_step.start, last_step.end, end.0, end.1) {
        let mut want = (b6, b1);
        for adj in last_step.pre_adjust.iter().rev() {
            want = adjust(want, adj, true);
        }
        let pen = &steps[n - 2];
        let pen_mem = Memory::new(buf, pen.dpp);
        let stop16 = pen.start + (chain.ranges[n - 2].stop as i32 - chain.ranges[n - 2].start as i32);
        let Ok(tail) = solve_tail(&pen_mem, pen.start, stop16, before.0, before.1, want.0, want.1) else {
            continue;
        };
        let mut trial = buf.to_vec();
        if spare_at + 4 > trial.len() {
            continue;
        }
        trial[spare_at..spare_at + 4].copy_from_slice(&tail);
        let mut final_state = forward(&trial, 0, n, (SEED_R6, SEED_R1));
        for adj in &chain.post_adjust {
            final_state = adjust(final_state, adj, false);
        }
        if final_state == (SEED_R6, SEED_R1) {
            if buf.get(spare_at..spare_at + 4) != Some(tail.as_slice()) {
                buf[spare_at..spare_at + 4].copy_from_slice(&tail);
                changed = true;
            }
            break;
        }
    }
    changed
}

fn unexplained_calls_using(data: &[u8], checks: &[Check]) -> core::result::Result<Vec<usize>, EdcErr> {
    // Rebuild the explained-site audit from the standalone patterns.
    let mut explained = BTreeSet::new();
    for at in find_pattern(data, &STANDALONE_HIGH_HALF_PATTERN) {
        explained.insert(at + 28);
    }
    unexplained_worker_calls(data, checks, &explained)
}

fn evaluate(data: &[u8]) -> core::result::Result<ChecksResult, EdcErr> {
    all_checks(data)
}

fn analyse(image: &[u8]) -> (Result, Option<ReportMeta>) {
    if image.len() != IMAGE_SIZE {
        return (
            Result {
                reason: format!("Not a 512 KB EDC15 flash image ({} bytes).", image.len()),
                ..Default::default()
            },
            None,
        );
    }
    let datasets = dataset_bases(image);
    if datasets.is_empty() {
        return (
            Result {
                reason: "No V4.1 dataset found -- not an EDC15 V4.1 flash image.".into(),
                ..Default::default()
            },
            None,
        );
    }
    if driver_offsets(image).is_empty() {
        return (
            Result {
                reason: "This EDC15 image's V4.1 verify driver could not be read, so its real checksum ranges are unknown. The image is NOT reported as valid and will not be corrected.".into(),
                ..Default::default()
            },
            None,
        );
    }
    let Ok((checks, bases, explained)) = all_checks(image) else {
        return (
            Result {
                reason: "This EDC15 image's V4.1 verify driver could not be read, so its real checksum ranges are unknown. The image is NOT reported as valid and will not be corrected.".into(),
                ..Default::default()
            },
            None,
        );
    };
    if checks.is_empty() {
        return (
            Result {
                reason: "This EDC15 image's V4.1 verify driver could not be read, so its real checksum ranges are unknown. The image is NOT reported as valid and will not be corrected.".into(),
                ..Default::default()
            },
            None,
        );
    }
    let failed = checks.iter().filter(|c| !c.ok()).count();
    let res = Result {
        supported: true,
        reason: String::new(),
        checks,
        datasets: bases.clone(),
        valid: failed == 0,
        corrected: false,
        words_corrected: 0,
        refused_reason: String::new(),
    };
    (res, Some((bases, explained)))
}

/// Check every modelled condition without modifying `image`.
pub fn verify(image: &[u8]) -> Result {
    analyse(image).0
}

fn correction_words(checks: &[Check]) -> BTreeSet<usize> {
    let mut words = BTreeSet::new();
    for c in checks {
        if let Some(at) = c.fix_at {
            words.insert(at);
            if shared_tail_pair(checks, at).is_some() {
                if let Some(chain) = checks
                    .iter()
                    .find(|c| c.fix_at == Some(at) && c.ranges.len() >= 2 && c.label.is_empty())
                {
                    if chain.ranges.len() >= 2 {
                        let spare = chain.ranges[chain.ranges.len() - 2].stop as isize - 4;
                        if spare >= 0 {
                            words.insert(spare as usize);
                        }
                    }
                }
            }
        }
    }
    words
}

/// Verify and, when needed, solve/write only the 4-byte correction words.
/// Refuses (leaving `image` untouched) on unexplained worker calls, missing
/// dataset checks, conflicting correction words or non-convergence.
pub fn verify_and_correct(image: &mut [u8]) -> Result {
    let (result, report) = analyse(image);
    if !result.supported || result.valid {
        return result;
    }
    let Some((_bases, _explained)) = report else {
        return result;
    };
    let loose = match unexplained_calls_using(image, &result.checks) {
        Ok(v) => v,
        Err(_) => {
            return Result {
                refused_reason: "the checksum model failed while correcting. The image was NOT modified.".into(),
                ..result
            };
        }
    };
    if !loose.is_empty() {
        let sites = loose
            .iter()
            .map(|a| format!("0x{a:05X}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Result {
            refused_reason: format!(
                "this image uses the checksum worker at {sites}, and the model cannot account for it. The image was NOT modified."
            ),
            ..result
        };
    }
    let missing = unchecked_datasets(image, &result.checks, &result.datasets);
    if !missing.is_empty() {
        let text = missing
            .iter()
            .map(|(b, m)| format!("{m} check for the dataset at 0x{b:05X}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Result {
            refused_reason: format!(
                "the driver checks every dataset in both stages, but the model found no {text}. The image was NOT modified."
            ),
            ..result
        };
    }
    let mut want: HashMap<usize, [u8; 4]> = HashMap::new();
    let mut shared = BTreeSet::new();
    for c in &result.checks {
        if let (Some(at), Some(w)) = (c.fix_at, c.want) {
            if let Some(other) = want.get(&at) {
                if *other != w {
                    if shared_tail_pair(&result.checks, at).is_none() {
                        return Result {
                            refused_reason: format!(
                                "two checks want different bytes at 0x{at:05X}, so this image cannot be corrected safely. The image was NOT modified."
                            ),
                            ..result
                        };
                    }
                    shared.insert(at);
                }
            }
            want.insert(at, w);
        }
    }
    let mut buf = image.to_vec();
    for _pass in 0..8 {
        let Ok((checks, _bases, _explained)) = evaluate(&buf) else {
            break;
        };
        if checks.iter().all(|c| c.ok()) {
            let words = correction_words(&result.checks);
            let changed = words
                .iter()
                .filter(|at| {
                    image.get(**at..**at + 4) != buf.get(**at..**at + 4)
                })
                .count();
            image.copy_from_slice(&buf);
            return Result {
                corrected: true,
                words_corrected: changed,
                ..result
            };
        }
        let mut changed = false;
        for &at in &shared {
            changed |= solve_shared_tail(&mut buf, &checks, at);
        }
        for c in &checks {
            if let (Some(at), Some(w)) = (c.fix_at, c.want) {
                if !shared.contains(&at) && buf.get(at..at + 4) != Some(w.as_slice()) {
                    if let Some(dst) = buf.get_mut(at..at + 4) {
                        dst.copy_from_slice(&w);
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    if let Ok((checks, _, _)) = evaluate(&buf) {
        if !checks.is_empty() && checks.iter().all(|c| c.ok()) {
            let words = correction_words(&result.checks);
            let changed = words
                .iter()
                .filter(|at| image.get(**at..**at + 4) != buf.get(**at..**at + 4))
                .count();
            image.copy_from_slice(&buf);
            return Result {
                corrected: true,
                words_corrected: changed,
                ..result
            };
        }
    }
    Result {
        refused_reason: "the correction did not converge; the image was NOT modified.".into(),
        ..result
    }
}

/// Decode one C166 instruction; used by the upstream decoder idiom vectors and
/// kept public for conformance checks.
pub fn decode_c166(code: &[u8]) -> (String, String, usize) {
    let ins = decode_one(code, 0, 0x80000);
    (ins.mnemonic.to_string(), ins.operands, ins.len)
}
