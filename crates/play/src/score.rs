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
    /// The match could not go on, and why. A turn that ran out of time and a lost connection both end here,
    /// with no winner: the record shows what was signed, not what was never sent, so this machine cannot
    /// know whether the other player left, was cut off by someone, or was never at fault at all.
    Stopped(String),
}

/// How a match stands, as one number for those watching, and back.
pub fn state_of(outcome: Option<&Outcome>) -> u8 {
    match outcome {
        None => 0,
        Some(Outcome::Won) => 1,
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
