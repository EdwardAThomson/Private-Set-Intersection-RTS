//! The exchange itself (the C++ library's `psi_protocol`, the functions with `Tag` in their names), and its
//! sealed form, in which each of the sender's elements also carries a packet that only a receiver holding the
//! same element can open.
//!
//! Nothing here chooses a secret. The caller gives the sender its number and the receiver its blinding numbers,
//! from [`crate::derive`] in a game that will be audited, or from fresh random bytes through
//! [`crate::derive::scalar_from_derived`] otherwise. Either way a secret is for one exchange only: a sender's
//! number used twice gives the same tag for the same element both times, and the receiver could then tell which
//! elements stayed, and spot an element it has matched before without seeing it again.

use std::collections::BTreeSet;

use crypto_secretbox::aead::{Aead, KeyInit};
use crypto_secretbox::XSalsa20Poly1305;
use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use curve25519_dalek::traits::Identity;

use crate::group::{hash_to_group, membership_tag, point_key, Key, Tag};
use crate::par;

/// A point as it crosses the wire.
pub type Wire = [u8; 32];

/// How many bytes longer a packet is than what it holds: the cipher's check.
pub const PACKET_OVERHEAD: usize = 16;

const PACKET_CONTEXT: &str = "PSI-packet-key-v1";

/// Why a message from the other party, or a call, was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The bytes at this place in the message are not a point of the group, or are the point that every number
    /// multiplies to itself.
    BadPoint(usize),
    /// The packet at this place in the sender's message carries a tag the receiver matched, yet does not open
    /// under that element's key. An honest sender never sends one.
    BadPacket(usize),
    /// A sealed message needs one payload per element, all of one length.
    Payloads,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::BadPoint(i) => write!(f, "value {i} of the message is not a usable point"),
            Error::BadPacket(i) => write!(f, "packet {i} matched but does not open"),
            Error::Payloads => write!(f, "a sealed message needs one payload per element, all of one length"),
        }
    }
}

impl std::error::Error for Error {}

fn decode(bytes: &Wire, at: usize) -> Result<RistrettoPoint, Error> {
    let point = CompressedRistretto(*bytes).decompress().ok_or(Error::BadPoint(at))?;
    if point == RistrettoPoint::identity() {
        return Err(Error::BadPoint(at));
    }
    Ok(point)
}

/// The key of an element's packet: the element's shared key under a context of its own. It seals that one packet
/// of that one exchange and nothing else, ever, which is why the cipher's nonce can be fixed.
pub fn packet_key(key: &Key) -> [u8; 32] {
    blake3::derive_key(PACKET_CONTEXT, key)
}

const NONCE: [u8; 24] = [0; 24];

/// A payload under XSalsa20-Poly1305 with a nonce of zeros, as libsodium's `crypto_secretbox_easy` writes it: the
/// 16-byte check, then the bytes. The key must be for this packet alone ([`packet_key`]).
pub fn seal(packet_key: &[u8; 32], payload: &[u8]) -> Vec<u8> {
    // Sealing fails only for a payload too long to count, which no caller has.
    XSalsa20Poly1305::new(packet_key.into()).encrypt(&NONCE.into(), payload).expect("a payload of ordinary size")
}

/// The payload of a packet, or `None` if it was not sealed under this key or has been changed since.
pub fn unseal(packet_key: &[u8; 32], packet: &[u8]) -> Option<Vec<u8>> {
    XSalsa20Poly1305::new(packet_key.into()).decrypt(&NONCE.into(), packet).ok()
}

/// One of the sender's elements in a sealed message: its tag, and what the sender says is there, readable only by
/// a receiver that asked about the same element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sealed {
    pub tag: Tag,
    /// The payload sealed under the element's [`packet_key`] ([`seal`]).
    pub packet: Vec<u8>,
}

/// The party that holds a set and learns nothing.
pub struct Sender {
    scalar: Scalar,
}

impl Sender {
    fn keys<E: AsRef<[u8]> + Sync>(elements: &[E], scalar: Scalar) -> Vec<Key> {
        par::map(elements, |_, e| point_key(&(scalar * hash_to_group(e.as_ref()))))
    }

    /// The first message: one tag per element, sorted by the tags' own bytes.
    ///
    /// In the order of the elements, the tags' places would say something: a set from [`crate::derive::pad`] is
    /// sorted with its dummies first, so the place of a tag the receiver matches would tell it how many
    /// elements sort before that one, and so how many dummies there are. The receiver only looks tags up, so
    /// the order carries nothing it needs. The C++ library does the same; [`Sender::start_sealed`] sorts too.
    pub fn start<E: AsRef<[u8]> + Sync>(elements: &[E], scalar: Scalar) -> (Sender, Vec<Tag>) {
        let mut tags: Vec<Tag> = Sender::keys(elements, scalar).iter().map(membership_tag).collect();
        tags.sort();
        (Sender { scalar }, tags)
    }

    /// The first message in sealed form: for each element its tag and a packet holding `payloads[i]`, sorted by
    /// tag so that a place in the message says nothing about the element.
    ///
    /// Every payload must be the same length, padding included in what the caller gives, so that a packet's size
    /// says nothing either. A set padded with dummies gives its dummies a payload like any other (zeros will do):
    /// nobody can open it, and it cannot be told from a real one.
    pub fn start_sealed<E: AsRef<[u8]> + Sync, P: AsRef<[u8]>>(
        elements: &[E],
        payloads: &[P],
        scalar: Scalar,
    ) -> Result<(Sender, Vec<Sealed>), Error> {
        let length = payloads.first().map_or(0, |p| p.as_ref().len());
        if payloads.len() != elements.len() || payloads.iter().any(|p| p.as_ref().len() != length) {
            return Err(Error::Payloads);
        }
        let mut sealed: Vec<Sealed> = Sender::keys(elements, scalar)
            .iter()
            .zip(payloads)
            .map(|(key, payload)| Sealed { tag: membership_tag(key), packet: seal(&packet_key(key), payload.as_ref()) })
            .collect();
        sealed.sort_by_key(|s| s.tag);
        Ok((Sender { scalar }, sealed))
    }

    /// The third message: each of the receiver's blinded points multiplied by the sender's number.
    pub fn answer(&self, blinded: &[Wire]) -> Result<Vec<Wire>, Error> {
        par::map(blinded, |i, b| Ok((self.scalar * decode(b, i)?).compress().to_bytes())).into_iter().collect()
    }
}

/// One element both parties hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    /// Which of the receiver's elements it is, counted from 0 in the order they were given.
    pub index: usize,
    /// The key both parties can derive for it, and nobody else.
    pub key: Key,
}

/// One element both parties hold, with what the sender sealed for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    /// Which of the receiver's elements it is, counted from 0 in the order they were given.
    pub index: usize,
    pub key: Key,
    pub payload: Vec<u8>,
}

/// The party that asks, and learns which of its elements the sender also holds.
pub struct Receiver {
    scalars: Vec<Scalar>,
}

impl Receiver {
    /// The second message: one blinded point per element, in the order given. `scalars` holds one blinding
    /// number per element, none of them zero.
    ///
    /// # Panics
    /// If there are fewer numbers than elements.
    pub fn start<E: AsRef<[u8]> + Sync>(elements: &[E], scalars: Vec<Scalar>) -> (Receiver, Vec<Wire>) {
        assert!(scalars.len() >= elements.len(), "one blinding number per element");
        let blinded = par::map(elements, |i, e| (scalars[i] * hash_to_group(e.as_ref())).compress().to_bytes());
        (Receiver { scalars }, blinded)
    }

    /// The key of each element as the sender would have it, from the sender's answer.
    fn keys(&self, transformed: &[Wire]) -> Result<Vec<Key>, Error> {
        let count = transformed.len().min(self.scalars.len());
        let mut inverses = self.scalars[..count].to_vec();
        Scalar::batch_invert(&mut inverses);
        par::map(&transformed[..count], |i, bytes| Ok(point_key(&(inverses[i] * decode(bytes, i)?))))
            .into_iter()
            .collect()
    }

    /// The intersection, from the sender's two messages. An element the receiver gave twice is matched once, at
    /// its first place.
    pub fn finish(&self, tags: &[Tag], transformed: &[Wire]) -> Result<Vec<Match>, Error> {
        let mut theirs = tags.to_vec();
        theirs.sort_unstable();
        let mut matched: BTreeSet<Tag> = BTreeSet::new();
        let mut matches = Vec::new();
        for (index, key) in self.keys(transformed)?.into_iter().enumerate() {
            let tag = membership_tag(&key);
            if theirs.binary_search(&tag).is_ok() && matched.insert(tag) {
                matches.push(Match { index, key });
            }
        }
        Ok(matches)
    }

    /// The intersection from a sealed message, each match with its packet opened. A packet whose tag matched but
    /// which does not open is the sender's lie, and is refused by its place in the message.
    pub fn open(&self, sealed: &[Sealed], transformed: &[Wire]) -> Result<Vec<Opened>, Error> {
        let mut theirs: Vec<(Tag, usize)> = sealed.iter().enumerate().map(|(at, s)| (s.tag, at)).collect();
        theirs.sort_unstable();
        let mut matched: BTreeSet<Tag> = BTreeSet::new();
        let mut opened = Vec::new();
        for (index, key) in self.keys(transformed)?.into_iter().enumerate() {
            let tag = membership_tag(&key);
            let Ok(found) = theirs.binary_search_by(|(t, _)| t.cmp(&tag)) else { continue };
            if !matched.insert(tag) {
                continue;
            }
            let at = theirs[found].1;
            let payload = unseal(&packet_key(&key), &sealed[at].packet).ok_or(Error::BadPacket(at))?;
            opened.push(Opened { index, key, payload });
        }
        Ok(opened)
    }
}
