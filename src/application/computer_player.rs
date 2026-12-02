use crate::application::GameRecord;
use crate::domain::{Command, GameState, PlayerId};

mod belief;
mod commands;
mod knowledge;
mod rollout;
mod scoring;
mod search;
mod tree;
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComputerPolicy {
    Original,
    #[default]
    Lookahead,
}

pub struct ComputerDecision {
    pub candidate: Candidate,
    pub main_actions: usize,
    pub rollouts: usize,
    pub simulated_gain: i32,
}

pub fn choose_command(state: &GameState, player: &PlayerId) -> Result<Command, String> {
    let memories = vec![knowledge::HandKnowledge::default(); state.turn_order.len()];
    search::choose(
        state,
        player,
        &memories,
        HandCountCurve::default(),
        ComputerPolicy::default(),
    )
    .map(|decision| decision.candidate.command)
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
    analyze_record_candidate(record, player, curve, ComputerPolicy::default())
        .map(|decision| decision.candidate)
}

pub fn analyze_record_candidate(
    record: &GameRecord,
    player: &PlayerId,
    curve: HandCountCurve,
    policy: ComputerPolicy,
) -> Result<ComputerDecision, String> {
    let state = record.state();
    let mut public = knowledge::HandKnowledge::default();
    public.observe_public(record.events());
    let mut memories = vec![public; state.turn_order.len()];
    let seat = state
        .turn_order
        .iter()
        .position(|seat| seat == player)
        .ok_or("電腦席位不在座次中")?;
    let mut own = knowledge::HandKnowledge::default();
    own.observe(player, record.events());
    memories[seat] = own;
    search::choose(state, player, &memories, curve, policy)
}
