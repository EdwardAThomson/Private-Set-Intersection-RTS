//! Private Set Intersection (PSI): two parties each hold a set, and one of them learns which elements both hold,
//! and nothing else. Neither set crosses the wire.
//!
//! This is a Rust port of Edward Thomson's C++ library (`EdwardAThomson/Private-Set-Intersection`), and it gives
//! the same bytes for the same inputs: `tests/vectors.rs` checks every value against vectors that the C++ code
//! wrote. The protocol, its security argument and its limits are that library's (`docs/security_hardening.md`,
//! `docs/commit_reveal_spec.md` there); what is here is the port.
//!
//! The **sender** ("Bob" in the C++ code) holds a set and learns nothing. The **receiver** ("Alice") holds a set
//! and learns the intersection. One exchange is three messages:
//!
//! ```text
//! sender   -> receiver   tags          one 32-byte tag per sender element
//! receiver -> sender     blinded       one 32-byte point per receiver element
//! sender   -> receiver   transformed   one 32-byte point per blinded point, in the same order
//! ```
//!
//! With `H` hashing an element to a ristretto255 point whose discrete log nobody knows, the sender's fresh secret
//! `b`, and the receiver's fresh secret `r_i` per element: a tag is `T(b * H(y))`, a blinded point is
//! `r_i * H(x_i)`, a transformed point is `b * r_i * H(x_i)`. The receiver takes `r_i` off again and has
//! `b * H(x_i)`, whose tag is among the sender's only if `x_i` is in the sender's set.
//!
//! In the **sealed** form ([`Sender::start_sealed`], [`Receiver::open`]) each tag comes with a packet, sealed under
//! a key made from `b * H(y)`. The receiver can open exactly the packets of the elements it shares, and the sender
//! never learns which those were. This form is new here; the C++ library has tags, and has packets, but not both
//! at once.
//!
//! [`derive`] holds the commit-reveal layer: every secret of a whole game comes from one master key per player,
//! so a referee who is later shown the key can work out every byte that player should have sent.
//!
//! What this protects against is a party that follows the protocol and looks at what it is sent. A party that
//! lies about its own set is not stopped here; it is caught afterwards, by the audit that [`derive`] makes
//! possible.
//!
//! The scalar arithmetic is curve25519-dalek's constant-time code. Nothing here reads the clock or the system's
//! randomness: the caller supplies every secret.

pub mod derive;
pub mod group;
mod par;
pub mod tag;

pub use group::{hash_to_group, membership_tag, point_key, Key, Tag};
pub use tag::{packet_key, seal, unseal, Error, Match, Opened, Receiver, Sealed, Sender, Wire, PACKET_OVERHEAD};
