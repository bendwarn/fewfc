use crate::application::GameRecord;
use crate::domain::{Command, GameState, PlayerId};

mod belief;
mod commands;
mod knowledge;
mod rollout;
mod scoring;
mod search;
mod tactics;
mod tree;
pub use commands::{Candidate, Decision, decision_for};
pub use scoring::score;
pub use tactics::{TacticalScores, TacticalTrace, TacticalWeights};

pub struct ComputerDecision {
    pub candidate: Candidate,
    pub main_actions: usize,
    pub rollouts: usize,
    pub simulated_gain: i32,
    pub avoidable_loss_worlds: usize,
    pub tactical_trace: Option<TacticalTrace>,
}

pub fn choose_command(state: &GameState, player: &PlayerId) -> Result<Command, String> {
    let memories = vec![knowledge::HandKnowledge::default(); state.turn_order.len()];
    search::choose(state, player, &memories).map(|decision| decision.candidate.command)
}

pub(crate) fn choose_record_command(
    record: &GameRecord,
    player: &PlayerId,
) -> Result<Command, String> {
    choose_record_candidate(record, player).map(|candidate| candidate.command)
}

/// 用對局紀錄選招，並保留執行時需要的可信隨機性資訊。
pub fn choose_record_candidate(
    record: &GameRecord,
    player: &PlayerId,
) -> Result<Candidate, String> {
    analyze_record_candidate(record, player).map(|decision| decision.candidate)
}

pub fn analyze_record_candidate(
    record: &GameRecord,
    player: &PlayerId,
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
    search::choose(state, player, &memories)
}
