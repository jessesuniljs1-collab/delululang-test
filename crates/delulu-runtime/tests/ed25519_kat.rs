//! The RFC 8032 §7.1 Ed25519 known-answer vectors, byte-exact, through this crate's own signing API.
//!
//! `plugin::sign_detached`, `verify_detached`, `public_key_hex` and `sign_plugin` are what `delulu sign`,
//! `verify-sig`, `publish` and `plugin build --sign` stand on. Every signature this project has ever
//! written must still verify, and the same seed over the same bytes must still sign identically, after
//! any change to the Ed25519 library beneath them (written for the `ed25519-dalek` 2 → 3 upgrade that
//! RUSTSEC-2026-0620 called for, 2026-12-21). Ed25519 is deterministic, so the RFC's own answers are the
//! oracle: no vector here was produced by the code under test.
//!
//! Source: RFC 8032, "Edwards-Curve Digital Signature Algorithm (EdDSA)", §7.1 "Test Vectors for
//! Ed25519", TEST 1, TEST 2 and TEST 3 (https://www.rfc-editor.org/rfc/rfc8032#section-7.1).

use delulu_runtime::plugin::{public_key_hex, sign_detached, verify_detached, SignatureStatus};

struct Vector {
    name: &'static str,
    seed: &'static str,
    public: &'static str,
    message: &'static str,
    signature: &'static str,
}

const VECTORS: [Vector; 3] = [
    Vector {
        name: "RFC 8032 TEST 1 (empty message)",
        seed: "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
        public: "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
        message: "",
        signature: "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
    },
    Vector {
        name: "RFC 8032 TEST 2 (one byte)",
        seed: "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb",
        public: "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
        message: "72",
        signature: "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
    },
    Vector {
        name: "RFC 8032 TEST 3 (two bytes)",
        seed: "c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7",
        public: "fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025",
        message: "af82",
        signature: "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a",
    },
];

fn unhex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "odd hex length");
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex")).collect()
}

fn seed(v: &Vector) -> [u8; 32] {
    unhex(v.seed).try_into().expect("a 32-byte seed")
}

/// `pubkey ‖ signature`, the 96-byte detached layout the project writes beside an artifact.
fn expected_detached(v: &Vector) -> Vec<u8> {
    let mut out = unhex(v.public);
    out.extend(unhex(v.signature));
    out
}

#[test]
fn signing_reproduces_every_rfc_8032_signature_byte_for_byte() {
    for v in &VECTORS {
        let got = sign_detached(&seed(v), &unhex(v.message));
        assert_eq!(got, expected_detached(v), "{}: the detached signature differs from the RFC's", v.name);
    }
}

#[test]
fn the_public_key_identity_is_the_rfcs() {
    for v in &VECTORS {
        assert_eq!(public_key_hex(&seed(v)), v.public, "{}: the signer identity differs from the RFC's", v.name);
    }
}

#[test]
fn every_rfc_8032_signature_verifies_and_names_its_signer() {
    for v in &VECTORS {
        match verify_detached(&unhex(v.message), &expected_detached(v)) {
            SignatureStatus::Valid { signer } => assert_eq!(signer, v.public, "{}", v.name),
            other => panic!("{}: an RFC signature did not verify: {other:?}", v.name),
        }
    }
}

#[test]
fn a_flipped_bit_in_message_or_signature_is_refused() {
    for v in &VECTORS {
        let mut sig = expected_detached(v);
        sig[40] ^= 0x01;
        assert!(
            matches!(verify_detached(&unhex(v.message), &sig), SignatureStatus::Invalid { .. }),
            "{}: a corrupted signature verified",
            v.name
        );
        let mut msg = unhex(v.message);
        msg.push(0x00);
        assert!(
            matches!(verify_detached(&msg, &expected_detached(v)), SignatureStatus::Invalid { .. }),
            "{}: a signature verified over different bytes",
            v.name
        );
    }
}
