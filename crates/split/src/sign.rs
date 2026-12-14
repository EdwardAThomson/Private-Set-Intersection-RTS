//! Who said what: each player's keys, the greeting that starts a match, and a seat that signs every message.
//!
//! A player has two secrets. The **master key** makes every secret of the protocol and is shown after the game,
//! for the audit. The **signing key** is never shown: it is what makes a message the player's own, so that the
//! record of a match is evidence. Were it made from the master key, anyone could forge the record once the
//! master key was out.

use std::sync::Arc;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sim::map::Map;
use sim::side::{Order, Side};

use crate::audit::Sent;
use crate::half::{Half, Seen};
use crate::wire::Reader;
use crate::{Error, Settings};

pub const SIGNATURE_BYTES: usize = 64;
const HELLO_BYTES: usize = 1 + 32 + 32 + 12 + 32;

/// A player's two secrets.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Keys {
    pub master: [u8; 32],
    pub signing: [u8; 32],
}

impl Keys {
    /// The public half of the signing key: who the player is to anyone reading a record.
    pub fn public(&self) -> [u8; 32] {
        SigningKey::from_bytes(&self.signing).verifying_key().to_bytes()
    }

    /// Keys made from a phrase: for tests and shows, where a game must come out the same each time. A real
    /// match takes both keys from the machine's source of randomness.
    pub fn from_phrase(phrase: &str) -> Keys {
        Keys {
            master: blake3::derive_key("psi-rts-phrase-master-v1", phrase.as_bytes()),
            signing: blake3::derive_key("psi-rts-phrase-signing-v1", phrase.as_bytes()),
        }
    }
}

/// What a player is held to before the game: a hash of its master key.
pub fn master_commitment(master: &[u8; 32]) -> [u8; 32] {
    blake3::derive_key("psi-rts-master-v1", master)
}

/// A hash of the map, so that both players are known to play on the same one.
pub fn map_hash(map: &Map) -> [u8; 32] {
    blake3::derive_key("psi-rts-map-v1", map.text().as_bytes())
}

/// The first message of a match: who the player is, the hash of its master key, and what it means to play.
///
/// ```text
/// player u8, public key 32, master key's hash 32, block u32, sight room u32, held room u32, map hash 32,
/// then the signature of all that by the public key 64
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello {
    pub player: u8,
    pub public: [u8; 32],
    pub master: [u8; 32],
    pub settings: Settings,
    pub map: [u8; 32],
}

impl Hello {
    fn body(&self) -> Vec<u8> {
        let mut out = vec![self.player];
        out.extend_from_slice(&self.public);
        out.extend_from_slice(&self.master);
        for n in [self.settings.block as u32, self.settings.sight_room as u32, self.settings.held_room as u32] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        out.extend_from_slice(&self.map);
        out
    }

    /// Reads a greeting and checks that it is signed by the key it names.
    pub fn read(bytes: &[u8]) -> Result<Hello, Error> {
        if bytes.len() != HELLO_BYTES + SIGNATURE_BYTES {
            return Err(Error::Hello("the wrong length"));
        }
        let mut r = Reader { bytes };
        let hello = Hello {
            player: r.u8()?,
            public: r.array()?,
            master: r.array()?,
            settings: Settings { block: r.u32()? as i32, sight_room: r.u32()? as usize, held_room: r.u32()? as usize },
            map: r.array()?,
        };
        if hello.player > 1 || hello.settings.block < 1 || hello.settings.block > 16 {
            return Err(Error::Hello("no such player, or no such block size"));
        }
        let mut signed = b"psi-rts-hello-v1".to_vec();
        signed.extend_from_slice(&bytes[..HELLO_BYTES]);
        if !verify(&hello.public, &signed, r.array()?) {
            return Err(Error::Signature);
        }
        Ok(hello)
    }
}

fn verify(public: &[u8; 32], signed: &[u8], signature: [u8; SIGNATURE_BYTES]) -> bool {
    VerifyingKey::from_bytes(public)
        .is_ok_and(|key| key.verify_strict(signed, &Signature::from_bytes(&signature)).is_ok())
}

/// What names a match: a hash of both greetings. Every signature in the match is over it, so that a message
/// from one match proves nothing in another.
pub fn match_id(hellos: [&[u8]; 2]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_derive_key("psi-rts-match-v1");
    hasher.update(hellos[0]);
    hasher.update(hellos[1]);
    *hasher.finalize().as_bytes()
}

/// One message as the record of a match keeps it: its hash, and its sender's signature. The audit works every
/// message out again, so the record need not hold them.
///
/// The signature is over the match, the turn, the kind of message and the hash. So an entry is good in one
/// place of one record only: whoever holds a record cannot move a player's message to another turn and have the
/// audit blame the player for it, and a third party can be handed a record by anyone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub digest: [u8; 32],
    pub signature: [u8; SIGNATURE_BYTES],
}

impl Entry {
    /// The entry for a signed message as it was sent.
    pub fn of(signed: &[u8]) -> Option<Entry> {
        let (message, signature) = signed.split_at_checked(signed.len().checked_sub(SIGNATURE_BYTES)?)?;
        Some(Entry { digest: *blake3::hash(message).as_bytes(), signature: signature.try_into().ok()? })
    }

    /// Whether `public` signed this message as its `kind` of message of `turn` in the match `id`.
    pub fn signed_by(&self, public: &[u8; 32], id: &[u8; 32], turn: u32, kind: Sent) -> bool {
        verify(public, &to_sign(id, turn, kind, &self.digest), self.signature)
    }
}

fn to_sign(id: &[u8; 32], turn: u32, kind: Sent, digest: &[u8; 32]) -> Vec<u8> {
    let mut signed = b"psi-rts-message-v2".to_vec();
    signed.extend_from_slice(id);
    signed.extend_from_slice(&turn.to_le_bytes());
    signed.push(kind as u8);
    signed.extend_from_slice(digest);
    signed
}

fn reveal_to_sign(id: &[u8; 32], player: u8, reveal: &[u8]) -> Vec<u8> {
    let mut signed = b"psi-rts-shown-v1".to_vec();
    signed.extend_from_slice(id);
    signed.push(player);
    signed.extend_from_slice(blake3::hash(reveal).as_bytes());
    signed
}

/// Whether `public` signed `reveal` (a [`crate::audit::Reveal`] as a file) as what `player` shows after the
/// match `id`.
pub fn reveal_signed_by(
    public: &[u8; 32],
    id: &[u8; 32],
    player: u8,
    reveal: &[u8],
    signature: [u8; SIGNATURE_BYTES],
) -> bool {
    verify(public, &reveal_to_sign(id, player, reveal), signature)
}

/// The other player, once greeted.
struct Met {
    id: [u8; 32],
    public: [u8; 32],
}

/// A half at the table: it greets the other player, signs everything its half sends, and takes nothing the
/// other player has not signed. Its turn goes as a [`Half`]'s does.
pub struct Seat {
    half: Half,
    key: SigningKey,
    hello: Vec<u8>,
    met: Option<Met>,
}

impl Seat {
    pub fn new(map: Arc<Map>, player: usize, keys: Keys, settings: Settings) -> Seat {
        Seat::from_side(Side::new(map, player), keys, settings)
    }

    /// A seat that takes up a side as it stands.
    pub fn from_side(side: Side, keys: Keys, settings: Settings) -> Seat {
        let key = SigningKey::from_bytes(&keys.signing);
        let hello = Hello {
            player: side.player as u8,
            public: key.verifying_key().to_bytes(),
            master: master_commitment(&keys.master),
            settings,
            map: map_hash(side.map()),
        };
        let mut bytes = hello.body();
        let mut signed = b"psi-rts-hello-v1".to_vec();
        signed.extend_from_slice(&bytes);
        bytes.extend_from_slice(&key.sign(&signed).to_bytes());
        Seat { half: Half::from_side(side, keys.master, settings), key, hello: bytes, met: None }
    }

    /// This seat's greeting, to send before anything else.
    pub fn hello(&self) -> &[u8] {
        &self.hello
    }

    /// Takes the other player's greeting. The two must mean to play the same match.
    pub fn meet(&mut self, theirs: &[u8]) -> Result<(), Error> {
        let (mine, other) = (Hello::read(&self.hello)?, Hello::read(theirs)?);
        if other.player == mine.player {
            return Err(Error::Hello("both players took the same seat"));
        }
        if other.settings != mine.settings || other.map != mine.map {
            return Err(Error::Hello("the players do not mean to play the same match"));
        }
        let hellos = if mine.player == 0 { [self.hello.as_slice(), theirs] } else { [theirs, self.hello.as_slice()] };
        self.met = Some(Met { id: match_id(hellos), public: other.public });
        Ok(())
    }

    pub fn half(&self) -> &Half {
        &self.half
    }

    /// The half itself, to hack it.
    pub fn half_mut(&mut self) -> &mut Half {
        &mut self.half
    }

    pub fn side(&self) -> &Side {
        self.half.side()
    }

    fn sign(&self, mut message: Vec<u8>, turn: u32, kind: Sent) -> Result<Vec<u8>, Error> {
        let met = self.met.as_ref().ok_or(Error::Hello("no greeting yet"))?;
        let digest = blake3::hash(&message);
        message.extend_from_slice(&self.key.sign(&to_sign(&met.id, turn, kind, digest.as_bytes())).to_bytes());
        Ok(message)
    }

    /// The message inside a signed one, if the other player signed it as its `kind` of message of `turn` in
    /// this match.
    fn checked<'a>(&self, signed: &'a [u8], turn: u32, kind: Sent) -> Result<&'a [u8], Error> {
        let met = self.met.as_ref().ok_or(Error::Hello("no greeting yet"))?;
        let entry = Entry::of(signed).ok_or(Error::Signature)?;
        if !entry.signed_by(&met.public, &met.id, turn, kind) {
            return Err(Error::Signature);
        }
        Ok(&signed[..signed.len() - SIGNATURE_BYTES])
    }

    /// This player's signature on what it shows after the match (a [`crate::audit::Reveal`] as a file), so
    /// that someone handed it by the other player knows it is this player's own.
    pub fn sign_reveal(&self, reveal: &[u8]) -> Result<[u8; SIGNATURE_BYTES], Error> {
        let met = self.met.as_ref().ok_or(Error::Hello("no greeting yet"))?;
        Ok(self.key.sign(&reveal_to_sign(&met.id, self.half.side().player as u8, reveal)).to_bytes())
    }

    /// The match this seat is in, once the other player is greeted.
    pub fn match_id(&self) -> Option<[u8; 32]> {
        self.met.as_ref().map(|met| met.id)
    }

    /// The other player's public key, once greeted.
    pub fn other_public(&self) -> Option<[u8; 32]> {
        self.met.as_ref().map(|met| met.public)
    }

    pub fn start_turn(&mut self, last: Option<&[u8]>) -> Result<Option<Vec<u8>>, Error> {
        if self.met.is_none() {
            return Err(Error::Hello("no greeting yet"));
        }
        let turn = self.half.turn();
        let last = last.map(|signed| self.checked(signed, turn.wrapping_sub(1), Sent::Turn)).transpose()?;
        self.half.start_turn(last)?.map(|ask| self.sign(ask, turn, Sent::Ask)).transpose()
    }

    pub fn answer(&mut self, ask: &[u8]) -> Result<Vec<u8>, Error> {
        let turn = self.half.turn();
        let answer = self.half.answer(self.checked(ask, turn, Sent::Ask)?)?;
        self.sign(answer, turn, Sent::Answer)
    }

    pub fn see(&mut self, answer: &[u8]) -> Result<Seen, Error> {
        self.half.see(self.checked(answer, self.half.turn(), Sent::Answer)?)
    }

    pub fn end_turn(&mut self, orders: &[Vec<Order>]) -> Result<Vec<u8>, Error> {
        let turn = self.half.turn();
        let message = self.half.end_turn(orders)?;
        self.sign(message, turn, Sent::Turn)
    }

    /// Whether the other player's turn message for the turn this seat has just ended says that it has lost its
    /// last building. The half itself takes the message at the start of the next turn; this is for a match to
    /// know that there will be none.
    pub fn concedes(&self, signed: &[u8]) -> Result<bool, Error> {
        let turn = self.half.turn().wrapping_sub(1);
        match crate::wire::Message::decode(self.checked(signed, turn, Sent::Turn)?)? {
            crate::wire::Message::Turn { lost, .. } => Ok(lost),
            _ => Err(Error::Message("not a turn message")),
        }
    }
}
