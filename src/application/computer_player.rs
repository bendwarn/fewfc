use crate::domain::{
    CardInstanceId, ChoiceAnswer, Command, Element, GameError, GameState, PlayerId, ValidationError,
};
use crate::public_view::{PublicCardRefs, PublicPendingChoice, PublicPendingChoicePresentation};
use crate::rules::{EffectAmount, EffectFormula, FormationEffect, ImmediateEffect, OfficialRules};

mod commands;
pub use commands::{Candidate, Decision, decision_for};

pub fn choose_command(state: &GameState, player: &PlayerId) -> Result<Command, String> {
    let decision = commands::decision_for_policy(state, player, false)?;
    let card_def = |card| {
        let definition = state.card_def(card).expect("候選命令使用的牌面必須存在");
        (definition.element, definition.level.value() as i32)
    };
    let mut candidates = decision
        .candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| (score(&decision, candidate, card_def), index, candidate))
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

// 評分只讀玩家投影、可選命令及靜態牌面資料。
pub fn score(
    decision: &Decision,
    candidate: &Candidate,
    card_def: impl Fn(CardInstanceId) -> (Element, i32),
) -> i32 {
    let points = |cards: &[CardInstanceId]| cards.iter().map(|&card| card_def(card).1).sum::<i32>();
    match &candidate.command {
        Command::PerformFormation { player, cards, .. } => {
            let view = &decision.view;
            let previous = view
                .turn_order
                .iter()
                .position(|seat| seat == player)
                .map(|index| {
                    &view.turn_order[(index + view.turn_order.len() - 1) % view.turn_order.len()]
                });
            let own_team = &view
                .players
                .iter()
                .find(|seat| &seat.id == player)
                .unwrap()
                .team;
            let own_hp = view
                .hp
                .iter()
                .find(|team| &team.team == own_team)
                .unwrap()
                .hp;
            let opposing_hp = view
                .hp
                .iter()
                .find(|team| &team.team != own_team)
                .unwrap()
                .hp;
            let own_shield = view
                .shields
                .iter()
                .find(|shield| &shield.player == player)
                .map_or(0, |shield| shield.value);
            let opposing_shield = view
                .shields
                .iter()
                .find(|shield| Some(&shield.player) == previous)
                .map_or(0, |shield| shield.value);
            let opposing_hand = view
                .hands
                .iter()
                .find(|hand| Some(&hand.player) == previous)
                .map_or(0, |hand| match &hand.cards {
                    PublicCardRefs::Known(cards) => cards.len(),
                    PublicCardRefs::Hidden { count } => *count,
                    PublicCardRefs::PartiallyKnown { cards } => cards.len(),
                }) as i32;
            let level_sum = points(cards);
            let value = match candidate.effect {
                Some(ImmediateEffect::Attack { points, .. }) => {
                    let attack = match points {
                        EffectAmount::Fixed { value } => value as i32,
                        EffectAmount::Formula { formula } => match formula {
                            EffectFormula::LevelPlus { amount } => level_sum + amount as i32,
                            EffectFormula::LevelSumTimes { multiplier } => {
                                level_sum * multiplier as i32
                            }
                            EffectFormula::TargetHandCountTimes { multiplier } => {
                                opposing_hand * multiplier as i32
                            }
                            EffectFormula::ElementProductTimes {
                                element,
                                multiplier,
                            } => {
                                cards
                                    .iter()
                                    .map(|&card| card_def(card))
                                    .filter(|(printed, _)| *printed == element)
                                    .map(|(_, level)| level)
                                    .product::<i32>()
                                    * multiplier as i32
                            }
                        },
                    };
                    3 * (attack - opposing_shield).max(0) + attack.min(opposing_shield)
                }
                Some(ImmediateEffect::ResolveFormationEffect { effect }) => match effect {
                    FormationEffect::DamagePreviousTeamByLevelSumTimes { multiplier } => {
                        3 * level_sum * multiplier as i32
                    }
                    FormationEffect::HalvePreviousTeamHp => 3 * opposing_hp / 2,
                    FormationEffect::DamageNextTeamAndTakeHighestLevelHandCard { damage } => {
                        3 * damage as i32
                    }
                    FormationEffect::CreateShield => (4 * level_sum - own_shield).max(0),
                    FormationEffect::RecoverHp => level_sum,
                    FormationEffect::SwapTeamHp => 3 * (opposing_hp - own_hp),
                    FormationEffect::CoverCounter => 8,
                    _ => 0,
                },
                _ => 0,
            };
            value - 2 * cards.len() as i32
        }
        Command::AnswerChoice {
            answer: ChoiceAnswer::Cards { cards },
            ..
        } => match &decision.view.pending_choice {
            Some(PublicPendingChoice::Visible {
                reason: PublicPendingChoicePresentation::TurnDrawDiscard,
                ..
            }) => -points(cards),
            _ => points(cards),
        },
        _ => 0,
    }
}
