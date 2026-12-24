//! Audited RustCrypto-backed helpers for modern ECU `0x27` SecurityAccess
//! seed-key algorithms (AES-128, AES-CMAC, SHA-256 / HMAC-SHA256).
//!
//! These are deterministic cryptographic primitives for higher-level seed-key
//! helpers:
//!
//! - AES-128-ECB single block (`FIPS-197` / `NIST SP 800-38A` vectors);
//! - AES-128-CBC raw block-aligned ([`aes128_cbc_encrypt_blocks`] /
//!   [`aes128_cbc_decrypt_blocks`]) and PKCS#7-padded ([`aes128_cbc_encrypt`] /
//!   [`aes128_cbc_decrypt`]) variants (`NIST SP 800-38A` vectors);
//! - AES-128-CMAC ([`aes128_cmac`], `RFC 4493` vectors);
//! - SHA-256 ([`sha256`], `FIPS 180-4` / NIST vectors);
//! - HMAC-SHA256 ([`hmac_sha256`], `RFC 4231` vectors) and seed-key
//!   derivation helpers ([`sha256_seed_key`], [`sha256_seed_key_full`],
//!   [`aes128_cmac_seed_key`]).
//!
//! # Honesty note (`vehicle_verified: false`)
//!
//! The primitives here are verified against published NIST/RFC vectors, but
//! they are **not** a claim that any specific OEM ECU uses this exact
//! seed-key recipe. OEM `0x27` algorithms (seed extraction, byte order, key
//! length, CMAC/HMAC input layout, level/attempt handling) must be verified
//! on real hardware or a bench ECU; until then any records derived from these
//! helpers remain `vehicle_verified: false`.
//!
//! AES-128-ECB is exposed only as the building block for CBC/CMAC and for
//! legacy single-block helper compatibility; it must not be used as a
//! general-purpose confidentiality mode.

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use aes::Aes128;
use cmac::{Cmac, Mac};
use sha2::{Digest, Sha256};

use crate::transport::{Error, Result};

/// AES / CMAC block size in bytes.
pub const AES_BLOCK_SIZE: usize = 16;
/// SHA-256 digest length in bytes.
pub const SHA256_OUTPUT_LEN: usize = 32;
/// SHA-256 / HMAC-SHA256 internal block size in bytes.
const SHA256_BLOCK_SIZE: usize = 64;

type Aes128Cmac = Cmac<Aes128>;

fn aes128(key: &[u8; AES_BLOCK_SIZE]) -> Aes128 {
    Aes128::new(&GenericArray::from(*key))
}

/// Encrypt one 16-byte block with AES-128-ECB.
///
/// This is a single-block primitive (building block for CBC/CMAC and legacy
/// helpers), not a general-purpose encryption mode.
pub fn aes128_ecb_encrypt(
    key: &[u8; AES_BLOCK_SIZE],
    block: &[u8; AES_BLOCK_SIZE],
) -> [u8; AES_BLOCK_SIZE] {
    let cipher = aes128(key);
    let mut buf = GenericArray::from(*block);
    cipher.encrypt_block(&mut buf);
    buf.into()
}

/// Decrypt one 16-byte block with AES-128-ECB.
pub fn aes128_ecb_decrypt(
    key: &[u8; AES_BLOCK_SIZE],
    block: &[u8; AES_BLOCK_SIZE],
) -> [u8; AES_BLOCK_SIZE] {
    let cipher = aes128(key);
    let mut buf = GenericArray::from(*block);
    cipher.decrypt_block(&mut buf);
    buf.into()
}

fn cbc_encrypt_aligned(
    key: &[u8; AES_BLOCK_SIZE],
    iv: &[u8; AES_BLOCK_SIZE],
    plaintext: &[u8],
) -> Vec<u8> {
    debug_assert!(plaintext.len().is_multiple_of(AES_BLOCK_SIZE));
    let cipher = aes128(key);
    let mut previous = *iv;
    let mut out = Vec::with_capacity(plaintext.len());
    for block in plaintext.as_chunks::<AES_BLOCK_SIZE>().0 {
        let mut xored = [0u8; AES_BLOCK_SIZE];
        for (dst, (byte, prev)) in xored.iter_mut().zip(block.iter().zip(previous.iter())) {
            *dst = byte ^ prev;
        }
        let mut buf = GenericArray::from(xored);
        cipher.encrypt_block(&mut buf);
        let encrypted: [u8; AES_BLOCK_SIZE] = buf.into();
        out.extend_from_slice(&encrypted);
        previous = encrypted;
    }
    out
}

fn cbc_decrypt_aligned(
    key: &[u8; AES_BLOCK_SIZE],
    iv: &[u8; AES_BLOCK_SIZE],
    ciphertext: &[u8],
) -> Vec<u8> {
    debug_assert!(ciphertext.len().is_multiple_of(AES_BLOCK_SIZE));
    let cipher = aes128(key);
    let mut previous = *iv;
    let mut out = Vec::with_capacity(ciphertext.len());
    for block in ciphertext.as_chunks::<AES_BLOCK_SIZE>().0 {
        let mut current = [0u8; AES_BLOCK_SIZE];
        current.copy_from_slice(block);
        let mut buf = GenericArray::from(current);
        cipher.decrypt_block(&mut buf);
        let decrypted: [u8; AES_BLOCK_SIZE] = buf.into();
        for (byte, prev) in decrypted.iter().zip(previous.iter()) {
            out.push(byte ^ prev);
        }
        previous = current;
    }
    out
}

/// Encrypt a block-aligned plaintext with AES-128-CBC (no padding).
///
/// Returns [`Error::Protocol`] if `plaintext.len()` is not a multiple of
/// [`AES_BLOCK_SIZE`]. Empty input yields an empty ciphertext.
pub fn aes128_cbc_encrypt_blocks(
    key: &[u8; AES_BLOCK_SIZE],
    iv: &[u8; AES_BLOCK_SIZE],
    plaintext: &[u8],
) -> Result<Vec<u8>> {
    if !plaintext.len().is_multiple_of(AES_BLOCK_SIZE) {
        return Err(Error::Protocol(format!(
            "AES-CBC plaintext length {} is not a multiple of {AES_BLOCK_SIZE}",
            plaintext.len()
        )));
    }
    Ok(cbc_encrypt_aligned(key, iv, plaintext))
}

/// Decrypt a block-aligned ciphertext with AES-128-CBC (no padding removal).
///
/// Returns [`Error::Protocol`] if `ciphertext.len()` is not a multiple of
/// [`AES_BLOCK_SIZE`]. Empty input yields an empty plaintext.
pub fn aes128_cbc_decrypt_blocks(
    key: &[u8; AES_BLOCK_SIZE],
    iv: &[u8; AES_BLOCK_SIZE],
    ciphertext: &[u8],
) -> Result<Vec<u8>> {
    if !ciphertext.len().is_multiple_of(AES_BLOCK_SIZE) {
        return Err(Error::Protocol(format!(
            "AES-CBC ciphertext length {} is not a multiple of {AES_BLOCK_SIZE}",
            ciphertext.len()
        )));
    }
    Ok(cbc_decrypt_aligned(key, iv, ciphertext))
}

/// Encrypt arbitrary-length plaintext with AES-128-CBC and PKCS#7 padding.
///
/// Always appends 1..=16 padding bytes, so empty plaintext becomes one full
/// block of `0x10` bytes before encryption (standard PKCS#7 behavior).
pub fn aes128_cbc_encrypt(
    key: &[u8; AES_BLOCK_SIZE],
    iv: &[u8; AES_BLOCK_SIZE],
    plaintext: &[u8],
) -> Vec<u8> {
    let pad_len = AES_BLOCK_SIZE - (plaintext.len() % AES_BLOCK_SIZE);
    let mut padded = Vec::with_capacity(plaintext.len() + pad_len);
    padded.extend_from_slice(plaintext);
    padded.resize(plaintext.len() + pad_len, pad_len as u8);
    cbc_encrypt_aligned(key, iv, &padded)
}

/// Decrypt AES-128-CBC ciphertext and strictly validate/remove PKCS#7 padding.
///
/// Returns [`Error::Protocol`] for an empty or non-block-aligned ciphertext,
/// a padding length outside `1..=16`, or inconsistent padding bytes.
pub fn aes128_cbc_decrypt(
    key: &[u8; AES_BLOCK_SIZE],
    iv: &[u8; AES_BLOCK_SIZE],
    ciphertext: &[u8],
) -> Result<Vec<u8>> {
    if ciphertext.is_empty() || !ciphertext.len().is_multiple_of(AES_BLOCK_SIZE) {
        return Err(Error::Protocol(format!(
            "AES-CBC-PKCS7 ciphertext length {} must be a non-zero multiple of {AES_BLOCK_SIZE}",
            ciphertext.len()
        )));
    }
    let mut plaintext = cbc_decrypt_aligned(key, iv, ciphertext);
    let pad = plaintext.last().copied().unwrap_or(0) as usize;
    if pad == 0 || pad > AES_BLOCK_SIZE || pad > plaintext.len() {
        return Err(Error::Protocol(format!(
            "invalid PKCS#7 padding length {pad}"
        )));
    }
    let body_len = plaintext.len() - pad;
    if !plaintext[body_len..].iter().all(|&b| b as usize == pad) {
        return Err(Error::Protocol("invalid PKCS#7 padding bytes".into()));
    }
    plaintext.truncate(body_len);
    Ok(plaintext)
}

/// Compute the 16-byte AES-128-CMAC tag (`RFC 4493`) of `message`.
pub fn aes128_cmac(
    key: &[u8; AES_BLOCK_SIZE],
    message: &[u8],
) -> Result<[u8; AES_BLOCK_SIZE]> {
    let mut mac = <Aes128Cmac as Mac>::new_from_slice(key)
        .map_err(|_| Error::Protocol("invalid AES-128 CMAC key length".into()))?;
    mac.update(message);
    let tag = mac.finalize().into_bytes();
    let mut out = [0u8; AES_BLOCK_SIZE];
    out.copy_from_slice(&tag);
    Ok(out)
}

/// AES-128-CMAC seed-key primitive: `CMAC(key, seed)` (16-byte response).
///
/// Convenience wrapper around [`aes128_cmac`] for modern `0x27`
/// SecurityAccess helpers. This is a cryptographic primitive, **not** an OEM
/// seed-key conformance claim (`vehicle_verified: false` until proven against
/// a real/bench ECU).
pub fn aes128_cmac_seed_key(
    key: &[u8; AES_BLOCK_SIZE],
    seed: &[u8],
) -> Result<[u8; AES_BLOCK_SIZE]> {
    aes128_cmac(key, seed)
}

/// Compute the SHA-256 digest (`FIPS 180-4`) of `data`.
pub fn sha256(data: &[u8]) -> [u8; SHA256_OUTPUT_LEN] {
    let digest = Sha256::digest(data);
    let mut out = [0u8; SHA256_OUTPUT_LEN];
    out.copy_from_slice(&digest);
    out
}

/// Compute HMAC-SHA256 (`RFC 2104` / `RFC 4231`) with `key` and `msg`.
///
/// Keys longer than the 64-byte SHA-256 block size are hashed first; shorter
/// keys are zero-padded to 64 bytes.
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; SHA256_OUTPUT_LEN] {
    let mut block_key = [0u8; SHA256_BLOCK_SIZE];
    if key.len() > SHA256_BLOCK_SIZE {
        let hashed = sha256(key);
        block_key[..SHA256_OUTPUT_LEN].copy_from_slice(&hashed);
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; SHA256_BLOCK_SIZE];
    let mut opad = [0x5cu8; SHA256_BLOCK_SIZE];
    for ((ipad_byte, opad_byte), key_byte) in ipad
        .iter_mut()
        .zip(opad.iter_mut())
        .zip(block_key.iter())
    {
        *ipad_byte ^= key_byte;
        *opad_byte ^= key_byte;
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest.as_slice());
    let digest = outer.finalize();

    let mut out = [0u8; SHA256_OUTPUT_LEN];
    out.copy_from_slice(&digest);
    out
}

/// Derive a `0x27`-style seed-key response as
/// `HMAC-SHA256(key = key_material, msg = seed)` truncated to `out_len`
/// bytes (`1..=32`; `32` returns the full tag).
///
/// This is a deterministic cryptographic primitive for seed-key helpers, not
/// a claim of OEM exactness; verify any specific ECU recipe on hardware
/// (`vehicle_verified: false`).
pub fn sha256_seed_key(
    seed: &[u8],
    key_material: &[u8],
    out_len: usize,
) -> Result<Vec<u8>> {
    if out_len == 0 || out_len > SHA256_OUTPUT_LEN {
        return Err(Error::Protocol(format!(
            "SHA-256 seed-key output length {out_len} must be in 1..={SHA256_OUTPUT_LEN}"
        )));
    }
    let tag = hmac_sha256(key_material, seed);
    Ok(tag[..out_len].to_vec())
}

/// Full 32-byte form of [`sha256_seed_key`]:
/// `HMAC-SHA256(key = key_material, msg = seed)`.
pub fn sha256_seed_key_full(seed: &[u8], key_material: &[u8]) -> [u8; SHA256_OUTPUT_LEN] {
    hmac_sha256(key_material, seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(hex: &str) -> Vec<u8> {
        hex.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                let text = std::str::from_utf8(pair).expect("ascii hex");
                u8::from_str_radix(text, 16).expect("valid hex")
            })
            .collect()
    }

    fn unhex16(hex: &str) -> [u8; AES_BLOCK_SIZE] {
        let bytes = unhex(hex);
        let mut out = [0u8; AES_BLOCK_SIZE];
        out.copy_from_slice(&bytes);
        out
    }

    #[test]
    fn aes128_ecb_matches_fips197_and_sp800_38a_vectors() {
        // NIST SP 800-38A F.1.1 ECB-AES128.Encrypt vectors.
        let key = unhex16("2b7e151628aed2a6abf7158809cf4f3c");
        let vectors = [
            (
                "6bc1bee22e409f96e93d7e117393172a",
                "3ad77bb40d7a3660a89ecaf32466ef97",
            ),
            (
                "ae2d8a571e03ac9c9eb76fac45af8e51",
                "f5d3d58503b9699de785895a96fdbaaf",
            ),
            (
                "30c81c46a35ce411e5fbc1191a0a52ef",
                "43b1cd7f598ece23881b00e3ed030688",
            ),
            (
                "f69f2445df4f9b17ad2b417be66c3710",
                "7b0c785e27e8ad3f8223207104725dd4",
            ),
        ];
        for (plain_hex, cipher_hex) in vectors {
            let plain = unhex16(plain_hex);
            let expected = unhex16(cipher_hex);
            assert_eq!(aes128_ecb_encrypt(&key, &plain), expected);
            assert_eq!(aes128_ecb_decrypt(&key, &expected), plain);
        }

        // FIPS-197 Appendix C.1 AES-128 example.
        let fips_key = unhex16("000102030405060708090a0b0c0d0e0f");
        let fips_plain = unhex16("00112233445566778899aabbccddeeff");
        let fips_cipher = unhex16("69c4e0d86a7b0430d8cdb78070b4c55a");
        assert_eq!(aes128_ecb_encrypt(&fips_key, &fips_plain), fips_cipher);
        assert_eq!(aes128_ecb_decrypt(&fips_key, &fips_cipher), fips_plain);
    }

    #[test]
    fn aes128_cbc_matches_sp800_38a_vectors_and_pkcs7_wrapper() {
        // NIST SP 800-38A F.2.1/F.2.2 CBC-AES128 examples.
        let key = unhex16("2b7e151628aed2a6abf7158809cf4f3c");
        let iv = unhex16("000102030405060708090a0b0c0d0e0f");
        let plaintext = unhex(concat!(
            "6bc1bee22e409f96e93d7e117393172a",
            "ae2d8a571e03ac9c9eb76fac45af8e51",
            "30c81c46a35ce411e5fbc1191a0a52ef",
            "f69f2445df4f9b17ad2b417be66c3710",
        ));
        let ciphertext = unhex(concat!(
            "7649abac8119b246cee98e9b12e9197d",
            "5086cb9b507219ee95db113a917678b2",
            "73bed6b8e3c1743b7116e69e22229516",
            "3ff1caa1681fac09120eca307586e1a7",
        ));

        assert_eq!(
            aes128_cbc_encrypt_blocks(&key, &iv, &plaintext).unwrap(),
            ciphertext
        );
        assert_eq!(
            aes128_cbc_decrypt_blocks(&key, &iv, &ciphertext).unwrap(),
            plaintext
        );

        let padded = aes128_cbc_encrypt(&key, &iv, &plaintext);
        assert_eq!(padded.len(), 80);
        assert_eq!(&padded[..64], &ciphertext[..]);
        assert_eq!(aes128_cbc_decrypt(&key, &iv, &padded).unwrap(), plaintext);

        // Empty plaintext gets a full 0x10 padding block under PKCS#7.
        let empty_ct = aes128_cbc_encrypt(&key, &iv, &[]);
        assert_eq!(empty_ct.len(), 16);
        assert_eq!(aes128_cbc_decrypt(&key, &iv, &empty_ct).unwrap(), Vec::<u8>::new());

        // Raw block APIs reject non-aligned input.
        assert!(matches!(
            aes128_cbc_encrypt_blocks(&key, &iv, &[0u8; 15]),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            aes128_cbc_decrypt_blocks(&key, &iv, &[0u8; 15]),
            Err(Error::Protocol(_))
        ));

        // PKCS#7 decrypt rejects empty ciphertext and invalid padding.
        assert!(matches!(
            aes128_cbc_decrypt(&key, &iv, &[]),
            Err(Error::Protocol(_))
        ));
        let zero_block_ct = aes128_cbc_encrypt_blocks(&key, &iv, &[0u8; 16]).unwrap();
        assert!(matches!(
            aes128_cbc_decrypt(&key, &iv, &zero_block_ct),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn aes128_cbc_pkcs7_roundtrips_all_lengths() {
        let key = unhex16("000102030405060708090a0b0c0d0e0f");
        let iv = unhex16("0f0e0d0c0b0a09080706050403020100");
        for len in 0..=64usize {
            let plaintext: Vec<u8> = (0..len).map(|i| (i as u8).wrapping_mul(37)).collect();
            let ciphertext = aes128_cbc_encrypt(&key, &iv, &plaintext);
            assert!(ciphertext.len().is_multiple_of(AES_BLOCK_SIZE));
            assert!(ciphertext.len() > plaintext.len());
            assert!(ciphertext.len() - plaintext.len() <= AES_BLOCK_SIZE);
            assert_eq!(
                aes128_cbc_decrypt(&key, &iv, &ciphertext).unwrap(),
                plaintext
            );
        }
    }

    #[test]
    fn aes128_cmac_matches_rfc4493_vectors() {
        let key = unhex16("2b7e151628aed2a6abf7158809cf4f3c");
        let m16 = unhex("6bc1bee22e409f96e93d7e117393172a");
        let m40 = unhex(concat!(
            "6bc1bee22e409f96e93d7e117393172a",
            "ae2d8a571e03ac9c9eb76fac45af8e51",
            "30c81c46a35ce411",
        ));
        let m64 = unhex(concat!(
            "6bc1bee22e409f96e93d7e117393172a",
            "ae2d8a571e03ac9c9eb76fac45af8e51",
            "30c81c46a35ce411e5fbc1191a0a52ef",
            "f69f2445df4f9b17ad2b417be66c3710",
        ));
        assert_eq!(m16.len(), 16);
        assert_eq!(m40.len(), 40);
        assert_eq!(m64.len(), 64);

        let vectors: [(&[u8], &str); 4] = [
            (&[], "bb1d6929e95937287fa37d129b756746"),
            (&m16, "070a16b46b4d4144f79bdd9dd04a287c"),
            (&m40, "dfa66747de9ae63030ca32611497c827"),
            (&m64, "51f0bebf7e3b9d92fc49741779363cfe"),
        ];
        for (message, expected_hex) in vectors {
            assert_eq!(
                aes128_cmac(&key, message).unwrap(),
                unhex16(expected_hex)
            );
        }
        assert_eq!(
            aes128_cmac_seed_key(&key, &m16).unwrap(),
            unhex16("070a16b46b4d4144f79bdd9dd04a287c")
        );
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        let empty = sha256(b"");
        let expected_empty =
            unhex("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(empty.as_slice(), expected_empty.as_slice());
        let abc = sha256(b"abc");
        let expected_abc =
            unhex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(abc.as_slice(), expected_abc.as_slice());
        let two_block = sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
        let expected_two_block =
            unhex("248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        assert_eq!(two_block.as_slice(), expected_two_block.as_slice());
    }

    #[test]
    fn hmac_sha256_matches_rfc4231_vectors() {
        let expected1 = unhex("b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
        let key1 = [0x0b_u8; 20];
        assert_eq!(hmac_sha256(&key1, b"Hi There").as_slice(), expected1.as_slice());

        let expected2 = unhex("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        assert_eq!(
            hmac_sha256(b"Jefe", b"what do ya want for nothing?").as_slice(),
            expected2.as_slice()
        );

        // Test Case 3: 20-byte 0xaa key, 50-byte 0xdd data.
        let expected3 = unhex("773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe");
        assert_eq!(
            hmac_sha256(&[0xaa_u8; 20], &[0xdd_u8; 50]).as_slice(),
            expected3.as_slice()
        );

        // Test Case 6: 131-byte key exceeds the 64-byte SHA-256 block size.
        let expected6 = unhex("60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54");
        assert_eq!(
            hmac_sha256(
                &[0xaa_u8; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First",
            )
            .as_slice(),
            expected6.as_slice()
        );
    }

    #[test]
    fn seed_key_helpers_use_hmac_and_validate_lengths() {
        // RFC 4231 Test Case 2: key="Jefe", msg="what do ya want for nothing?".
        let seed = b"what do ya want for nothing?";
        let key_material = b"Jefe";
        let mut expected = [0u8; SHA256_OUTPUT_LEN];
        expected.copy_from_slice(&unhex(
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
        ));

        assert_eq!(hmac_sha256(key_material, seed), expected);
        assert_eq!(sha256_seed_key_full(seed, key_material), expected);
        assert_eq!(sha256_seed_key(seed, key_material, 32).unwrap(), expected);
        assert_eq!(
            sha256_seed_key(seed, key_material, 16).unwrap(),
            expected[..16]
        );
        assert_eq!(
            sha256_seed_key(seed, key_material, 4).unwrap(),
            expected[..4]
        );

        assert!(matches!(
            sha256_seed_key(seed, key_material, 0),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            sha256_seed_key(seed, key_material, 33),
            Err(Error::Protocol(_))
        ));
    }
}
