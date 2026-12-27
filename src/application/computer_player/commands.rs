use crate::domain::{
    CardDef, CardInstanceId, ChainPouchDecision, ChoiceAnswer, Command, GameState,
    PendingChoiceKind, PlayerId, SecretStrategy, SecretStrategyDecision,
    SecretStrategyEnvironmentOperation, SecretStrategyStarOperation, TargetDecl,
};
use crate::public_view::{
    PublicCardRefs, PublicGameState, PublicPendingChoice, PublicPendingChoicePresentation, Viewer,
    state_for,
};
use crate::rules::{
    ActionInputRequirement, ImmediateEffect, MainPhaseCommandRole, OfficialRules, PlayableAction,
    RuleConsequence, SecretStrategyOption, SpiritSkillEffect, TrustedRandomness,
};
use std::fmt::Debug;

type Check<T> = Result<T, String>;

fn check<T>(result: Result<T, impl Debug>) -> Check<T> {
    result.map_err(|error| format!("{error:?}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub command: Command,
    pub(super) consequences: Vec<RuleConsequence>,
    pub(super) role: Option<MainPhaseCommandRole>,
    pub random_hand_count: Option<usize>,
}

impl Candidate {
    pub(super) fn is_cloud_step(&self, state: &GameState) -> bool {
        state.rule_version == crate::domain::RuleVersion::Test
            && matches!(&self.command, Command::ActivateProfessionAbility { ability_id, .. }
                if ability_id == "jianghu:azure-cloud-step")
    }

    fn new(command: Command, detail: &[RuleConsequence]) -> Self {
        let random_hand_count = detail.iter().find_map(|consequence| match consequence {
            RuleConsequence::TrustedRandomness {
                operation: TrustedRandomness::SelectHiddenHandCards { count },
                ..
            } => Some(*count),
            RuleConsequence::ImmediateEffect {
                effect:
                    ImmediateEffect::UseSpiritSkill {
                        effect: SpiritSkillEffect::InspectRandomNextPlayerHandCards { count },
                    },
                ..
            } => Some(*count),
            _ => None,
        });
        Self {
            command,
            consequences: detail.to_vec(),
            role: None,
            random_hand_count,
        }
    }

    pub fn with_random_hand(&self, random_cards: Vec<CardInstanceId>) -> Option<Command> {
        self.random_hand_count?;
        Some(match self.command.clone() {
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
                random_cards,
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
                random_cards,
            },
            _ => return None,
        })
    }

    pub fn needs_random_hand(&self) -> bool {
        self.random_hand_count.is_some()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Decision {
    pub(super) player: PlayerId,
    pub view: PublicGameState,
    pub candidates: Vec<Candidate>,
}

pub fn decision_for(state: &GameState, player: &PlayerId) -> Check<Decision> {
    decision_for_policy(state, player, true)
}

pub(super) fn decision_for_policy(
    state: &GameState,
    player: &PlayerId,
    exhaustive: bool,
) -> Check<Decision> {
    require_candidates(decide(state, player, exhaustive, false)?)
}

pub(super) fn decision_for_continuation(state: &GameState, player: &PlayerId) -> Check<Decision> {
    decide(state, player, false, false)
}

pub(super) fn decision_for_rollout(state: &GameState, player: &PlayerId) -> Check<Decision> {
    let reduced = decide(state, player, false, true);
    if state.pending_choice.is_none()
        && !reduced.as_ref().is_ok_and(|decision| {
            decision
                .candidates
                .iter()
                .any(|candidate| candidate.role == Some(MainPhaseCommandRole::Action))
        })
    {
        return decision_for_policy(state, player, false);
    }
    reduced.and_then(require_candidates)
}

fn require_candidates(decision: Decision) -> Check<Decision> {
    if decision.candidates.is_empty() {
        return Err("可決策的局面沒有完整命令".into());
    }
    Ok(decision)
}

fn decide(
    state: &GameState,
    player: &PlayerId,
    exhaustive: bool,
    rollout: bool,
) -> Check<Decision> {
    let mut view = state_for(state, Viewer::Player(player.clone()));
    let candidates = if let Some(waiting) = &mut view.pending_choice {
        let PublicPendingChoice::Visible {
            choice_id,
            reason,
            choice,
            ..
        } = waiting
        else {
            return Err("待選擇屬於其他玩家".into());
        };
        // 搜尋效果允許看候選牌，但策略不需要未來的抽牌順序。
        match choice {
            PendingChoiceKind::Card { cards, .. } => cards.sort_unstable(),
            PendingChoiceKind::Chain { deck_cards, .. } => deck_cards.sort_unstable(),
            PendingChoiceKind::SheepStealing {
                deck_cards,
                discard_cards,
                ..
            } => {
                deck_cards.sort_unstable();
                discard_cards.sort_unstable();
            }
            _ => {}
        }
        let chain_options = OfficialRules::new().pending_chain_strategy_options(state, player);
        choice_answers(
            choice,
            *reason == PublicPendingChoicePresentation::Chaos,
            chain_options,
            |card| state.card_def(card).expect("公開選擇候選必須有牌面資料"),
            state.discard_for(player).map_or(0, <[_]>::len)
                + usize::from(state.pouch_for(player).is_some()),
            exhaustive,
        )
        .into_iter()
        .map(|answer| {
            Candidate::new(
                Command::AnswerChoice {
                    player: player.clone(),
                    choice_id: *choice_id,
                    answer,
                },
                &[],
            )
        })
        .collect()
    } else if view
        .initial_pouch_selection
        .as_ref()
        .is_some_and(|pending| pending.remaining_players.contains(player))
    {
        let cards = view
            .player_decks
            .iter()
            .find_map(|deck| match &deck.cards {
                PublicCardRefs::Known(cards) if &deck.player == player => Some(cards),
                _ => None,
            })
            .ok_or("決策玩家看不到準備階段的個人牌堆")?;
        cards
            .iter()
            .map(|&card| {
                Candidate::new(
                    Command::ChooseInitialPouch {
                        player: player.clone(),
                        card,
                    },
                    &[],
                )
            })
            .collect()
    } else {
        let mut cards = view
            .hands
            .iter()
            .find_map(|hand| match &hand.cards {
                PublicCardRefs::Known(cards) if &hand.player == player => Some(cards.clone()),
                _ => None,
            })
            .ok_or("決策玩家看不到自己的手牌")?;
        cards.sort_unstable();
        let mut candidates = Vec::new();
        let mut selections = card_selections(&cards, 0, cards.len(), false);
        if rollout {
            prioritize_rollout_selections(state, player, &mut selections);
        }
        for offers in check(OfficialRules::new().playable_action_sets(state, player, &selections))?
        {
            for offer in offers {
                for candidate in complete_offer(offer, player) {
                    if !candidates
                        .iter()
                        .any(|known: &Candidate| known.command == candidate.command)
                    {
                        candidates.push(candidate);
                    }
                }
            }
        }
        candidates
    };
    Ok(Decision {
        player: player.clone(),
        view,
        candidates,
    })
}

fn prioritize_rollout_selections(
    state: &GameState,
    player: &PlayerId,
    selections: &mut Vec<Vec<CardInstanceId>>,
) {
    // 每種張數都保留代表組合，先考慮有同五行、同級或相生潛力的選牌。
    let worth = |cards: &[CardInstanceId]| {
        let defs = cards
            .iter()
            .filter_map(|&card| state.card_def(card))
            .collect::<Vec<_>>();
        let mut score = 0;
        for (index, left) in defs.iter().enumerate() {
            score += left.level.value();
            for right in &defs[index + 1..] {
                score += 6 * u32::from(left.element == right.element)
                    + 3 * u32::from(left.level == right.level);
                use crate::domain::Element::*;
                score += u32::from(matches!(
                    (left.element, right.element),
                    (Wood, Fire)
                        | (Fire, Earth)
                        | (Earth, Metal)
                        | (Metal, Water)
                        | (Water, Wood)
                        | (Fire, Wood)
                        | (Earth, Fire)
                        | (Metal, Earth)
                        | (Water, Metal)
                        | (Wood, Water)
                ));
            }
        }
        score
    };
    selections.sort_by_cached_key(|cards| (cards.len(), std::cmp::Reverse(worth(cards))));
    // 對方有雙精靈時另留一組三張同級牌，避免高點數的普通攻擊擠掉碎靈的反擊機會。
    let mut keep_shattering = state.spirits.len() >= 2
        && state
            .players
            .iter()
            .find(|seat| &seat.id == player)
            .is_some_and(|actor| {
                state
                    .players
                    .iter()
                    .filter(|seat| seat.team != actor.team && state.spirit_for(&seat.id).is_some())
                    .nth(1)
                    .is_some()
            });
    let mut previous = None;
    let mut count = 0;
    selections.retain(|cards| {
        if previous != Some(cards.len()) {
            previous = Some(cards.len());
            count = 0;
        }
        count += 1;
        if keep_shattering
            && cards.len() == 3
            && let Some(level) = state.card_level_for(player, cards[0])
            && cards[1..]
                .iter()
                .all(|&c| state.card_level_for(player, c) == Some(level))
        {
            keep_shattering = false;
            return true;
        }
        cards.len() <= 1 || count <= 1 + usize::from(cards.len() == 2)
    });
}

fn complete_offer(offer: PlayableAction, player: &PlayerId) -> Vec<Candidate> {
    let role = offer.command_role();
    let new = |command, detail: &[RuleConsequence]| {
        let mut candidate = Candidate::new(command, detail);
        candidate.role = Some(role);
        candidate
    };
    match offer {
        PlayableAction::PerformFormation(formation) => {
            let mut declared_targets = formation.declared_targets;
            if let Some(substitution) = formation.star_substitution {
                declared_targets.insert(0, TargetDecl::Card(substitution.card));
            }
            vec![new(
                Command::PerformFormation {
                    player: player.clone(),
                    formation_id: formation.formation_id,
                    cards: formation.cards,
                    declared_targets,
                },
                &formation.detail.consequences,
            )]
        }
        PlayableAction::ChangeProfession(change) => vec![new(
            Command::ChangeProfession {
                player: player.clone(),
                profession: change.profession_id,
                cards: change.cards,
            },
            &change.detail.consequences,
        )],
        PlayableAction::ActivateProfessionAbility(ability) => {
            let complete = |declared_element, declared_level| {
                new(
                    Command::ActivateProfessionAbility {
                        player: player.clone(),
                        ability_id: ability.ability_id.clone(),
                        cards: ability.cards.clone(),
                        target_card: ability.target_card,
                        declared_element,
                        declared_level,
                    },
                    &ability.detail.consequences,
                )
            };
            match ability.input_requirement {
                Some(ActionInputRequirement::VirtualFormationCard { elements, levels }) => elements
                    .iter()
                    .flat_map(|&element| {
                        levels
                            .iter()
                            .map(move |&level| complete(Some(element), Some(level)))
                    })
                    .collect(),
                None => vec![complete(ability.declared_element, ability.declared_level)],
            }
        }
        PlayableAction::UseSpiritSkill(skill) => vec![new(
            Command::UseSpiritSkill {
                player: player.clone(),
                skill: skill.skill,
                selected_card: skill.selected_card,
                declared_level: skill.declared_level,
            },
            &skill.detail.consequences,
        )],
        PlayableAction::TriggerSecretStrategy(option) => strategy_decisions(&option)
            .into_iter()
            .map(|decision| {
                new(
                    Command::TriggerSecretStrategy {
                        player: player.clone(),
                        decision,
                    },
                    &option.detail().consequences,
                )
            })
            .collect(),
        PlayableAction::RetrievePreviousTurnDiscard(retrieval) => vec![new(
            Command::RetrievePreviousTurnDiscard {
                player: player.clone(),
            },
            &retrieval.detail.consequences,
        )],
        PlayableAction::Pass { reason } => vec![new(
            Command::PassAction {
                player: player.clone(),
                reason,
            },
            &[],
        )],
    }
}

fn strategy_decisions(option: &SecretStrategyOption) -> Vec<SecretStrategyDecision> {
    use SecretStrategyDecision as Decision;
    let source_card = option.source_card();
    match option {
        SecretStrategyOption::NoInput { strategy, .. } => vec![Decision::NoInput {
            source_card,
            strategy: *strategy,
        }],
        SecretStrategyOption::TargetPlayer { target_players, .. } => target_players
            .iter()
            .map(|target_player| Decision::TargetPlayer {
                source_card,
                target_player: target_player.clone(),
            })
            .collect(),
        SecretStrategyOption::Star {
            gain_stars,
            break_stars,
            ..
        } => gain_stars
            .iter()
            .map(|&star| SecretStrategyStarOperation::Gain { star })
            .chain(
                break_stars
                    .iter()
                    .map(|&star| SecretStrategyStarOperation::Break { star }),
            )
            .map(|operation| Decision::Star {
                source_card,
                operation,
            })
            .collect(),
        SecretStrategyOption::Environment { hand_cards, .. } => {
            std::iter::once(SecretStrategyEnvironmentOperation::Clear)
                .chain(
                    hand_cards.iter().map(|&card| {
                        SecretStrategyEnvironmentOperation::TransferByDiscard { card }
                    }),
                )
                .map(|operation| Decision::Environment {
                    source_card,
                    operation,
                })
                .collect()
        }
        SecretStrategyOption::SheepStealing { .. } => vec![Decision::SheepStealing { source_card }],
    }
}

fn choice_answers<'a>(
    choice: &PendingChoiceKind,
    ordered: bool,
    chain_options: Vec<SecretStrategyOption>,
    card_def: impl Fn(CardInstanceId) -> &'a CardDef,
    chain_discard_supply: usize,
    exhaustive: bool,
) -> Vec<ChoiceAnswer> {
    let (mut answers, can_decline) = match choice {
        PendingChoiceKind::Card {
            cards,
            minimum,
            maximum,
            can_decline,
        } => (
            card_selections(cards, *minimum, *maximum, ordered)
                .into_iter()
                .map(|cards| ChoiceAnswer::Cards { cards })
                .collect(),
            *can_decline,
        ),
        PendingChoiceKind::Player {
            players,
            can_decline,
        } => (
            players
                .iter()
                .cloned()
                .map(|player| ChoiceAnswer::Player { player })
                .collect(),
            *can_decline,
        ),
        PendingChoiceKind::Formation {
            formations,
            can_decline,
        } => (
            formations
                .iter()
                .cloned()
                .map(|formation_id| ChoiceAnswer::Formation { formation_id })
                .collect(),
            *can_decline,
        ),
        PendingChoiceKind::Environment {
            environments,
            can_decline,
        } => (
            environments
                .iter()
                .copied()
                .map(|environment| ChoiceAnswer::Environment { environment })
                .collect(),
            *can_decline,
        ),
        PendingChoiceKind::Chain {
            pouch_owners,
            deck_cards,
        } => {
            let mut answers = Vec::new();
            for owner in pouch_owners {
                let mut paired_strategies = Vec::new();
                for &pouch_card in deck_cards {
                    answers.push(ChoiceAnswer::Chain {
                        decision: ChainPouchDecision::PlaceOnly {
                            pouch_owner: owner.clone(),
                            pouch_card,
                        },
                    });
                    let pouch = card_def(pouch_card);
                    for option in &chain_options {
                        let trigger = card_def(option.source_card());
                        if pouch.element == trigger.element || pouch.level == trigger.level {
                            continue;
                        }
                        if option.strategy() == SecretStrategy::SheepStealing
                            && deck_cards.len() + chain_discard_supply < 4
                        {
                            continue;
                        }
                        // 線上保留每種秘計的來源與輸入，只省略同一秘計的重複放置組合。
                        let key = (option.source_card(), option.strategy());
                        if !exhaustive {
                            if paired_strategies.contains(&key) {
                                continue;
                            }
                            paired_strategies.push(key);
                        }
                        answers.extend(strategy_decisions(option).into_iter().map(|decision| {
                            ChoiceAnswer::Chain {
                                decision: ChainPouchDecision::PlaceAndTrigger {
                                    pouch_owner: owner.clone(),
                                    pouch_card,
                                    decision,
                                },
                            }
                        }));
                    }
                }
            }
            (answers, false)
        }
        PendingChoiceKind::SheepStealing {
            source_card,
            deck_cards,
            discard_cards,
            ..
        } => {
            let mut deck = deck_cards
                .iter()
                .copied()
                .filter(|card| card != source_card)
                .collect::<Vec<_>>();
            if !exhaustive {
                if deck.len() < 2 {
                    return Vec::new();
                }
                let level = |card| card_def(card).level.value();
                deck.sort_by_key(|&card| level(card));
                let mut taken = deck[..2].to_vec();
                taken.sort_unstable();
                let mut discard = discard_cards
                    .iter()
                    .chain(&taken)
                    .copied()
                    .collect::<Vec<_>>();
                discard.sort_by_key(|&card| std::cmp::Reverse(level(card)));
                let mut returned = discard[..2].to_vec();
                returned.sort_unstable();
                return vec![ChoiceAnswer::SheepStealing {
                    deck_cards: taken,
                    discard_cards: returned,
                }];
            }
            let mut answers = Vec::new();
            for taken in card_selections(&deck, 2, 2, false) {
                let mut discard = discard_cards.clone();
                discard.extend(&taken);
                for returned in card_selections(&discard, 2, 2, false) {
                    answers.push(ChoiceAnswer::SheepStealing {
                        deck_cards: taken.clone(),
                        discard_cards: returned,
                    });
                }
            }
            (answers, false)
        }
    };
    if can_decline {
        answers.push(ChoiceAnswer::Decline);
    }
    answers
}

// Chaos 送回牌堆頂時順序會改變後續抽牌，因此兩種順序各是一個命令。
pub(super) fn card_selections(
    cards: &[CardInstanceId],
    minimum: usize,
    maximum: usize,
    ordered: bool,
) -> Vec<Vec<CardInstanceId>> {
    fn add_cards(
        remaining: &[CardInstanceId],
        minimum: usize,
        maximum: usize,
        ordered: bool,
        selected: &mut Vec<CardInstanceId>,
        selections: &mut Vec<Vec<CardInstanceId>>,
    ) {
        if selected.len() >= minimum {
            selections.push(selected.clone());
        }
        if selected.len() == maximum {
            return;
        }
        for (index, card) in remaining.iter().copied().enumerate() {
            if selected.contains(&card) {
                continue;
            }
            selected.push(card);
            let next = if ordered {
                remaining
            } else {
                &remaining[index + 1..]
            };
            add_cards(next, minimum, maximum, ordered, selected, selections);
            selected.pop();
        }
    }

    let mut selections = Vec::new();
    add_cards(
        cards,
        minimum,
        maximum,
        ordered,
        &mut Vec::new(),
        &mut selections,
    );
    selections
}

#[cfg(test)]
#[test]
fn rollout_keeps_a_low_level_shattering_answer_to_two_enemy_spirits() {
    use crate::domain::{
        Element::*, FIVE_DIRECTIONS_LEGEND_MODULE_ID, GameSetup, HERO_SCHOOLS_MODULE_ID, Phase,
        PlayerSpirit, RuleModuleId, SPIRIT_MODULE_ID, STAR_MODULE_ID, SpiritKind, TeamId,
    };

    let [p1, p2, p3, p4] = ["p1", "p2", "p3", "p4"].map(PlayerId::new);
    let seats = GameSetup::team_mode(
        TeamId::new("a"),
        vec![p1.clone(), p3],
        TeamId::new("b"),
        vec![p2.clone(), p4.clone()],
        100,
    );
    let setup = OfficialRules::new()
        .configure_game(
            seats.players,
            seats.turn_order,
            [
                STAR_MODULE_ID,
                FIVE_DIRECTIONS_LEGEND_MODULE_ID,
                HERO_SCHOOLS_MODULE_ID,
                SPIRIT_MODULE_ID,
            ]
            .map(RuleModuleId::new)
            .to_vec(),
        )
        .unwrap();
    let mut state = GameState::from_setup(&setup);
    state.phase = Phase::ActiveEffects;
    // 三張金牌的選牌分數高於三張一級牌，但只有後者能碎靈。
    let cards =
        [(Metal, 1), (Wood, 1), (Fire, 1), (Metal, 4), (Metal, 5)].map(|(element, level)| {
            state
                .card_instances
                .iter()
                .find(|card| {
                    let def = state.card_def(card.instance).unwrap();
                    def.element == element && def.level.value() == level
                })
                .unwrap()
                .instance
        });
    *state.hand_mut(&p1).unwrap() = cards.to_vec();
    state.spirits = [p2, p4]
        .map(|player| PlayerSpirit {
            player,
            spirit: SpiritKind::Wood,
            power: 6,
        })
        .to_vec();
    state.hp[1].hp = 40;
    let decision = decision_for_rollout(&state, &p1).unwrap();
    let shatter = decision
        .candidates
        .iter()
        .find(|candidate| {
            matches!(&candidate.command, Command::PerformFormation { formation_id, .. }
            if formation_id == "void-spirit-shattering")
        })
        .unwrap();
    let score = super::score(&decision, shatter, |card| {
        let def = state.card_def(card).unwrap();
        (def.element, def.level.value() as i32)
    });
    assert!(score > super::scoring::WIN_VALUE / 2);
}
