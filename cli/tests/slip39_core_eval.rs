//! EXPERIMENTAL evaluation of `slip39-core` (ironbirdlabs) as a candidate
//! for ROADMAP.md item 26's documented SLIP-0039 gap -- not wired into
//! `ptc encrypt`/`unlock`, and not meant to be promoted there without a
//! deliberate decision afterward. See ENCRYPTION.md and the (gitignored)
//! outreach notes: original SLIP-0039 spec author Andrew Kozlik pointed at
//! this crate on 2026-12-11 in response to a GitHub issue comment, having
//! explicitly not reviewed it himself.
//!
//! Exercises the crate against exactly what this project would actually
//! need: a 256-bit key from `ptc::cipher` (the real size `ptc encrypt`
//! generates), split into a simple k-of-n -- the only group shape this
//! project uses, per ENCRYPTION.md's "SLIP-0039's unused group structure"
//! -- with the extendable-backup flag the crate's own README recommends
//! for newly created shares.

use slip39_core::GroupSpec;

fn real_key() -> Vec<u8> {
    ptc::cipher::default_cipher().generate_key()
}

#[test]
fn round_trips_a_real_256_bit_key_through_a_2_of_3_quorum() {
    let key = real_key();
    assert_eq!(
        key.len(),
        32,
        "sanity check: this is the key size ptc encrypt actually produces"
    );

    let groups = [GroupSpec::new(2, 3)];
    let shares = slip39_core::generate_mnemonics(1, &groups, &key, b"", true, 1)
        .expect("valid parameters should be accepted");
    assert_eq!(shares[0].len(), 3, "expected 3 shares for a 2-of-3 group");

    // Reconstruct from exactly 2 of the 3 shares, matching a quorum
    // recovery -- not all trustees need to be present.
    let picked: Vec<&str> = shares[0][..2].iter().map(String::as_str).collect();
    let recovered = slip39_core::combine_mnemonics(&picked, b"").expect("2-of-3 should combine");

    assert_eq!(
        &recovered[..],
        &key[..],
        "recovered secret must match the original key exactly"
    );
}

#[test]
fn below_threshold_fails_closed_rather_than_returning_a_wrong_secret() {
    let key = real_key();
    let groups = [GroupSpec::new(2, 3)];
    let shares = slip39_core::generate_mnemonics(1, &groups, &key, b"", true, 1)
        .expect("valid parameters should be accepted");

    // Only 1 of the required 2 shares -- this must be a hard error, not a
    // silently-wrong secret. A quorum scheme is worthless if this doesn't hold.
    let picked: Vec<&str> = shares[0][..1].iter().map(String::as_str).collect();
    let result = slip39_core::combine_mnemonics(&picked, b"");

    assert!(
        result.is_err(),
        "combining below the threshold must fail, not silently succeed"
    );
}

#[test]
fn a_tampered_share_is_rejected_rather_than_silently_accepted() {
    let key = real_key();
    let groups = [GroupSpec::new(2, 3)];
    let shares = slip39_core::generate_mnemonics(1, &groups, &key, b"", true, 1)
        .expect("valid parameters should be accepted");

    // Corrupt one word of one share -- simulates a transcription error or
    // tampering, the same real-world risk ptc verify's checksum tests
    // already cover for the capsule manifest itself.
    let mut tampered = shares[0][0].clone();
    let first_word_len = tampered.split_whitespace().next().unwrap().len();
    tampered.replace_range(0..first_word_len, "zzzzzzzzzzzz");

    let mut picked: Vec<String> = shares[0][..2].to_vec();
    picked[0] = tampered;
    let picked_refs: Vec<&str> = picked.iter().map(String::as_str).collect();

    let result = slip39_core::combine_mnemonics(&picked_refs, b"");
    assert!(
        result.is_err(),
        "a corrupted share must be rejected, not silently accepted"
    );
}
