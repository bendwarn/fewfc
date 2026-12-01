use fewfc::application::computer_player::{Candidate, Decision};
use fewfc::application::handle_command;
use fewfc::domain::{Command, GameState};
use rand::{Rng, seq::SliceRandom};

use super::{Check, check};

pub(super) fn trusted_command(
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
    Ok(match candidate.command.clone() {
        Command::PerformFormation {
            player,
            formation_id,
            cards,
            declared_targets,
        } => Command::PerformFormationWithTrustedRandomness {
            player,
            formation_id,
            cards,
            declared_targets,
            random_cards: hand,
        },
        Command::UseSpiritSkill {
            player,
            skill,
            selected_card,
            declared_level,
        } => Command::UseSpiritSkillWithTrustedRandomness {
            player,
            skill,
            selected_card,
            declared_level,
            random_cards: hand,
        },
        command => return Err(format!("此命令不接受可信隨機性：{command:?}")),
    })
}

pub(super) fn validate_offer_set(state: &GameState, decision: &Decision) -> Check<()> {
    use rand::{SeedableRng, rngs::StdRng};
    let mut validation_rng = StdRng::seed_from_u64(0);
    for candidate in &decision.candidates {
        let command = trusted_command(state, candidate, &mut validation_rng)?;
        check(handle_command(state, command))
            .map_err(|error| format!("提供無效命令 {:?}：{error}", candidate.command))?;
    }
    Ok(())
}
