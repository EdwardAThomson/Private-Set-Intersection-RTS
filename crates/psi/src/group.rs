//! The three hashes of the protocol. Each must stay exactly as it is: the C++ library's test vectors pin them.

use curve25519_dalek::ristretto::RistrettoPoint;
use sha2::{Digest, Sha512};

/// The key both parties derive for an element they share.
pub type Key = [u8; 32];
/// What the sender shows of one of its elements.
pub type Tag = [u8; 32];

const TAG_CONTEXT: &str = "PSI-membership-tag-v1";

/// An element as a point of the group: SHA-512, then the ristretto255 one-way map (Elligator 2, twice).
///
/// Nobody knows the discrete log of the result, and the protocol is only private because of that. It must never
/// become "hash to a number `h`, return `h * G`": with a known discrete log the receiver could work out the
/// sender's key for any element it cared to guess, and so read the sender's whole set from one exchange (the C++
/// library's `docs/security_hardening.md`, issue 2).
pub fn hash_to_group(element: &[u8]) -> RistrettoPoint {
    let wide: [u8; 64] = Sha512::digest(element).into();
    RistrettoPoint::from_uniform_bytes(&wide)
}

/// The key for a shared point: the first half of SHA-512 over its 32-byte encoding.
pub fn point_key(point: &RistrettoPoint) -> Key {
    let wide = Sha512::digest(point.compress().as_bytes());
    let mut key = [0u8; 32];
    key.copy_from_slice(&wide[..32]);
    key
}

/// The tag of a key: BLAKE3 in key-derivation mode under its own context, so a tag says nothing about the key it
/// came from.
pub fn membership_tag(key: &Key) -> Tag {
    blake3::derive_key(TAG_CONTEXT, key)
}
