//! Known-answer vectors for `kohbor_account::pkce_s256`.
//!
//! The crate has no dependencies, so the SHA-256 and unpadded base64url behind the PKCE S256
//! challenge are local implementations. These vectors pin them to reference values: the first is
//! the example of RFC 7636 Appendix B; the others were computed with Python's `hashlib.sha256` and
//! `base64.urlsafe_b64encode` (padding removed) on 2026-12-17. The lengths 55, 56, 63, 64 and 65
//! sit on the SHA-256 padding boundaries (one block, forced second block, block edge), 119 and 120
//! repeat that for two blocks, and 1000 covers many blocks. The digest length (32 bytes) always
//! leaves a two-byte tail, so the same vectors cover the unpadded base64url tail as well.
//!
//! Evidence class: synthetic (source-level check of a pure function).

use kohbor_account::pkce_s256;

#[test]
fn pkce_s256_matches_the_rfc_7636_appendix_b_example() {
    assert_eq!(
        pkce_s256("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

#[test]
fn pkce_s256_matches_reference_values_for_short_inputs() {
    assert_eq!(pkce_s256(""), "47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU");
    assert_eq!(
        pkce_s256("abc"),
        "ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0"
    );
}

#[test]
fn pkce_s256_matches_reference_values_across_padding_boundaries() {
    let cases: [(usize, &str); 8] = [
        (55, "n0OQ-NMMLdkuyfCVtl4rmumwqSWlJY4kHJ8ekQ9zQxg"),
        (56, "s1Q5pKxvCUi21vnjxq8PX1kM4g8b3nCQ73lwaG7Gc4o"),
        (63, "fT50oF19sVvOStnsBljqmOPwbu7PFrTG__LaRX3cLzQ"),
        (64, "_-BU_nrgy23GXDr5th1SCfQ5hR20PQulmXM33xVGaOs"),
        (65, "Y1NhxIu56rFBmOduqKt_GkFoXWrWKqkUbTAdTxfrCuA"),
        (119, "MeulHDE6XAgiat8Y1KNZz9_Y0ugWsT9K-VL36mWE3Ps"),
        (120, "Lz0zVDLHC1gK8Ojhs2dKfAINaDql9zqq7f3FWvkEwhw"),
        (1000, "Qe3s5C1j6Nm_UVqbppMuHCDLyfWl0TRkWttdsblzfqM"),
    ];
    for (length, expected) in cases {
        assert_eq!(
            pkce_s256(&"a".repeat(length)),
            expected,
            "input of {length} bytes of 'a'"
        );
    }
}
