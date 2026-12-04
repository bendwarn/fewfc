use fewfc::application::computer_player::{Candidate, Decision};
use fewfc::application::handle_command;
use fewfc::domain::{Command, GameState};
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};

use super::{Check, check};

pub(super) fn validate_offer_set(state: &GameState, decision: &Decision) -> Check<()> {
    let mut validation_rng = StdRng::seed_from_u64(0);
    for candidate in &decision.candidates {
        let command = trusted_command(state, candidate, &mut validation_rng)?;
        check(handle_command(state, command))
            .map_err(|error| format!("提供無效命令 {:?}：{error}", candidate.command))?;
    }
    Ok(())
}

fn trusted_command(
    state: &GameState,
    candidate: &Candidate,
    shuffle: &mut impl Rng,
) -> Check<Command> {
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
