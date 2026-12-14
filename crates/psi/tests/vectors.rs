//! The Rust port against the C++ library: every value in `tests/vectors/cpp.txt` was written by the C++ code
//! (`tools/vectors/gen_vectors.cpp`), and every one must come out of this crate byte for byte.

use curve25519_dalek::scalar::Scalar;
use psi::derive::{self, Role};
use psi::{hash_to_group, membership_tag, point_key, Receiver, Sender};

/// One `[name]` block of the file: its lines in order.
struct Case {
    name: String,
    lines: Vec<(String, String)>,
}

impl Case {
    fn all(&self, key: &str) -> Vec<String> {
        self.lines.iter().filter(|(k, _)| k == key).map(|(_, v)| v.clone()).collect()
    }

    fn one(&self, key: &str) -> String {
        let found = self.all(key);
        assert_eq!(found.len(), 1, "{}: one `{key}`", self.name);
        found[0].clone()
    }

    fn number(&self, key: &str) -> u64 {
        self.one(key).parse().unwrap()
    }
}

fn cases() -> Vec<Case> {
    let text = include_str!("vectors/cpp.txt");
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[') {
            cases.push(Case { name: name.trim_end_matches(']').to_string(), lines: Vec::new() });
            continue;
        }
        // An empty value is written as "key = " and the line's trailing space is kept.
        let (key, value) = line.split_once(" = ").unwrap_or_else(|| panic!("a line with no ` = `: {line:?}"));
        cases.last_mut().unwrap().lines.push((key.to_string(), value.to_string()));
    }
    cases
}

fn case(name: &str) -> Case {
    cases().into_iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no case {name}"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> [u8; 32] {
    assert_eq!(text.len(), 64, "32 bytes of hex: {text}");
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap();
    }
    out
}

fn hexes(values: &[[u8; 32]]) -> Vec<String> {
    values.iter().map(|v| hex(v)).collect()
}

#[test]
fn the_three_hashes_match() {
    let c = case("primitives");
    let messages = c.all("message");
    assert_eq!(messages.len(), 6);
    let (points, keys, tags) = (c.all("point"), c.all("key"), c.all("tag"));
    for (i, message) in messages.iter().enumerate() {
        let point = hash_to_group(message.as_bytes());
        assert_eq!(hex(point.compress().as_bytes()), points[i], "point of {message:?}");
        let key = point_key(&point);
        assert_eq!(hex(&key), keys[i], "key of {message:?}");
        assert_eq!(hex(&membership_tag(&key)), tags[i], "tag of {message:?}");
    }
}

#[test]
fn the_chain_and_the_reduction_match() {
    let c = case("primitives");
    let chain = derive::chain(4, &unhex(&c.one("chain_seed")));
    assert_eq!(hexes(&chain), c.all("chain"));
    let scalars: Vec<String> = chain.iter().map(|v| hex(derive::scalar_from_derived(v).as_bytes())).collect();
    assert_eq!(scalars, c.all("chain_scalar"));

    let (inputs, outputs) = (c.all("reduce_in"), c.all("reduce_out"));
    assert_eq!(inputs.len(), 2);
    for (input, output) in inputs.iter().zip(&outputs) {
        assert_eq!(&hex(derive::scalar_from_derived(&unhex(input)).as_bytes()), output, "reducing {input}");
    }
    // Zero is never a secret: it becomes one.
    assert_eq!(derive::scalar_from_derived(&[0u8; 32]), Scalar::ONE);
}

#[test]
fn the_seeds_match() {
    let c = case("primitives");
    let master = unhex(&c.one("master"));
    let turns = c.all("turn");
    assert_eq!(turns.len(), 3);
    for (i, turn) in turns.iter().enumerate() {
        let seed = derive::turn_seed(&master, turn.parse().unwrap());
        assert_eq!(hex(&seed), c.all("turn_seed")[i], "turn {turn}");
        assert_eq!(hex(&derive::subseed(&seed, 0, 0, Role::Sender)), c.all("subseed_0_0_0")[i]);
        assert_eq!(hex(&derive::subseed(&seed, 1, 1, Role::Padding)), c.all("subseed_1_1_2")[i]);
        assert_eq!(hex(&derive::subseed(&seed, 258, 0, Role::Salt)), c.all("subseed_258_0_3")[i]);
    }
}

/// The packets' cipher is libsodium's secretbox, byte for byte.
#[test]
fn the_cipher_matches() {
    let c = case("secretbox");
    let key = unhex(&c.one("key"));
    let (messages, sealed) = (c.all("message"), c.all("sealed"));
    assert_eq!(messages.len(), 3);
    for (message, expected) in messages.iter().zip(&sealed) {
        let packet = psi::seal(&key, message.as_bytes());
        assert_eq!(&hex(&packet), expected, "sealing {message:?}");
        assert_eq!(packet.len(), message.len() + psi::PACKET_OVERHEAD);
        assert_eq!(psi::unseal(&key, &packet).as_deref(), Some(message.as_bytes()));
    }
    let mut other = key;
    other[0] ^= 1;
    assert_eq!(psi::unseal(&other, &psi::seal(&key, b"tank")), None, "another key opens nothing");
}

/// One whole exchange, each message and each secret against the C++ run of the same inputs.
fn exchange(name: &str) {
    let c = case(name);
    let (turn, level, direction) = (c.number("turn"), c.number("level") as u32, c.number("dir") as u8);
    let sender_seed = derive::turn_seed(&unhex(&c.one("sender_master")), turn);
    let receiver_seed = derive::turn_seed(&unhex(&c.one("receiver_master")), turn);
    let (sender_set, receiver_set) = (c.all("sender_element"), c.all("receiver_element"));

    assert_eq!(hex(&derive::commitment(&sender_set, &sender_seed)), c.one("sender_commitment"), "{name}");
    assert_eq!(hex(&derive::commitment(&receiver_set, &receiver_seed)), c.one("receiver_commitment"), "{name}");

    let sender_padded = derive::pad(
        &sender_set,
        c.number("sender_max") as usize,
        &derive::subseed(&sender_seed, level, direction, Role::Padding),
    )
    .unwrap();
    let receiver_padded = derive::pad(
        &receiver_set,
        c.number("receiver_max") as usize,
        &derive::subseed(&receiver_seed, level, direction, Role::Padding),
    )
    .unwrap();
    assert_eq!(sender_padded, c.all("sender_padded"), "{name}: the sender's padded set");
    assert_eq!(receiver_padded, c.all("receiver_padded"), "{name}: the receiver's padded set");

    let scalar = derive::sender_scalar(&sender_seed, level, direction);
    assert_eq!(hex(scalar.as_bytes()), c.one("sender_scalar"), "{name}");
    let (sender, tags) = Sender::start(&sender_padded, scalar);
    assert_eq!(hexes(&tags), c.all("tag"), "{name}: tags");

    let blinding = derive::receiver_scalars(receiver_padded.len(), &receiver_seed, level, direction);
    let written: Vec<String> = blinding.iter().map(|s| hex(s.as_bytes())).collect();
    assert_eq!(written, c.all("blinding"), "{name}: blinding numbers");
    let (receiver, blinded) = Receiver::start(&receiver_padded, blinding);
    assert_eq!(hexes(&blinded), c.all("blinded"), "{name}: blinded points");

    let transformed = sender.answer(&blinded).unwrap();
    assert_eq!(hexes(&transformed), c.all("transformed"), "{name}: transformed points");

    let matches = receiver.finish(&tags, &transformed).unwrap();
    let elements: Vec<String> = matches.iter().map(|m| receiver_padded[m.index].clone()).collect();
    let keys: Vec<String> = matches.iter().map(|m| hex(&m.key)).collect();
    assert_eq!(elements, c.all("match"), "{name}: the intersection");
    assert_eq!(keys, c.all("match_key"), "{name}: the shared keys");
    assert!(elements.iter().all(|e| !derive::is_dummy(e)), "{name}: no dummy ever matches");
}

#[test]
fn a_small_exchange_matches() {
    exchange("small");
}

#[test]
fn an_exchange_of_cells_matches() {
    exchange("cells");
}

#[test]
fn an_exchange_with_nothing_in_common_matches() {
    exchange("apart");
    assert!(case("apart").all("match").is_empty());
}
