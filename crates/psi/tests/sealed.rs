//! The sealed form: each of the sender's elements carries a packet that only a receiver holding the same element
//! can open, and the sender never learns which were opened.

use psi::derive::{self, Role};
use psi::{Error, Receiver, Sealed, Sender, PACKET_OVERHEAD};

const PAYLOAD: usize = 24;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// What stands on a cell, padded to the fixed payload length.
fn payload(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    assert!(bytes.len() <= PAYLOAD);
    bytes.resize(PAYLOAD, 0);
    bytes
}

/// The sender's padded set with a payload for each element: `things` for the real ones, zeros for the dummies.
fn padded(things: &[(&str, &str)], size: usize, seed: &[u8; 32]) -> (Vec<String>, Vec<Vec<u8>>) {
    let real: Vec<String> = things.iter().map(|(cell, _)| cell.to_string()).collect();
    let set = derive::pad(&real, size, &derive::subseed(seed, 0, 0, Role::Padding)).unwrap();
    let payloads = set
        .iter()
        .map(|cell| things.iter().find(|(c, _)| c == cell).map_or_else(|| payload(""), |(_, what)| payload(what)))
        .collect();
    (set, payloads)
}

struct Run {
    sealed: Vec<Sealed>,
    transformed: Vec<[u8; 32]>,
    receiver: Receiver,
}

fn run(things: &[(&str, &str)], seen: &[String], turn: u64) -> Run {
    let sender_seed = derive::turn_seed(&[5; 32], turn);
    let receiver_seed = derive::turn_seed(&[6; 32], turn);
    let (set, payloads) = padded(things, 16, &sender_seed);
    let (sender, sealed) = Sender::start_sealed(&set, &payloads, derive::sender_scalar(&sender_seed, 0, 0)).unwrap();
    let (receiver, blinded) = Receiver::start(seen, derive::receiver_scalars(seen.len(), &receiver_seed, 0, 0));
    let transformed = sender.answer(&blinded).unwrap();
    Run { sealed, transformed, receiver }
}

const THINGS: [(&str, &str); 3] = [("L2:3 4", "tank 7 5 hp 80"), ("L2:9 9", "harvester 18 19"), ("L2:0 1", "hq 0 2")];

#[test]
fn the_receiver_reads_what_is_on_the_cells_it_shares_and_nothing_else() {
    let seen = strings(&["L2:1 1", "L2:9 9", "L2:3 4", "L2:5 5"]);
    let r = run(&THINGS, &seen, 2);
    let opened = r.receiver.open(&r.sealed, &r.transformed).unwrap();
    let read: Vec<(String, Vec<u8>)> = opened.iter().map(|o| (seen[o.index].clone(), o.payload.clone())).collect();
    assert_eq!(
        read,
        vec![("L2:9 9".to_string(), payload("harvester 18 19")), ("L2:3 4".to_string(), payload("tank 7 5 hp 80"))]
    );

    // The keys it holds open those two packets and no other: the headquarters on "L2:0 1" and the thirteen
    // dummies stay shut.
    let mut shut = 0;
    for packet in &r.sealed {
        if !opened.iter().any(|o| psi::unseal(&psi::packet_key(&o.key), &packet.packet).is_some()) {
            shut += 1;
        }
    }
    assert_eq!(shut, 14);
}

#[test]
fn every_packet_looks_alike() {
    let r = run(&THINGS, &strings(&["L2:3 4"]), 2);
    assert_eq!(r.sealed.len(), 16);
    assert!(r.sealed.iter().all(|s| s.packet.len() == PAYLOAD + PACKET_OVERHEAD));
    assert!(r.sealed.windows(2).all(|w| w[0].tag < w[1].tag), "sorted by tag, so a place says nothing");
    let mut packets: Vec<&Vec<u8>> = r.sealed.iter().map(|s| &s.packet).collect();
    packets.sort();
    packets.dedup();
    assert_eq!(packets.len(), 16, "thirteen dummies hold the same zeros and no two packets are alike");
}

#[test]
fn the_same_turn_gives_the_same_bytes_and_another_turn_none_of_them() {
    let seen = strings(&["L2:3 4"]);
    let (a, again, later) = (run(&THINGS, &seen, 2), run(&THINGS, &seen, 2), run(&THINGS, &seen, 3));
    assert_eq!(a.sealed, again.sealed, "a referee recomputing the turn gets the very message");
    for packet in &a.sealed {
        assert!(later.sealed.iter().all(|l| l.tag != packet.tag && l.packet != packet.packet));
    }
}

#[test]
fn a_packet_that_was_changed_is_refused_where_it_matched() {
    let seen = strings(&["L2:3 4"]);
    let mut r = run(&THINGS, &seen, 2);
    let key = r.receiver.open(&r.sealed, &r.transformed).unwrap()[0].key;
    let at = r.sealed.iter().position(|s| s.tag == psi::membership_tag(&key)).unwrap();

    // A packet the receiver does not match can be anything: it is never opened.
    let other = (at + 1) % r.sealed.len();
    r.sealed[other].packet[20] ^= 1;
    assert_eq!(r.receiver.open(&r.sealed, &r.transformed).unwrap().len(), 1);

    r.sealed[at].packet[20] ^= 1;
    assert_eq!(r.receiver.open(&r.sealed, &r.transformed), Err(Error::BadPacket(at)));
}

#[test]
fn payloads_must_be_one_per_element_and_one_length() {
    let scalar = derive::sender_scalar(&[1; 32], 0, 0);
    let cells = strings(&["L2:1 1", "L2:2 2"]);
    assert!(matches!(Sender::start_sealed(&cells, &[payload("a")], scalar), Err(Error::Payloads)));
    assert!(matches!(Sender::start_sealed(&cells, &[vec![1u8; 4], vec![1u8; 5]], scalar), Err(Error::Payloads)));
    assert!(Sender::start_sealed(&cells, &[payload("a"), payload("b")], scalar).is_ok());
    let none: [Vec<u8>; 0] = [];
    assert!(Sender::start_sealed(&none, &none, scalar).unwrap().1.is_empty());
}
