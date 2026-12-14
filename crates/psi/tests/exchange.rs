//! What the exchange does, apart from matching the C++ bytes (`vectors.rs`).

use curve25519_dalek::ristretto::RistrettoPoint;
use curve25519_dalek::traits::Identity;
use psi::derive::{self, Role};
use psi::{Error, Receiver, Sender};

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// One exchange between two masters at a turn; the receiver's matched elements.
fn run(owned: &[String], seen: &[String], turn: u64) -> Vec<String> {
    let sender_seed = derive::turn_seed(&[5; 32], turn);
    let receiver_seed = derive::turn_seed(&[6; 32], turn);
    let (sender, tags) = Sender::start(owned, derive::sender_scalar(&sender_seed, 0, 0));
    let (receiver, blinded) = Receiver::start(seen, derive::receiver_scalars(seen.len(), &receiver_seed, 0, 0));
    let transformed = sender.answer(&blinded).unwrap();
    receiver.finish(&tags, &transformed).unwrap().iter().map(|m| seen[m.index].clone()).collect()
}

#[test]
fn the_receiver_learns_the_shared_elements_and_only_those() {
    let owned = strings(&["1 1", "2 2", "3 3", "9 9"]);
    let seen = strings(&["0 0", "2 2", "9 9", "4 4", "7 7"]);
    assert_eq!(run(&owned, &seen, 1), strings(&["2 2", "9 9"]));
    assert!(run(&owned, &strings(&["5 5"]), 1).is_empty());
    assert!(run(&[], &seen, 1).is_empty());
    assert!(run(&owned, &[], 1).is_empty());
}

#[test]
fn an_element_given_twice_is_matched_once() {
    let owned = strings(&["2 2"]);
    let seen = strings(&["2 2", "1 1", "2 2"]);
    assert_eq!(run(&owned, &seen, 3), strings(&["2 2"]));
}

#[test]
fn nothing_on_the_wire_repeats_from_turn_to_turn() {
    let owned = strings(&["1 1", "2 2"]);
    let seen = strings(&["2 2", "8 8"]);
    let mut wire: Vec<[u8; 32]> = Vec::new();
    for turn in 0..3 {
        let sender_seed = derive::turn_seed(&[5; 32], turn);
        let receiver_seed = derive::turn_seed(&[6; 32], turn);
        let (sender, tags) = Sender::start(&owned, derive::sender_scalar(&sender_seed, 0, 0));
        let (_, blinded) = Receiver::start(&seen, derive::receiver_scalars(seen.len(), &receiver_seed, 0, 0));
        let transformed = sender.answer(&blinded).unwrap();
        wire.extend(tags);
        wire.extend(blinded);
        wire.extend(transformed);
    }
    let total = wire.len();
    wire.sort();
    wire.dedup();
    assert_eq!(wire.len(), total, "the same sets at three turns share no tag and no point");
}

#[test]
fn each_level_and_direction_has_its_own_secrets() {
    let seed = derive::turn_seed(&[5; 32], 4);
    let mut scalars = vec![
        derive::sender_scalar(&seed, 0, 0),
        derive::sender_scalar(&seed, 0, 1),
        derive::sender_scalar(&seed, 1, 0),
        derive::receiver_scalars(1, &seed, 0, 0)[0],
        derive::receiver_scalars(1, &seed, 0, 1)[0],
    ];
    let total = scalars.len();
    scalars.sort_by_key(|s| s.to_bytes());
    scalars.dedup();
    assert_eq!(scalars.len(), total);
}

#[test]
fn bytes_that_are_no_point_are_refused() {
    let seed = derive::turn_seed(&[5; 32], 4);
    let (sender, tags) = Sender::start(&strings(&["1 1"]), derive::sender_scalar(&seed, 0, 0));
    let (receiver, mut blinded) = Receiver::start(&strings(&["1 1", "2 2"]), derive::receiver_scalars(2, &seed, 0, 0));

    // Not a point of the group at all.
    let good = blinded[1];
    blinded[1] = [0xFF; 32];
    assert_eq!(sender.answer(&blinded), Err(Error::BadPoint(1)));
    // The point that stays itself under every number: it would come back unchanged and say nothing.
    blinded[1] = RistrettoPoint::identity().compress().to_bytes();
    assert_eq!(sender.answer(&blinded), Err(Error::BadPoint(1)));

    blinded[1] = good;
    let mut transformed = sender.answer(&blinded).unwrap();
    transformed[0] = [0xFF; 32];
    assert_eq!(receiver.finish(&tags, &transformed), Err(Error::BadPoint(0)));
}

#[test]
fn padding_fills_to_the_size_and_never_matches() {
    let seed = derive::turn_seed(&[5; 32], 4);
    let other = derive::turn_seed(&[6; 32], 4);
    let real = strings(&["L1:3 4", "L1:0 0"]);
    let padded = derive::pad(&real, 16, &derive::subseed(&seed, 0, 0, Role::Padding)).unwrap();
    assert_eq!(padded.len(), 16);
    assert_eq!(padded.iter().filter(|e| derive::is_dummy(e)).count(), 14);
    assert!(padded.windows(2).all(|w| w[0] < w[1]), "sorted, and no dummy twice");
    assert!(derive::pad(&real, 1, &seed).is_none(), "a set larger than the size is not cut");

    // Two parties' dummies come from two secrets: all padding against all padding matches nothing.
    let theirs = derive::pad(&[], 16, &derive::subseed(&other, 0, 0, Role::Padding)).unwrap();
    assert!(run(&padded, &theirs, 4).is_empty());
}

/// A set is padded so that its size says nothing, and [`derive::pad`] returns it sorted, with every dummy
/// (`D:...`) ahead of every real element (`L...`). Were the tags sent in that order, the receiver that matched
/// the sender's first real element would read off how many dummies there are. So the tags go out sorted by
/// their own bytes, which follow from nothing the receiver knows.
#[test]
fn the_place_of_a_tag_does_not_give_the_set_size_away() {
    let seed = derive::turn_seed(&[5; 32], 4);
    let real = strings(&["L1:0 0", "L1:5 5", "L1:9 9"]);
    let padded = derive::pad(&real, 16, &derive::subseed(&seed, 0, 0, Role::Padding)).unwrap();
    assert_eq!(padded.iter().position(|e| e == "L1:0 0"), Some(13), "13 dummies sort ahead of the real ones");
    let (sender, tags) = Sender::start(&padded, derive::sender_scalar(&seed, 0, 0));
    assert!(tags.is_sorted(), "sorted by their own bytes");

    let seen = strings(&["L1:0 0"]);
    let (receiver, blinded) =
        Receiver::start(&seen, derive::receiver_scalars(1, &derive::turn_seed(&[6; 32], 4), 0, 0));
    let matches = receiver.finish(&tags, &sender.answer(&blinded).unwrap()).unwrap();
    assert_eq!(matches.len(), 1, "the match is still found");
    let tag = psi::membership_tag(&matches[0].key);
    // One fixed case: with these keys the matched tag does not happen to stand 14th.
    assert_ne!(tags.iter().position(|t| *t == tag), Some(13), "its place is not the element's place");
}
