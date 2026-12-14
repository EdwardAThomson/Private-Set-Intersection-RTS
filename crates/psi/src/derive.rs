//! Every secret from one master key (the C++ library's `derivation.h`, from `docs/commit_reveal_spec.md`,
//! sections 3, 4 and 6).
//!
//! A player holds one 32-byte master key for a whole game. Each turn has a seed made from it, and each exchange
//! of that turn (a level of the cascade, a direction) has four sub-seeds, one per [`Role`]. So no secret is ever
//! used twice, and yet a referee who is given a turn's seed and the player's true set can work out every byte
//! the player should have sent that turn.
//!
//! The context strings are frozen. Changing one changes every byte after it.

use curve25519_dalek::scalar::Scalar;

const TURN_SEED_CONTEXT: &str = "PSI-turn-seed-v1";
const SUBSEED_CONTEXT: &str = "PSI-subseed-v1";
const COMMIT_CONTEXT: &str = "PSI-commit-v1";
const DUMMY_CONTEXT: &str = "PSI-dummy-v1";

/// What a sub-seed is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The sender's secret number for the exchange.
    Sender = 0,
    /// The start of the chain the receiver's blinding numbers come from.
    Receiver = 1,
    /// The dummies that pad a set to its fixed size.
    Padding = 2,
    /// The salt of the turn's commitment.
    Salt = 3,
}

/// The seed of one turn: `derive_key("PSI-turn-seed-v1", master || LE64(turn))`.
pub fn turn_seed(master: &[u8; 32], turn: u64) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_derive_key(TURN_SEED_CONTEXT);
    hasher.update(master);
    hasher.update(&turn.to_le_bytes());
    *hasher.finalize().as_bytes()
}

/// One sub-seed of a turn: `derive_key("PSI-subseed-v1", turn_seed || LE32(level) || direction || role)`.
/// `direction` is 0 when the first player asks and 1 when the second does.
pub fn subseed(turn_seed: &[u8; 32], level: u32, direction: u8, role: Role) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_derive_key(SUBSEED_CONTEXT);
    hasher.update(turn_seed);
    hasher.update(&level.to_le_bytes());
    hasher.update(&[direction, role as u8]);
    *hasher.finalize().as_bytes()
}

/// 32 derived bytes as a number of the group, never zero.
pub fn scalar_from_derived(bytes: &[u8; 32]) -> Scalar {
    let scalar = Scalar::from_bytes_mod_order(*bytes);
    if scalar == Scalar::ZERO {
        Scalar::ONE
    } else {
        scalar
    }
}

/// `count` values, each the BLAKE3 hash of the one before, starting from the hash of `seed`.
pub fn chain(count: usize, seed: &[u8; 32]) -> Vec<[u8; 32]> {
    let mut values = Vec::with_capacity(count);
    let mut current = *seed;
    for _ in 0..count {
        current = *blake3::hash(&current).as_bytes();
        values.push(current);
    }
    values
}

/// The sender's secret number for one exchange.
pub fn sender_scalar(turn_seed: &[u8; 32], level: u32, direction: u8) -> Scalar {
    scalar_from_derived(&subseed(turn_seed, level, direction, Role::Sender))
}

/// The receiver's blinding numbers for one exchange, one per element.
pub fn receiver_scalars(count: usize, turn_seed: &[u8; 32], level: u32, direction: u8) -> Vec<Scalar> {
    blinding(count, &subseed(turn_seed, level, direction, Role::Receiver))
}

/// Blinding numbers from a chain seed, one per element.
pub fn blinding(count: usize, seed: &[u8; 32]) -> Vec<Scalar> {
    chain(count, seed).iter().map(scalar_from_derived).collect()
}

/// A set padded to exactly `size` elements and sorted, so its size says nothing and a referee can rebuild it.
///
/// Dummy `i` is `"D:"` and the first 16 hex digits of `derive_key("PSI-dummy-v1", padding_seed || LE32(i))`. No
/// real element may start with `"D:"`. Each party's dummies come from its own secret, so one party's dummy
/// matching anything of the other's is as unlikely as guessing 64 bits. `None` if the set is already larger.
pub fn pad(elements: &[String], size: usize, padding_seed: &[u8; 32]) -> Option<Vec<String>> {
    if elements.len() > size {
        return None;
    }
    let mut padded = elements.to_vec();
    let mut i: u32 = 0;
    while padded.len() < size {
        let mut hasher = blake3::Hasher::new_derive_key(DUMMY_CONTEXT);
        hasher.update(padding_seed);
        hasher.update(&i.to_le_bytes());
        let derived = hasher.finalize();
        let mut dummy = String::from("D:");
        for byte in &derived.as_bytes()[..8] {
            dummy.push_str(&format!("{byte:02x}"));
        }
        padded.push(dummy);
        i += 1;
    }
    padded.sort();
    Some(padded)
}

/// Whether an element is padding.
pub fn is_dummy(element: &str) -> bool {
    element.starts_with("D:")
}

/// A set as one string: sorted, one element per line.
pub fn canonical(elements: &[String]) -> String {
    let mut sorted = elements.to_vec();
    sorted.sort();
    sorted.join("\n")
}

/// The commitment to a turn's real set: `H(canonical(set) || H(turn_seed) || salt)`, `H` being BLAKE3 key
/// derivation under `"PSI-commit-v1"` and the salt the turn's [`Role::Salt`] sub-seed at level 0, direction 0.
/// Opening it means showing the set and the turn seed.
pub fn commitment(elements: &[String], turn_seed: &[u8; 32]) -> [u8; 32] {
    let seed_hash = blake3::derive_key(COMMIT_CONTEXT, turn_seed);
    let salt = subseed(turn_seed, 0, 0, Role::Salt);
    let mut hasher = blake3::Hasher::new_derive_key(COMMIT_CONTEXT);
    hasher.update(canonical(elements).as_bytes());
    hasher.update(&seed_hash);
    hasher.update(&salt);
    *hasher.finalize().as_bytes()
}
