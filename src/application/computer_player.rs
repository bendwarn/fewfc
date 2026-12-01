use crate::application::GameRecord;
use crate::domain::{Command, GameState, PlayerId};

mod commands;
mod knowledge;
mod rollout;
mod scoring;
mod search;
pub use commands::{Candidate, Decision, decision_for};
pub use scoring::score;

/// 手牌張數的估值曲線，零張和五張的分數固定供對照。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HandCountCurve {
    #[default]
    Linear,
    DiminishingReturns,
    IncreasingReturns,
}

impl HandCountCurve {
    fn adjustment(self, count: usize) -> i32 {
        let table = match self {
            Self::Linear => return 0,
            Self::DiminishingReturns => [0, 4, 6, 6, 4, 0],
            Self::IncreasingReturns => [0, -4, -6, -6, -4, 0],
        };
        table[count.min(5)]
    }

    fn delta(self, before: usize, after: usize) -> i32 {
        self.adjustment(after) - self.adjustment(before)
    }
}

pub fn choose_command(state: &GameState, player: &PlayerId) -> Result<Command, String> {
    search::choose(
        state,
        player,
        &knowledge::HandKnowledge::default(),
        HandCountCurve::default(),
    )
    .map(|candidate| candidate.command)
}

pub(crate) fn choose_record_command(
    record: &GameRecord,
    player: &PlayerId,
) -> Result<Command, String> {
    choose_record_candidate(record, player, HandCountCurve::default())
        .map(|candidate| candidate.command)
}

/// 用指定的手牌張數權重選招，並保留執行時需要的可信隨機性資訊。
pub fn choose_record_candidate(
    record: &GameRecord,
    player: &PlayerId,
    curve: HandCountCurve,
) -> Result<Candidate, String> {
    let mut knowledge = knowledge::HandKnowledge::default();
    knowledge.observe(player, record.events());
    search::choose(record.state(), player, &knowledge, curve)
}
