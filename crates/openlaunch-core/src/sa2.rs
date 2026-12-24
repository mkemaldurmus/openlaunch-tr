//! VW/Audi SA2 Seed-Key bytecode VM.
//!
//! Port of [bri3d/sa2_seed_key](https://github.com/bri3d/sa2_seed_key)
//! (MIT License, Copyright (c) 2022 Brian Ledbetter): the SA2 script
//! embedded in an FRF/ODX flash container is a small bytecode program
//! applied to the ECU seed to derive the programming-session key.
//! Opcodes: `0x81` RSL, `0x82` RSR, `0x93` ADD imm32 BE, `0x84` SUB
//! imm32 BE, `0x87` EOR imm32 BE, `0x68` FOR count, `0x49` NEXT,
//! `0x4A` BCC skip(+2), `0x6B` BRA skip(+2), `0x4C` FINISH.
//! `carry` is only modified by shift/add/sub (EOR leaves it alone),
//! matching the upstream VM. `None` is returned for unknown/truncated
//! opcodes or a runaway script.

/// Execute an SA2 bytecode `tape` with the 32-bit `seed`; returns the
/// derived 32-bit key.
pub fn execute(tape: &[u8], seed: u32) -> Option<u32> {
    let mut register: u32 = seed;
    let mut carry = false;
    let mut ip: usize = 0;
    let mut for_pointers: Vec<usize> = Vec::new();
    let mut for_iterations: Vec<i64> = Vec::new();
    let mut steps: usize = 0;
    while ip < tape.len() {
        steps += 1;
        if steps > 1_000_000 {
            return None;
        }
        let imm32 = |at: usize| -> Option<u32> {
            let b = tape.get(at..at + 4)?;
            Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        };
        match tape[ip] {
            0x81 => {
                // rsl
                carry = register & 0x8000_0000 != 0;
                register = register.rotate_left(1);
                ip += 1;
            }
            0x82 => {
                // rsr
                carry = register & 1 != 0;
                register = register.rotate_right(1);
                ip += 1;
            }
            0x93 => {
                // add imm32 BE
                let imm = imm32(ip + 1)?;
                let (result, overflow) = register.overflowing_add(imm);
                carry = overflow;
                register = result;
                ip += 5;
            }
            0x84 => {
                // sub imm32 BE
                let imm = imm32(ip + 1)?;
                let (result, overflow) = register.overflowing_sub(imm);
                carry = overflow;
                register = result;
                ip += 5;
            }
            0x87 => {
                // eor imm32 BE (does not touch carry)
                let imm = imm32(ip + 1)?;
                register ^= imm;
                ip += 5;
            }
            0x68 => {
                // for loop: count iterations
                let count = *tape.get(ip + 1)? as i64;
                for_iterations.push(count - 1);
                ip += 2;
                for_pointers.push(ip);
            }
            0x49 => {
                // next loop
                let top = for_iterations.last_mut()?;
                if *top > 0 {
                    *top -= 1;
                    ip = *for_pointers.last()?;
                } else {
                    for_iterations.pop();
                    for_pointers.pop();
                    ip += 1;
                }
            }
            0x4A => {
                // bcc: skip (operand + 2) bytes when carry == 0
                let skip = *tape.get(ip + 1)? as usize + 2;
                if carry {
                    ip += 2;
                } else {
                    ip += skip;
                }
            }
            0x6B => {
                // bra: skip (operand + 2) bytes
                let skip = *tape.get(ip + 1)? as usize + 2;
                ip += skip;
            }
            0x4C => {
                // finish
                ip += 1;
            }
            _ => return None,
        }
    }
    Some(register)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAPE1: [u8; 31] = [
        0x68, 0x02, 0x81, 0x49, 0x93, 0xa5, 0x5a, 0x55, 0xaa, 0x4a, 0x05, 0x87, 0x81, 0x05,
        0x95, 0x26, 0x68, 0x05, 0x82, 0x49, 0x84, 0x5a, 0xa5, 0xaa, 0x55, 0x87, 0x03, 0xf7,
        0x80, 0x6a, 0x4c,
    ];
    const TAPE2: [u8; 40] = [
        0x68, 0x02, 0x81, 0x4A, 0x10, 0x68, 0x04, 0x93, 0x08, 0x08, 0x20, 0x09, 0x4A, 0x05,
        0x87, 0x22, 0x12, 0x19, 0x54, 0x82, 0x49, 0x93, 0x07, 0x12, 0x20, 0x11, 0x82, 0x4A,
        0x05, 0x87, 0x03, 0x11, 0x20, 0x10, 0x82, 0x4A, 0x01, 0x81, 0x49, 0x4C,
    ];

    #[test]
    fn upstream_vectors_match() {
        assert_eq!(execute(&TAPE1, 0x1a1b1c1d), Some(0x6a37f02e));
        assert_eq!(execute(&TAPE2, 0xa04eb1ed), Some(0x3c7876d8));
    }

    #[test]
    fn empty_tape_returns_seed_and_bad_tape_is_rejected() {
        assert_eq!(execute(&[], 0x12345678), Some(0x12345678));
        assert_eq!(execute(&[0xEE], 1), None); // unknown opcode
        assert_eq!(execute(&[0x93, 0x00, 0x01], 1), None); // truncated add immediate
        assert_eq!(execute(&[0x49], 0), None); // next-loop without for-loop
    }

    #[test]
    fn shifts_carry_branches_and_loops() {
        // rsl rotates left through carry.
        assert_eq!(execute(&[0x81, 0x4C], 0x8000_0001), Some(0x0000_0003));
        // rsr rotates right through carry.
        assert_eq!(execute(&[0x82, 0x4C], 0x0000_0001), Some(0x8000_0000));
        // for 3 iterations: add 1 → seed + 3.
        let loop_add = [0x68, 0x03, 0x93, 0, 0, 0, 1, 0x49, 0x4C];
        assert_eq!(execute(&loop_add, 0), Some(3));
        // add overflow sets carry; bcc operand 5 skips the eor on carry,
        // and falls through to it when there is no carry.
        let branch = [
            0x93, 0xFF, 0xFF, 0xFF, 0xFF, // add -1 (overflow if seed > 0)
            0x4A, 0x05, // bcc: skip the 5-byte eor when carry == 0
            0x87, 0x00, 0x00, 0x00, 0x01, // eor 1
            0x4C,
        ];
        assert_eq!(execute(&branch, 20), Some(18));
        assert_eq!(execute(&branch, 0), Some(0xFFFF_FFFF));
    }
}
