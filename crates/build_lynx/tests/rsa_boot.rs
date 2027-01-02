//! Tests for Atari Lynx 408-bit RSA boot-block signing and clean-room public-key verification.

use build_lynx::emu::boot::{sign_boot_frame, verify_boot_frame};

#[test]
fn signed_boot_block_verifies_with_public_key_and_recovers_original_bytes() {
    // Original 65SC02 stub: SEI; CLD; LDA #$5A; STA $00; JMP $0200
    let loader: [u8; 50] = {
        let mut buf = [0xEAu8; 50];
        let stub = [0x78, 0xD8, 0xA9, 0x5A, 0x85, 0x00, 0x4C, 0x00, 0x02];
        buf[..stub.len()].copy_from_slice(&stub);
        buf
    };
    let signed = sign_boot_frame(&loader).expect("signing 50-byte loader succeeds");
    assert_eq!(signed.len(), 1 + 51);
    assert_eq!(signed[0], 0xFF, "1-block frame starts with 256 - 1 = 0xFF");

    let recovered = verify_boot_frame(&signed).expect("public-key verification must pass");
    assert_eq!(recovered.as_slice(), &loader);
}

#[test]
fn flipping_any_byte_in_signed_boot_block_fails_verification() {
    let loader = [0xA9, 0x42, 0x85, 0x10, 0x60];
    let signed = sign_boot_frame(&loader).expect("sign succeeds");

    // Flip bytes at start, middle, and end of the encrypted block: every tamper must fail.
    for idx in [1usize, 17, 26, 51] {
        let mut tampered = signed.clone();
        tampered[idx] ^= 0x01;
        let res = verify_boot_frame(&tampered);
        assert!(
            res.is_err(),
            "flipping byte {idx} in signed boot block must fail RSA verification"
        );
    }
}
