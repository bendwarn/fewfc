use fewfc::application::computer_player::Decision;
use fewfc::application::handle_command;
use fewfc::domain::GameState;

use super::{Check, check, trusted_command::trusted_command};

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
