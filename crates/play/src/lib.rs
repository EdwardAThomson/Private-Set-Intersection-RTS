//! The player: a window on one half of a match.
//!
//! Everything drawn comes from one [`sim::side::Side`], the person's own, which holds of the other side only
//! what sight tests and shots have shown it. The opponent is the scripted player at the other seat of a
//! [`split::Duel`] in the same program: the match is played as two halves with signed messages and Private Set
//! Intersection between them, exactly as it would be between two machines.
//!
//! The picture is drawn by the processor into a plain buffer of pixels ([`canvas`]), which the window shows. So
//! the same drawing can be made with no window at all, for tests and for pictures.

pub mod canvas;
pub mod ground;
pub mod look;
pub mod paint;
pub mod replay;
pub mod score;
pub mod sprites;
#[cfg(feature = "window")]
pub mod table;
pub mod ui;
