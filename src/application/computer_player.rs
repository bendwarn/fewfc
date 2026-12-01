use crate::domain::{Command, GameError, GameState, PlayerId, ValidationError};
use crate::rules::OfficialRules;

mod commands;
mod scoring;
pub use commands::{Candidate, Decision, decision_for};
pub use scoring::score;

pub fn choose_command(state: &GameState, player: &PlayerId) -> Result<Command, String> {
    let decision = commands::decision_for_policy(state, player, false)?;
    let card_def = |card| {
        let definition = state.card_def(card).expect("候選命令使用的牌面必須存在");
        (definition.element, definition.level.value() as i32)
    };
    let scoring = scoring::Scoring::new(&decision, card_def);
    let mut candidates = decision
        .candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| (scoring.candidate(candidate), index, candidate))
        .collect::<Vec<_>>();
    candidates.sort_unstable_by_key(|(score, index, _)| std::cmp::Reverse((*score, *index)));
    let rules = OfficialRules::new();
    for (_, _, candidate) in candidates {
        match rules.decide_command(state, candidate.command.clone()) {
            Ok(_)
            | Err(GameError::Validation(ValidationError::TrustedRandomSelectionRequired {
                ..
            })) => {
                return Ok(candidate.command.clone());
            }
            Err(GameError::Validation(_)) => {}
            Err(error) => return Err(format!("{error:?}")),
        }
    }
    Err("電腦找不到可提交的命令".into())
}
