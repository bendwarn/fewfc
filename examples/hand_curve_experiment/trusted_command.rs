use fewfc::application::computer_player::Candidate;
use fewfc::domain::{Command, GameState};
use rand::{Rng, seq::SliceRandom};

pub(super) fn trusted_command(
    state: &GameState,
    candidate: &Candidate,
    shuffle: &mut impl Rng,
) -> Result<Command, String> {
    let Some(count) = candidate.random_hand_count else {
        return Ok(candidate.command.clone());
    };
    let next = state
        .turn_order
        .get((state.current_turn_index + 1) % state.turn_order.len())
        .ok_or("缺少可信隨機性的下家")?;
    let mut hand = state.hand(next).ok_or("缺少可信隨機性的目標手牌")?.to_vec();
    hand.shuffle(shuffle);
    hand.truncate(count);
    candidate
        .with_random_hand(hand)
        .ok_or_else(|| format!("此命令不接受可信隨機性：{:?}", candidate.command))
}
