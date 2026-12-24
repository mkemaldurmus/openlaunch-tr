//! SecurityAccess (0x27) seed→key algorithms ported from
//! [UnlockECU](https://github.com/jglim/UnlockECU) by jglim (MIT License,
//! Copyright (c) 2019 Wei Lim / UnlockECU contributors; see below).
//!
//! Permission is hereby granted to use, copy, modify and merge these
//! algorithms with attribution. Parameter conventions mirror the C#
//! providers: `K` parameters are big-endian byte strings as stored in
//! ECU definition files. The `sim` entry is this crate's own simulator
//! key (XOR `A5 5A A5 5A`) and is NOT part of UnlockECU.
//!
//! Wire these into the UDS flow via
//! `UdsClient::security_access(id, level, |seed| unlock(algo, seed, params))`.

/// One seed/key algorithm in the catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeedKeyAlgo {
    pub id: &'static str,
    /// Upstream provider class name.
    pub name: &'static str,
    /// Required seed length in bytes (0 = any length).
    pub seed_len: usize,
    /// Produced key length in bytes (0 = same as seed).
    pub key_len: usize,
    /// Parameter layout accepted by [`unlock`].
    pub param_desc: &'static str,
    pub description: &'static str,
}

/// Algorithm catalog (port order follows the upstream Security folder).
pub static SEEDKEY_ALGOS: &[SeedKeyAlgo] = &[
    SeedKeyAlgo {
        id: "sim",
        name: "SimulatorKey (crate-internal)",
        seed_len: 0,
        key_len: 0,
        param_desc: "none",
        description: "In-memory simulator key: seed XOR A5 5A A5 5A repeating",
    },
    SeedKeyAlgo {
        id: "esp9212",
        name: "ESP9212Algo1",
        seed_len: 2,
        key_len: 2,
        param_desc: "none",
        description: "ESP9212: div4/xor/mul8/xor on the 16-bit seed",
    },
    SeedKeyAlgo {
        id: "esp-level1",
        name: "ESPSecurityAlgoLevel1",
        seed_len: 2,
        key_len: 2,
        param_desc: "none",
        description: "ESP level 1: 4*((seed>>3)^seed)^seed",
    },
    SeedKeyAlgo {
        id: "array-reverse",
        name: "ArrayReverseAlgo",
        seed_len: 0,
        key_len: 0,
        param_desc: "none",
        description: "Key is the reversed seed",
    },
    SeedKeyAlgo {
        id: "rbtm",
        name: "RBTM",
        seed_len: 4,
        key_len: 4,
        param_desc: "none",
        description: "Identity: key equals seed (4 bytes)",
    },
    SeedKeyAlgo {
        id: "hu45",
        name: "HU45Algo",
        seed_len: 2,
        key_len: 2,
        param_desc: "none",
        description: "HU45 radio algorithm",
    },
    SeedKeyAlgo {
        id: "xor",
        name: "XorAlgo",
        seed_len: 0,
        key_len: 0,
        param_desc: "K: xor key bytes, same length as seed",
        description: "Generic XOR with per-ECU key bytes",
    },
    SeedKeyAlgo {
        id: "vgs",
        name: "VGSSecurityAlgo",
        seed_len: 4,
        key_len: 4,
        param_desc: "K: 4-byte crypto key (big-endian)",
        description: "VGS: key = K * (K ^ seed)",
    },
    SeedKeyAlgo {
        id: "daimler-standard",
        name: "DaimlerStandardSecurityAlgo",
        seed_len: 8,
        key_len: 4,
        param_desc: "K: 4-byte crypto key (big-endian)",
        description: "Daimler standard: LCG over both seed halves XOR K",
    },
    SeedKeyAlgo {
        id: "honda",
        name: "HondaAlgo1",
        seed_len: 2,
        key_len: 2,
        param_desc: "K: xor u16BE | mul u16BE | mod u16BE (6 bytes)",
        description: "Honda: ((seed*mul) mod mod) ^ (xor+seed)",
    },
    SeedKeyAlgo {
        id: "hyundai-simk",
        name: "HyundaiSIMKAlgo",
        seed_len: 2,
        key_len: 2,
        param_desc: "K: 2-byte big-endian start value",
        description: "Hyundai SIMK: 36x (key = (key<<1) ^ seed)",
    },
    SeedKeyAlgo {
        id: "edc15-lvl41",
        name: "Edc15KeyAlgorithms",
        seed_len: 4,
        key_len: 4,
        param_desc: "authKey u32BE | controlWord u32BE (8 bytes)",
        description: "VAG EDC15 level 0x41 5-round key mixer (vag-kw1281test port)",
    },
    SeedKeyAlgo {
        id: "ic204",
        name: "IC204",
        seed_len: 8,
        key_len: 8,
        param_desc: "access level u8 | Salt 8 bytes (9 bytes)",
        description: "Mercedes W204 IC204 cluster: salt transform + LFSR + 2-round Feistel",
    },
    SeedKeyAlgo {
        id: "marquardt",
        name: "MarquardtSecurityAlgo",
        seed_len: 4,
        key_len: 4,
        param_desc: "const_M u32BE | const_C u32BE | const_A u32BE (12 bytes)",
        description: "Marquardt: C + (seed * A) mod M",
    },
    SeedKeyAlgo {
        id: "powertrain-bosch-conti-1",
        name: "PowertrainBoschContiSecurityAlgo1",
        seed_len: 2,
        key_len: 2,
        param_desc: "Mask u16BE (2 bytes) followed by ubTable bytes (>=8)",
        description: "Bosch/Continental powertrain table multiply",
    },
    SeedKeyAlgo {
        id: "powertrain",
        name: "PowertrainSecurityAlgo",
        seed_len: 4,
        key_len: 4,
        param_desc: "Matrix 8x4 (32 bytes row-major) | i1..i6 (6 bytes) | j1..j6 (6 bytes)",
        description: "Matrix/bit powertrain algorithm (VW group style)",
    },
    SeedKeyAlgo {
        id: "psa",
        name: "PSA/Stellantis (ludwig-v)",
        seed_len: 4,
        key_len: 4,
        param_desc: "app key 2 bytes BE (default 0000; see psa_app_key table)",
        description: "PSA transform pair over seed halves with per-ECU app key",
    },
    SeedKeyAlgo {
        id: "vw-sa2",
        name: "VW/Audi SA2 bytecode VM (bri3d/sa2_seed_key)",
        seed_len: 4,
        key_len: 4,
        param_desc: "SA2 bytecode tape from the FRF/ODX flash container",
        description: "VW/Audi SA2 seed-key VM: runs the bytecode script on the 32-bit seed",
    },
];

// Per-ECU PSA application keys (see `psa_keys.inc` for provenance).
include!("psa_keys.inc");

/// All published app keys for a PSA ECU name (case-insensitive).
pub fn psa_app_keys(ecu: &str) -> Option<&'static [u16]> {
    let wanted = ecu.trim().to_ascii_uppercase();
    PSA_KEYS
        .iter()
        .find(|(name, _)| name.trim().to_ascii_uppercase() == wanted)
        .map(|(_, keys)| *keys)
}

/// First published app key for a PSA ECU name.
pub fn psa_app_key(ecu: &str) -> Option<u16> {
    psa_app_keys(ecu).and_then(|keys| keys.first().copied())
}

/// Find an algorithm by catalog id (case-insensitive).
pub fn by_id(id: &str) -> Option<&'static SeedKeyAlgo> {
    SEEDKEY_ALGOS.iter().find(|a| a.id.eq_ignore_ascii_case(id))
}

fn be16(bytes: &[u8]) -> u16 {
    u16::from_be_bytes([bytes[0], bytes[1]])
}

fn be32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn get_bit(byte: u8, pos: usize) -> u32 {
    ((byte >> pos) & 1) as u32
}

/// Right-rotate a byte range (treated as one big-endian bitfield) by 1 bit.
fn ic204_rotate_right_array(buf: &mut [u8], offset: usize, length: usize) {
    if length == 0 || length > 8 {
        return;
    }
    let mut carries = [0u8; 8];
    for i in 0..length {
        carries[i] = buf[offset + i] & 1;
    }
    for i in 0..length {
        let carry_idx = if i == 0 { length - 1 } else { i - 1 };
        let mut shifted = (buf[offset + i] >> 1) & 0x7F;
        if carries[carry_idx] != 0 {
            shifted |= 0x80;
        }
        buf[offset + i] = shifted;
    }
}

/// FUN_00180bd2 of the UnlockECU IC204 provider: derive the 8-byte LFSR state
/// from the 8-byte per-ECU salt.
fn ic204_salt_transform(salt: &[u8], output: &mut [u8; 8]) {
    let mut local = [0u8; 0x14];
    local[0x0C..0x14].copy_from_slice(salt);
    for i in 0..4 {
        local[i] = local[0x10 + i];
    }
    for i in 0..4 {
        local[0x04 + i] = local[0x0C + i];
    }
    for i in 0..4 {
        local[0x08 + i] = local[i];
    }
    let (t0, t1, t2, t3) = (local[0x08], local[0x09], local[0x0A], local[0x0B]);
    local[0x02] = t0;
    local[0x00] = t1;
    local[0x01] = t3;
    local[0x03] = t2;
    let rotate_count = (t2 & 0x0F) + 1;
    for _ in 0..rotate_count {
        ic204_rotate_right_array(&mut local, 0, 4);
    }
    let rotate_count = (local[0x0B] & 0x0F) + 1;
    for _ in 0..rotate_count {
        ic204_rotate_right_array(&mut local, 0x08, 4);
    }
    for i in 0..4 {
        local[i] ^= local[0x08 + i];
    }
    for i in 0..4 {
        local[0x08 + i] = local[0x04 + i];
    }
    let (t0, t1, t2, t3) = (local[0x08], local[0x09], local[0x0A], local[0x0B]);
    local[0x06] = t0;
    local[0x04] = t1;
    local[0x05] = t3;
    local[0x07] = t2;
    let rotate_count = (local[0x0A] & 0x0F) + 1;
    for _ in 0..rotate_count {
        ic204_rotate_right_array(&mut local, 0x04, 4);
    }
    let rotate_count = (local[0x0B] & 0x0F) + 1;
    for _ in 0..rotate_count {
        ic204_rotate_right_array(&mut local, 0x08, 4);
    }
    for i in 0..4 {
        local[0x04 + i] ^= local[0x08 + i];
    }
    for i in 0..4 {
        local[0x10 + i] = local[i];
    }
    for i in 0..4 {
        local[0x0C + i] = local[0x04 + i];
    }
    output.copy_from_slice(&local[0x0C..0x14]);
}

fn ic204_lfsr_feedback(ws: &mut [u8]) {
    let mut fb = (ws[0x08] >> 3) & 1;
    fb ^= ws[0x09] & 1;
    fb ^= (ws[0x0A] >> 1) & 1;
    fb ^= (ws[0x0B] >> 7) & 1;
    fb ^= (ws[0x0C] >> 5) & 1;
    fb ^= (ws[0x0D] >> 2) & 1;
    fb ^= (ws[0x0E] >> 6) & 1;
    fb ^= (ws[0x0F] >> 4) & 1;
    ws[0x0F] = (ws[0x0F] & 0x7F) | ((fb & 1) << 7);
}

fn ic204_le32_load(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

fn ic204_le32_store(buf: &mut [u8], offset: usize, val: u32) {
    buf[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
}

/// Port of `vag-kw1281test/EDC15/Edc15KeyAlgorithms.cs`
/// (`ComputeLvl41Key`, MIT): derive the 4-byte EDC15 level 0x41 security key
/// from the 4-byte seed, fixed auth key and mutable control word. Returns the
/// key as two big-endian 16-bit words.
pub fn edc15_lvl41_key(auth_key: u32, control_word: u32, seed: &[u8; 4]) -> [u8; 4] {
    let mask: u32 = 0xFFFF;
    let mut low_word = ((seed[0] as u32) << 8) + seed[1] as u32;
    let mut high_word = ((seed[2] as u32) << 8) + seed[3] as u32;
    let key_hi = auth_key >> 16;
    let key_lo = auth_key & mask;
    let mut control_word = control_word;
    for _ in 0..5 {
        let top_bit = low_word & 0x8000;
        low_word <<= 1;
        if top_bit == 0 {
            low_word &= 0xFFFE;
            low_word |= (high_word & 0x8000) >> 15;
            high_word <<= 1;
        } else {
            let double_high = high_word.wrapping_add(high_word);
            low_word &= 0xFFFE;
            control_word = ((double_high & 0xFF) | 1).wrapping_add(control_word & 0xFFFFFF00);
            control_word = (control_word & 0xFFFF00FF) | double_high;
            let folded_high = (high_word & mask).wrapping_add(double_high & 0xFFFF_0000);
            let new_low_word = (folded_high & 0xFFFF_0000)
                .wrapping_add((folded_high & mask) >> 15)
                | low_word;
            control_word ^= key_hi;
            let new_low_word = new_low_word ^ key_lo;
            high_word = control_word;
            low_word = new_low_word;
        }
    }
    low_word &= mask;
    high_word &= mask;
    [
        (low_word >> 8) as u8,
        low_word as u8,
        (high_word >> 8) as u8,
        high_word as u8,
    ]
}

/// Port of UnlockECU `Security/IC204.cs` (`GenerateKey`). `params` layout is
/// the UDS SecurityAccess level byte followed by the 8-byte `Salt` value from
/// `db.json`.
fn ic204_generate_key(seed: &[u8], salt: &[u8], access_level: u8) -> Option<Vec<u8>> {
    if seed.len() != 8 || salt.len() != 8 {
        return None;
    }
    let level: usize = match access_level {
        0x01 => 1,
        0x03 => 3,
        0x09 => 5,
        0x0D => 7,
        other => (other as usize).div_ceil(2),
    };
    if !(1..=7).contains(&level) {
        return None;
    }
    let mut ws = [0u8; 0x20];
    ws[0x10] = seed[7];
    ws[0x11] = seed[4];
    ws[0x12] = seed[3];
    ws[0x13] = seed[6];
    ws[0x14] = seed[5];
    ws[0x15] = seed[1];
    ws[0x16] = seed[0];
    ws[0x17] = seed[2];

    let lfsr_count = (ws[0x10 + level] & 0x07) as usize + 2;
    let mut lfsr_state = [0u8; 8];
    ic204_salt_transform(salt, &mut lfsr_state);
    ws[0x08..0x10].copy_from_slice(&lfsr_state);
    for _ in 0..lfsr_count {
        ic204_lfsr_feedback(&mut ws);
        ic204_rotate_right_array(&mut ws, 0x08, 8);
    }
    let seed_snapshot = ws[0x10..0x18].to_vec();
    ws[0x00..0x08].copy_from_slice(&seed_snapshot);

    for _ in 0..2 {
        for i in 0..4 {
            ws[0x10 + i] ^= ws[0x14 + i];
        }
        let rot_count = (ws[level] & 0x03) as usize + 1;
        for _ in 0..rot_count {
            ic204_rotate_right_array(&mut ws, 0x10, 4);
        }
        let val_a = ic204_le32_load(&ws, 0x10);
        let val_b = ic204_le32_load(&ws, 0x08);
        ic204_le32_store(&mut ws, 0x10, val_a.wrapping_add(val_b));
        let tmp = ws[0x00..0x04].to_vec();
        ws[0x14..0x18].copy_from_slice(&tmp);
        let tmp = ws[0x10..0x18].to_vec();
        ws[0x00..0x08].copy_from_slice(&tmp);

        for i in 0..4 {
            ws[0x10 + i] ^= ws[0x14 + i];
        }
        let rot_count = (ws[level] & 0x03) as usize + 1;
        for _ in 0..rot_count {
            ic204_rotate_right_array(&mut ws, 0x10, 4);
        }
        let val_a = ic204_le32_load(&ws, 0x10);
        let val_b = ic204_le32_load(&ws, 0x0C);
        ic204_le32_store(&mut ws, 0x10, val_a.wrapping_add(val_b));
        let tmp = ws[0x00..0x04].to_vec();
        ws[0x14..0x18].copy_from_slice(&tmp);
        let tmp = ws[0x10..0x18].to_vec();
        ws[0x00..0x08].copy_from_slice(&tmp);
    }

    let mut out = vec![0u8; 8];
    out[0] = ws[3];
    out[1] = ws[5];
    out[2] = ws[6];
    out[3] = ws[1];
    out[4] = ws[0];
    out[5] = ws[7];
    out[6] = ws[4];
    out[7] = ws[2];
    Some(out)
}

/// Derive a key from `seed` with algorithm `algo` and definition
/// parameters `params`. Returns `None` on unknown algorithm, wrong seed
/// length, or missing/invalid parameters.
pub fn unlock(algo: &str, seed: &[u8], params: &[u8]) -> Option<Vec<u8>> {
    let spec = by_id(algo)?;
    if spec.seed_len != 0 && seed.len() != spec.seed_len {
        return None;
    }
    match spec.id {
        "sim" => Some(crate::sim::sim_key_for_seed(seed)),
        "esp9212" => {
            let snapshot = be16(seed) as u32;
            let mut val = snapshot / 4;
            val ^= snapshot;
            val = val.wrapping_mul(8);
            val ^= snapshot;
            Some(vec![(val >> 8) as u8, val as u8])
        }
        "esp-level1" => {
            let seed_int = be16(seed) as u32;
            let key = 4u32.wrapping_mul((seed_int >> 3) ^ seed_int) ^ seed_int;
            Some(vec![(key >> 8) as u8, key as u8])
        }
        "array-reverse" => Some(seed.iter().rev().copied().collect()),
        "rbtm" => Some(seed.to_vec()),
        "hu45" => {
            let partial = !(seed[0] as i32 + ((seed[1] as i32) << 8)) - 0x307;
            Some(vec![(partial >> 8) as u8, (!(seed[0] as i32) - 7) as u8])
        }
        "xor" => {
            if seed.len() != params.len() {
                return None;
            }
            Some(
                seed.iter()
                    .zip(params.iter())
                    .map(|(s, k)| s ^ k)
                    .collect(),
            )
        }
        "vgs" => {
            if params.len() < 4 {
                return None;
            }
            let crypto_key = be32(&params[..4]) as u64;
            let seed_value = be32(seed) as u64;
            let key = crypto_key.wrapping_mul(crypto_key ^ seed_value) as u32;
            Some(key.to_be_bytes().to_vec())
        }
        "daimler-standard" => {
            if params.len() < 4 {
                return None;
            }
            let crypto_key = be32(&params[..4]) as u64;
            let seed_a = be32(&seed[0..4]) as u64;
            let seed_b = be32(&seed[4..8]) as u64;
            let key = (1103515245u64.wrapping_mul(seed_a).wrapping_add(12345)
                ^ 1103515245u64.wrapping_mul(seed_b).wrapping_add(12345)
                ^ crypto_key) as u32;
            Some(key.to_be_bytes().to_vec())
        }
        "honda" => {
            if params.len() < 6 {
                return None;
            }
            let k0_xor = be16(&params[0..2]) as i32;
            let k1_mul = be16(&params[2..4]) as i32;
            let k2_mod = be16(&params[4..6]) as i32;
            let seed_value = be16(seed) as i32;
            let mut key = seed_value.wrapping_mul(k1_mul);
            if k2_mod != 0 {
                key %= k2_mod;
            }
            key ^= k0_xor + seed_value;
            key &= 0xFFFF;
            Some((key as u16).to_be_bytes().to_vec())
        }
        "hyundai-simk" => {
            if params.len() != 2 {
                return None;
            }
            let seed_value = be16(seed) as u32;
            let mut key = be16(params) as u32;
            for _ in 0..0x24 {
                key = ((key << 1) ^ seed_value) & 0xFFFF;
            }
            Some((key as u16).to_be_bytes().to_vec())
        }
        "edc15-lvl41" => {
            if params.len() != 8 {
                return None;
            }
            let seed: [u8; 4] = seed.try_into().ok()?;
            Some(edc15_lvl41_key(be32(&params[0..4]), be32(&params[4..8]), &seed).to_vec())
        }
        "ic204" => {
            if params.len() != 9 {
                return None;
            }
            ic204_generate_key(seed, &params[1..9], params[0])
        }
        "marquardt" => {
            if params.len() < 12 {
                return None;
            }
            let const_m = be32(&params[0..4]);
            if const_m == 0 {
                return None;
            }
            let const_c = be32(&params[4..8]);
            let const_a = be32(&params[8..12]);
            let seed_value = be32(seed);
            let key = const_c.wrapping_add(seed_value.wrapping_mul(const_a) % const_m);
            Some(key.to_be_bytes().to_vec())
        }
        "powertrain-bosch-conti-1" => {
            if params.len() < 2 + 8 {
                return None;
            }
            let mask = be16(&params[0..2]) as u32;
            let table = &params[2..];
            let seed_value = be16(seed) as u32;
            let sw1 = (seed_value & mask & 0x4000) >> 12;
            let sw2 = (seed_value & mask & 0x0200) >> 8;
            let sw3 = (seed_value & mask & 0x0100) >> 8;
            let index = (sw1 | sw2 | sw3) as usize;
            let key = (table[index] as u32).wrapping_mul(seed_value);
            Some(vec![(key >> 16) as u8, (key >> 8) as u8])
        }
        "powertrain" => {
            if params.len() < 44 {
                return None;
            }
            let matrix: Vec<[u8; 4]> = params[..32]
                .as_chunks::<4>().0.iter()
                .map(|row| [row[0], row[1], row[2], row[3]])
                .collect();
            let idx = &params[32..38];
            let jdx = &params[38..44];
            if idx.iter().any(|v| *v > 3) || jdx.iter().any(|v| *v > 7) {
                return None;
            }
            let i = |n: usize| idx[n] as usize;
            let j = |n: usize| jdx[n] as usize;
            let working = [seed[3], seed[2], seed[1], seed[0]];
            let y = working[i(0)] ^ working[i(1)];
            let d_index = (get_bit(working[i(2)], j(0)) << 2)
                | (get_bit(working[i(3)], j(1)) << 1)
                | get_bit(y, j(2));
            let d_value = be32(&matrix[d_index as usize]);
            let seed_int = working[0] as u32
                | (working[1] as u32) << 8
                | (working[2] as u32) << 16
                | (working[3] as u32) << 24;
            let dx = seed_int ^ d_value;
            let g_index = (get_bit(working[i(4)], j(3)) << 2)
                | (get_bit(y, j(4)) << 1)
                | get_bit((dx >> (8 * i(5))) as u8, j(5));
            let grow = matrix[g_index as usize];
            let g_value = (grow[3] as u32) << 24
                | (grow[0] as u32) << 16
                | (grow[1] as u32) << 8
                | grow[2] as u32;
            Some((dx ^ g_value).to_be_bytes().to_vec())
        }
        "psa" => {
            // Port of ludwig-v/psa-seedkey-algorithm (GPL-3.0), algorithm
            // by Wouter Bokslag & Jason F.: two transform rounds over
            // seed halves with per-ECU 2-byte app key.
            let app_key: u16 = if params.is_empty() {
                0
            } else if params.len() >= 2 {
                be16(&params[..2])
            } else {
                return None;
            };
            fn transform(data: u16, sec: (i32, i32, i32)) -> u32 {
                let d = data as i16 as i32;
                let (s0, s1, s2) = sec;
                let mut result = (d % s0) * s2 - (d / s0) * s1;
                if result < 0 {
                    result += s0 * s2 + s1;
                }
                (result & 0xFFFF) as u32
            }
            let sec1 = (0xB2, 0x3F, 0xAA);
            let sec2 = (0xB1, 0x02, 0xAB);
            let res_msb =
                transform(app_key, sec1) | transform(be16(&[seed[0], seed[3]]), sec2);
            let res_lsb =
                transform(be16(&[seed[1], seed[2]]), sec1) | transform(res_msb as u16, sec2);
            let key = (res_msb << 16) | res_lsb;
            Some(key.to_be_bytes().to_vec())
        }
        "vw-sa2" => {
            if params.is_empty() {
                return None;
            }
            crate::sa2::execute(params, be32(seed)).map(|key| key.to_be_bytes().to_vec())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn catalog_ids_unique_and_lengths_sane() {
        let mut ids = std::collections::BTreeSet::new();
        for algo in SEEDKEY_ALGOS {
            assert!(ids.insert(algo.id), "duplicate algo {}", algo.id);
            assert!(!algo.name.is_empty() && !algo.description.is_empty());
        }
        assert!(by_id("ESP9212").is_some());
        assert!(by_id("nope").is_none());
        assert_eq!(by_id("sim").unwrap().name, "SimulatorKey (crate-internal)");
    }

    #[test]
    fn vw_sa2_unlock_uses_upstream_vector() {
        let tape = [
            0x68u8, 0x02, 0x81, 0x49, 0x93, 0xa5, 0x5a, 0x55, 0xaa, 0x4a, 0x05, 0x87, 0x81,
            0x05, 0x95, 0x26, 0x68, 0x05, 0x82, 0x49, 0x84, 0x5a, 0xa5, 0xaa, 0x55, 0x87,
            0x03, 0xf7, 0x80, 0x6a, 0x4c,
        ];
        assert!(by_id("vw-sa2").is_some());
        let key = unlock("vw-sa2", &0x1a1b1c1du32.to_be_bytes(), &tape).unwrap();
        assert_eq!(key, 0x6a37f02eu32.to_be_bytes().to_vec());
        // Wrong seed length / empty tape are rejected.
        assert!(unlock("vw-sa2", &[0x01, 0x02], &tape).is_none());
        assert!(unlock("vw-sa2", &[0x01, 0x02, 0x03, 0x04], &[]).is_none());
    }

    #[test]
    fn sim_algo_matches_simulator_key() {
        let seed = hex("12345678");
        assert_eq!(unlock("sim", &seed, &[]).unwrap(), hex("B76EF322"));
        assert_eq!(
            unlock("sim", &seed, &[]).unwrap(),
            crate::sim::sim_key_for_seed(&seed)
        );
        // Repeating mask for other lengths.
        assert_eq!(unlock("sim", &hex("FF"), &[]).unwrap(), hex("5A"));
    }

    #[test]
    fn parameter_free_algos_match_reference_vectors() {
        // Vectors cross-checked against UnlockECU C# logic.
        assert_eq!(unlock("esp9212", &hex("1234"), &[]).unwrap(), hex("A7FC"));
        assert_eq!(unlock("esp9212", &hex("BEEF"), &[]).unwrap(), hex("344F"));
        assert_eq!(unlock("esp9212", &hex("0001"), &[]).unwrap(), hex("0009"));
        assert_eq!(unlock("esp-level1", &hex("1234"), &[]).unwrap(), hex("53FC"));
        assert_eq!(unlock("esp-level1", &hex("BEEF"), &[]).unwrap(), hex("1A27"));
        assert_eq!(unlock("esp-level1", &hex("0001"), &[]).unwrap(), hex("0005"));
        assert_eq!(
            unlock("array-reverse", &hex("12345678"), &[]).unwrap(),
            hex("78563412")
        );
        assert_eq!(unlock("rbtm", &hex("01020304"), &[]).unwrap(), hex("01020304"));
        assert_eq!(unlock("hu45", &hex("1234"), &[]).unwrap(), hex("C8E6"));
        assert_eq!(unlock("hu45", &hex("BEEF"), &[]).unwrap(), hex("0D3A"));
    }

    #[test]
    fn parameterized_algos_match_reference_vectors() {
        assert_eq!(
            unlock("xor", &hex("1234"), &hex("A5A5")).unwrap(),
            hex("B791")
        );
        assert_eq!(
            unlock("vgs", &hex("DEADBEEF"), &hex("11223344")).unwrap(),
            hex("E710B26C")
        );
        assert_eq!(
            unlock("vgs", &hex("00000001"), &hex("11223344")).unwrap(),
            hex("C1765D54")
        );
        assert_eq!(
            unlock("daimler-standard", &hex("0011223344556677"), &hex("8899AABB")).unwrap(),
            hex("BA2FF1AF")
        );
        assert_eq!(
            unlock("honda", &hex("1234"), &hex("010203040007")).unwrap(),
            hex("1335")
        );
        assert_eq!(
            unlock("honda", &hex("0001"), &hex("010203040007")).unwrap(),
            hex("0101")
        );
        assert_eq!(
            unlock("honda", &hex("8001"), &hex("FFFF00020000")).unwrap(),
            hex("8002")
        );
        assert_eq!(
            unlock("hyundai-simk", &hex("1234"), &hex("1234")).unwrap(),
            hex("F1EC")
        );
        assert_eq!(
            unlock("hyundai-simk", &hex("ABCD"), &hex("1234")).unwrap(),
            hex("66BB")
        );
        // Marquardt: M=1000, C=42, A=3 (u32 BE each).
        assert_eq!(
            unlock("marquardt", &hex("00010002"), &hex("000003E80000002A00000003")).unwrap(),
            hex("00000290")
        );
        // Bosch/Conti 1: mask u16BE + ubTable [1..8].
        let mut p = hex("FFFF");
        p.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(unlock("powertrain-bosch-conti-1", &hex("1234"), &p).unwrap(), hex("0036"));
        let mut p = hex("0F0F");
        p.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(unlock("powertrain-bosch-conti-1", &hex("BEEF"), &p).unwrap(), hex("023C"));
    }

    #[test]
    fn powertrain_matrix_algo_matches_reference_vectors() {
        // Matrix rows j=0..8, bytes j*4+k; then i1..i6, j1..j6.
        let mut params: Vec<u8> = (0..32u8).collect();
        params.extend_from_slice(&[0, 1, 2, 3, 0, 1]); // i
        params.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // j
        assert_eq!(
            unlock("powertrain", &hex("01020304"), &params).unwrap(),
            hex("02030005")
        );
        let mut params2: Vec<u8> = (0..32u8).collect();
        params2.extend_from_slice(&[3, 2, 1, 0, 2, 3]);
        params2.extend_from_slice(&[7, 1, 3, 5, 2, 4]);
        assert_eq!(
            unlock("powertrain", &hex("DEADBEEF"), &params2).unwrap(),
            hex("D5A4B5E6")
        );
    }

    #[test]
    fn psa_algo_matches_reference_vectors() {
        // Vectors generated by the upstream Python reference
        // (ludwig-v/psa-seedkey-algorithm, algorithm.py).
        assert_eq!(
            unlock("psa", &hex("11111111"), &hex("D91C")).unwrap(),
            hex("55E33B97")
        );
        assert_eq!(
            unlock("psa", &hex("00000000"), &hex("0000")).unwrap(),
            hex("00000000")
        );
        assert_eq!(
            unlock("psa", &hex("DEADBEEF"), &hex("1605")).unwrap(),
            hex("57757FA1")
        );
        assert_eq!(
            unlock("psa", &hex("12345678"), &hex("475A")).unwrap(),
            hex("7FF60F7F")
        );
        // Empty params default to app key 0x0000.
        assert_eq!(
            unlock("psa", &hex("00000000"), &[]).unwrap(),
            hex("00000000")
        );
        assert!(unlock("psa", &hex("1234"), &hex("D91C")).is_none());
        assert!(unlock("psa", &hex("11111111"), &hex("D9")).is_none());
    }

    #[test]
    fn psa_table_lookup_by_ecu_name() {
        assert_eq!(psa_app_key("NAC"), Some(0xD91C));
        assert_eq!(psa_app_key("med17_4"), Some(0x1605));
        assert_eq!(psa_app_key("BSI_2010 (VALEO)"), Some(0xE4D8));
        assert_eq!(psa_app_key("NOPE_ECU"), None);
        let sid803 = psa_app_keys("HDI_SID803").unwrap();
        assert!(sid803.contains(&0xD210));
        assert!(sid803.len() >= 10);
        assert!(by_id("psa").is_some());
    }

    #[test]
    fn rejects_unknown_algo_wrong_lengths_and_missing_params() {
        assert!(unlock("nope", &hex("1234"), &[]).is_none());
        assert!(unlock("esp9212", &hex("123456"), &[]).is_none());
        assert!(unlock("esp9212", &hex("12"), &[]).is_none());
        assert!(unlock("vgs", &hex("DEADBEEF"), &[]).is_none());
        assert!(unlock("vgs", &hex("DEADBEEF"), &hex("1122")).is_none());
        assert!(unlock("xor", &hex("1234"), &hex("A5")).is_none());
        assert!(unlock("daimler-standard", &hex("0011"), &hex("8899AABB")).is_none());
        assert!(unlock("honda", &hex("1234"), &hex("0102")).is_none());
        assert!(unlock("powertrain", &hex("01020304"), &hex("00")).is_none());
    }
}
