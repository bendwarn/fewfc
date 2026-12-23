use super::{
    Candidate, ComputerDecision, Decision, commands,
    knowledge::HandKnowledge,
    rollout,
    scoring::{Scoring, position_scorer},
    tree,
};
use crate::application::apply_event;
use crate::domain::{
    CardInstanceId, Command, Element, GameError, GameEvent, GameOutcome, GameState, GameStatus,
    Phase, PlayerId, SecretStrategyDecision, SpiritSkill, ValidationError,
};
use crate::public_view::PublicCardRefs;
use crate::rules::{
    ImmediateEffect, MainPhaseCommandRole, OfficialRules, ProfessionAbilityEffect, RuleConsequence,
};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

const EFFECT_DEPTH: usize = 2;
const ROOT_BRANCHES_PER_KIND: usize = 2;
const CHILD_BRANCHES_PER_KIND: usize = 1;
const TERMINAL_VALUE: i32 = 100_000;
const ROOT_ACTIONS: usize = 3;

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum EffectKind<'a> {
    ProfessionAbility(&'a str),
    SpiritSkill,
    SecretStrategy,
    DiscardRetrieval,
}

pub(super) struct Plan {
    pub estimate: i32,
    pub commands: Vec<Command>,
    pub draw: Option<rollout::DrawForecast>,
    pub complete: bool,
}

pub(super) fn is_fire_preparation(command: &Command) -> bool {
    matches!(
        command,
        Command::UseSpiritSkill {
            skill: SpiritSkill::Glimmer | SpiritSkill::Splendor,
            ..
        }
    )
}

pub(super) fn choose(
    state: &GameState,
    player: &PlayerId,
    memories: &[HandKnowledge],
) -> Result<ComputerDecision, String> {
    let seat = state
        .turn_order
        .iter()
        .position(|seat| seat == player)
        .ok_or("電腦席位不在座次中")?;
    let knowledge = &memories[seat];
    let decision = commands::decision_for_policy(state, player, false)?;
    let depth = if state.phase == Phase::ActiveEffects || decision.view.pending_choice.is_some() {
        EFFECT_DEPTH
    } else {
        0
    };
    let rules = OfficialRules::new();
    let plans = plans(
        &rules,
        state,
        &decision,
        knowledge,
        depth,
        ROOT_ACTIONS,
        true,
    )?;
    let (index, analysis) = if depth > 0 && decision.view.pending_choice.is_none() {
        let analysis = tree::choose(&rules, state, &decision, memories, &plans);
        let index = analysis
            .as_ref()
            .map(|result| result.plan)
            .unwrap_or_else(|| {
                let best =
                    rollout::choose(&rules, state, &decision, knowledge, &plans).unwrap_or(0);
                if !matches!(
                    plans.get(best).and_then(|p| p.commands.first()),
                    Some(Command::ChangeProfession { .. })
                ) {
                    return best;
                }
                let scoring = position_scorer(state, &decision, knowledge, true);
                let position = scoring.position_value();
                choose_profession(
                    &decision,
                    best,
                    &scoring,
                    plans.iter().enumerate().filter_map(|(i, plan)| {
                        Some((i, plan.commands.first()?, plan.estimate - position))
                    }),
                )
            });
        (index, analysis)
    } else {
        (0, None)
    };
    let command = plans
        .get(index)
        .and_then(|plan| plan.commands.first())
        .ok_or("電腦找不到可提交的命令")?;
    let main_actions = decision
        .candidates
        .iter()
        .filter(|candidate| {
            candidate.role == Some(MainPhaseCommandRole::Action)
                && !matches!(candidate.command, Command::PassAction { .. })
        })
        .count();
    let candidate = decision
        .candidates
        .into_iter()
        .find(|candidate| &candidate.command == command)
        .ok_or("電腦選招未對應目前可用的命令")?;
    Ok(ComputerDecision {
        candidate,
        main_actions,
        rollouts: analysis.as_ref().map_or(0, |result| result.rollouts),
        simulated_gain: analysis.as_ref().map_or(0, |result| result.gain),
        avoidable_loss_worlds: analysis
            .as_ref()
            .map_or(0, |result| result.avoidable_loss_worlds),
        tactical_trace: analysis.map(|result| result.tactical_trace),
    })
}

// 先決定是否值得花主行動轉職，再依各職業最佳合法付牌的正收益抽選。
pub(super) fn choose_profession<'a>(
    decision: &Decision,
    best: usize,
    scoring: &Scoring<'_, impl Fn(CardInstanceId) -> (Element, i32)>,
    options: impl Iterator<Item = (usize, &'a Command, i32)>,
) -> usize {
    let weights = scoring.tactical_weights();
    if weights.urgency > 0 || weights.next_poison_tick_lethal {
        return best;
    }
    let mut routes = Vec::new();
    let mut counter = None;
    for (index, command, score) in options {
        if score <= 0 || !matches!(command, Command::ChangeProfession { .. }) {
            continue;
        }
        if scoring.targeted_change(command) {
            counter = counter.max(Some((score, index == best, index)));
        }
        routes.push((index, score as u64));
    }
    if routes.len() < 2 || !routes.iter().any(|&(index, _)| index == best) {
        return best;
    }
    if let Some((_, _, index)) = counter {
        return index;
    }
    // 同一席位同一回合可重算，開局隨自己的發牌變化。絕不讀取牌堆順序或別人的手牌。
    let mut rng = rollout::SimulationRng(rollout::public_seed(decision));
    if let Some(PublicCardRefs::Known(hand)) = decision
        .view
        .hands
        .iter()
        .find(|hand| hand.player == decision.player)
        .map(|h| &h.cards)
    {
        let mut cards = hand.clone();
        cards.sort_unstable();
        for card in cards {
            rng.0 = rng.next_u64() ^ card.as_u64();
        }
    }
    weighted_index(&routes, rng.next_u64()).unwrap_or(best)
}

fn weighted_index(routes: &[(usize, u64)], draw: u64) -> Option<usize> {
    let total = routes.iter().map(|&(_, score)| score).sum::<u64>();
    let mut ticket = draw.checked_rem(total)?;
    for &(index, weight) in routes {
        if ticket < weight {
            return Some(index);
        }
        ticket -= weight;
    }
    None
}

pub(super) fn quick_command(
    rules: &OfficialRules,
    state: &GameState,
    player: &PlayerId,
    knowledge: &HandKnowledge,
) -> Option<Command> {
    let decision = commands::decision_for_policy(state, player, false).ok()?;
    plans(rules, state, &decision, knowledge, 0, 1, false)
        .ok()?
        .into_iter()
        .next()?
        .commands
        .into_iter()
        .next()
}

fn plans(
    rules: &OfficialRules,
    state: &GameState,
    decision: &Decision,
    knowledge: &HandKnowledge,
    depth: usize,
    main_limit: usize,
    tactical: bool,
) -> Result<Vec<Plan>, String> {
    if decision.candidates.is_empty() {
        return Ok(Vec::new());
    }
    let scoring = position_scorer(state, decision, knowledge, tactical);
    let position = scoring.position_value();
    let strategy = (depth == EFFECT_DEPTH)
        .then(|| scoring.strategy(rules, state, rollout::public_seed(decision)))
        .flatten();
    let mut candidates = decision
        .candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            if depth > 0
                && is_fire_preparation(&candidate.command)
                && let Some(events) = validate(rules, state, candidate)?
                && let Some(projected) = project_effect(state, candidate, &events)
            {
                // 每個改牌選項先查看能接的主行動，再決定哪些值得深入搜尋。
                let next = commands::decision_for_continuation(&projected, &decision.player)?;
                let next_plan = plans(rules, &projected, &next, knowledge, 0, 1, tactical)?;
                if let Some(plan) = next_plan.first() {
                    return Ok((plan.estimate - position, index, candidate, None));
                }
            }
            if state.rule_version == crate::domain::RuleVersion::Test
                && effect_kind(candidate) == Some(EffectKind::ProfessionAbility("illusion"))
            {
                // 幻術必須接五行擊術。虛擬牌本身沒有立即收益，先比較宣告的五行與點數。
                return Ok((scoring.candidate(candidate), index, candidate, None));
            }
            let projection = strategy
                .as_ref()
                .and_then(|strategy| strategy.evaluate(candidate));
            if candidate.is_cloud_step(state)
                && let Some(total) = projection
            {
                return Ok((total, index, candidate, projection));
            }
            let estimate = if candidate.role == Some(MainPhaseCommandRole::ActiveEffect) {
                // 立即結果與專屬效果的後續潛力都能爭取一次接招搜尋。
                projection.map_or_else(
                    || scoring.candidate(candidate),
                    |score| score.max(scoring.candidate(candidate)),
                )
            } else {
                projection.unwrap_or_else(|| scoring.candidate(candidate))
            };
            Ok((estimate, index, candidate, projection))
        })
        .collect::<Result<Vec<_>, String>>()?;
    candidates.sort_unstable_by_key(|(score, index, _, _)| Reverse((*score, *index)));
    let mut selection = Vec::new();
    let mut professions = HashSet::new();
    let mut ordinary = 0;
    for &(score, _, candidate, _) in &candidates {
        if candidate.role == Some(MainPhaseCommandRole::ActiveEffect) {
            continue;
        }
        // 同一職業只保留付牌後局面最好的合法組合。轉職不得占掉直接出牌的名額。
        let change = match &candidate.command {
            Command::ChangeProfession { profession, .. } if depth == EFFECT_DEPTH => {
                if professions.contains(profession) {
                    continue;
                }
                Some(profession)
            }
            _ if ordinary == main_limit => continue,
            _ => None,
        };
        if validate(rules, state, candidate)?.is_some() {
            if let Some(id) = change {
                professions.insert(id);
            } else {
                ordinary += 1;
            }
            selection.push(Plan {
                estimate: position + score,
                commands: vec![candidate.command.clone()],
                draw: rollout::DrawForecast::new(state, &scoring, decision, candidate),
                complete: candidate.role == Some(MainPhaseCommandRole::Action)
                    && !candidate.needs_random_hand(),
            });
            if depth != EFFECT_DEPTH && selection.len() == main_limit {
                break;
            }
        }
    }
    if depth == 0 {
        return Ok(selection);
    }

    // 職業發動能力各自保留選牌預算，再用接續行動的估值選出各能力的代表方案。
    let mut expanded = HashMap::<_, usize>::new();
    let mut profession_plans = HashMap::<_, usize>::new();
    let limit = if depth == EFFECT_DEPTH {
        ROOT_BRANCHES_PER_KIND
    } else {
        CHILD_BRANCHES_PER_KIND
    };
    for (estimate, _, candidate, projected_score) in candidates {
        let Some(kind) = effect_kind(candidate) else {
            continue;
        };
        let visits = expanded.entry(kind).or_default();
        if *visits >= limit {
            continue;
        }
        let Some(events) = validate(rules, state, candidate)? else {
            continue;
        };
        if matches!(
            candidate.command,
            Command::UseSpiritSkill {
                skill: SpiritSkill::Fragrance | SpiritSkill::Bloom,
                ..
            }
        ) && events.iter().any(|event| {
            matches!(event, GameEvent::HpChanged { change } if change.effective_delta() == 0)
        }) && !events.iter().any(|event| {
            matches!(event, GameEvent::AutomaticBloomsResolved { .. } | GameEvent::GameEnded { .. })
        }) {
            continue;
        }
        *visits += 1;
        let projected = project_effect(state, candidate, &events);
        let mut plan = if let Some(projected) = projected {
            match &projected.status {
                GameStatus::Finished { conclusion } => Plan {
                    estimate: match &conclusion.outcome {
                        GameOutcome::Winner(team) if scoring.ally_team(team) => TERMINAL_VALUE,
                        GameOutcome::Winner(_) => -TERMINAL_VALUE,
                        GameOutcome::Draw => 0,
                    },
                    commands: Vec::new(),
                    draw: None,
                    complete: true,
                },
                _ => {
                    // 假設效果造成無接招的分支時，讓其他合法方案繼續參與比較。
                    let next = commands::decision_for_continuation(&projected, &decision.player)?;
                    let mut updated = knowledge.clone();
                    updated.observe(&decision.player, &events);
                    let Some(mut plan) =
                        plans(rules, &projected, &next, &updated, depth - 1, 1, tactical)?
                            .into_iter()
                            .next()
                    else {
                        continue;
                    };
                    if kind == EffectKind::ProfessionAbility(crate::rules::dual::BACKLIGHT)
                        && !plan.commands.iter().any(|command| {
                            use crate::rules::dual::{HALBERD, SPECIAL_HALBERD};
                            matches!(command, Command::PerformFormation { formation_id, .. }
                                if matches!(formation_id.as_str(), HALBERD | SPECIAL_HALBERD))
                        })
                    {
                        continue;
                    }
                    // 接續的單一主行動已確定時，只有符合抽牌條件才保留舞陽訣方案。
                    if kind
                        == EffectKind::ProfessionAbility(crate::rules::jianghu::DANCING_YANG_ART)
                        && plan.complete
                        && let [command] = plan.commands.as_slice()
                        && !matches!(
                            command,
                            Command::PerformFormation { formation_id, cards, .. }
                                | Command::PerformFormationWithTrustedRandomness { formation_id, cards, .. }
                                if crate::rules::jianghu::dancing_yang_adds_draw(
                                    &projected, &decision.player, formation_id, cards,
                                )
                        )
                    {
                        continue;
                    }
                    plan.estimate += scoring.damage_progress().score(&projected);
                    plan
                }
            }
        } else {
            let immediate =
                projected_score.unwrap_or_else(|| scoring.opaque_effect_value(candidate, estimate));
            Plan {
                // 青雲步的抽樣已包含接續行動，不能再加一次原手牌的最佳出牌。
                estimate: if (projected_score.is_some() && !candidate.is_cloud_step(state))
                    || matches!(
                        candidate.command,
                        Command::UseSpiritSkill {
                            skill: SpiritSkill::EvilGaze,
                            ..
                        }
                    ) {
                    selection.first().map_or(position, |plan| plan.estimate)
                } else {
                    position
                } + immediate,
                commands: Vec::new(),
                draw: None,
                complete: false,
            }
        };
        plan.estimate -= 1;
        plan.commands.insert(0, candidate.command.clone());
        if let EffectKind::ProfessionAbility(ability) = kind {
            if let Some(&index) = profession_plans.get(ability) {
                if plan.estimate > selection[index].estimate {
                    selection[index] = plan;
                }
                continue;
            }
            profession_plans.insert(ability, selection.len());
        }
        selection.push(plan);
    }
    selection.sort_by_key(|plan| Reverse(plan.estimate));
    Ok(selection)
}

fn validate(
    rules: &OfficialRules,
    state: &GameState,
    candidate: &Candidate,
) -> Result<Option<Vec<GameEvent>>, String> {
    match rules.decide_command(state, candidate.command.clone()) {
        Ok(events) => Ok(Some(events)),
        Err(GameError::Validation(ValidationError::TrustedRandomSelectionRequired { .. })) => {
            Ok(Some(Vec::new()))
        }
        Err(GameError::Validation(_)) => Ok(None),
        Err(error) => Err(format!("{error:?}")),
    }
}

fn effect_kind(candidate: &Candidate) -> Option<EffectKind<'_>> {
    if candidate.role != Some(MainPhaseCommandRole::ActiveEffect) {
        return None;
    }
    match &candidate.command {
        Command::ActivateProfessionAbility { ability_id, .. } => {
            Some(EffectKind::ProfessionAbility(ability_id))
        }
        Command::UseSpiritSkill { .. } => Some(EffectKind::SpiritSkill),
        Command::TriggerSecretStrategy { .. } => Some(EffectKind::SecretStrategy),
        Command::RetrievePreviousTurnDiscard { .. } => Some(EffectKind::DiscardRetrieval),
        _ => None,
    }
}

fn project_effect(
    state: &GameState,
    candidate: &Candidate,
    events: &[GameEvent],
) -> Option<GameState> {
    use ProfessionAbilityEffect::*;
    let known = match &candidate.command {
        Command::ActivateProfessionAbility { .. } => candidate.consequences.iter().any(|effect| {
            matches!(
                effect,
                RuleConsequence::ImmediateEffect {
                    effect: ImmediateEffect::ActivateProfessionAbility {
                        effect: DamagePreviousTeamByCardLevelTimes { .. }
                            | IncreaseTurnDraw { .. }
                            | CreateVirtualFormationCard { .. }
                            | ApplyYangAura
                            | PrepareFormationDrawBonus
                            | PrepareCardWithLevelBonus { .. }
                            | PrepareBacklight
                            | PrepareMeteorEffect
                            | RetrievePreviousPlayerDiscardForProfessionUse
                            | RetrievePreviousPlayerDiscard
                            | ApplyShuffleRecovery
                            | PrepareCardAtDeclaredLevel,
                    },
                    ..
                }
            )
        }),
        Command::UseSpiritSkill { skill, .. } => matches!(
            skill,
            SpiritSkill::FlyingBlade
                | SpiritSkill::SwordRain
                | SpiritSkill::Fragrance
                | SpiritSkill::Bloom
                | SpiritSkill::Flow
                | SpiritSkill::Vastness
                | SpiritSkill::Glimmer
                | SpiritSkill::Splendor
                | SpiritSkill::StoneShield
                | SpiritSkill::RockWall
        ),
        Command::TriggerSecretStrategy { decision, .. } => matches!(
            decision,
            SecretStrategyDecision::NoInput { .. }
                | SecretStrategyDecision::TargetPlayer { .. }
                | SecretStrategyDecision::Star { .. }
                | SecretStrategyDecision::Environment { .. }
        ),
        Command::RetrievePreviousTurnDiscard { .. } => true,
        _ => false,
    };
    if !known
        || events.is_empty()
        || events.iter().any(|event| {
            matches!(
                event,
                GameEvent::ChoiceRequested { .. } | GameEvent::RandomnessRequested { .. }
            )
        })
    {
        return None;
    }
    let mut projected = state.clone();
    for event in events {
        apply_event(&mut projected, event);
    }
    (matches!(projected.status, GameStatus::Finished { .. })
        || (projected.phase == Phase::ActiveEffects
            && projected.turn_number == state.turn_number
            && projected.current_player() == state.current_player()))
    .then_some(projected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_tickets_cover_each_profession_in_proportion_to_its_score() {
        let routes = [(5, 1), (2, 3), (4, 0), (7, 6)];
        let selected = (0..10)
            .map(|n| weighted_index(&routes, n).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(selected, [5, 2, 2, 2, 7, 7, 7, 7, 7, 7]);
        assert_eq!(weighted_index(&[(1, 0)], 0), None);
    }
}
