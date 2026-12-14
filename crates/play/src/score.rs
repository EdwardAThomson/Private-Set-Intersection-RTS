//! How a match stands and what the fog costs: what the panel says besides what the side itself holds.

/// What the fog costs, for the panel that shows it.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Costs {
    pub tests: u32,
    /// One machine's work for the last sight test, and on average, in milliseconds.
    pub last_ms: f32,
    pub mean_ms: f32,
    /// What one machine has sent, in bytes for each second of play.
    pub sent_a_second: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Won,
    Lost,
    /// Both lost their last building in the same turn.
    Draw,
    /// The other player stopped answering or left, and the match is claimed. This cannot be proved to anyone
    /// else: the record shows what was signed, not what was never sent.
    Forfeit(String),
    /// The match could not go on, and why.
    Stopped(String),
}

/// How a match stands, as one number for those watching, and back.
pub fn state_of(outcome: Option<&Outcome>) -> u8 {
    match outcome {
        None => 0,
        Some(Outcome::Won | Outcome::Forfeit(_)) => 1,
        Some(Outcome::Lost) => 2,
        Some(Outcome::Draw) => 3,
        Some(Outcome::Stopped(_)) => 4,
    }
}

pub fn outcome_of(state: u8) -> Option<Outcome> {
    match state {
        0 => None,
        1 => Some(Outcome::Won),
        2 => Some(Outcome::Lost),
        3 => Some(Outcome::Draw),
        _ => Some(Outcome::Stopped("the match was stopped".to_string())),
    }
}
