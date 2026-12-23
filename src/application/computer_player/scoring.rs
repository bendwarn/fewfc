use super::{Candidate, Decision, belief::Belief, knowledge::HandKnowledge};
use crate::domain::{
    CardInstanceId, ChainPouchDecision, ChoiceAnswer, Command, DamageTransform, Element,
    FIVE_DIRECTIONS_LEGEND_MODULE_ID, GameState, PendingChoiceKind, PendingResolution, PlayerId,
    ProfessionId, STAR_MODULE_ID, SecretStrategy, SecretStrategyDecision,
    SecretStrategyEnvironmentOperation, SecretStrategyStarOperation, SpiritKind, StatusDuration,
    StatusOwner, TeamId,
};
use crate::public_view::{
    PublicCardRefs, PublicGameState, PublicPendingChoice, PublicPendingChoicePresentation,
};
use crate::rules::base::attack_resolution::{
    compute_attack_points, elemental_attack_point_breakdown, preview_attack_points,
};
use crate::rules::pouch::{GOLDEN_CICADA_STATUS, WATCH_FIRE_STATUS};
use crate::rules::{
    ActionAttackCategory, ActionCost, AttackCategory, AttackPlanDef, ConsequenceCertainty,
    DelayedEffect, EffectAmount, EffectFormula, EffectPlan, FormationEffect, FormationRegistry,
    ImmediateEffect, OfficialRules, ProfessionAbilityEffect, RuleConsequence, RuleException,
    SpiritSkillEffect,
};
use crate::rules::{dual, hero};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;

mod combat;
mod hand;
mod position;
mod profession;
mod schools;
mod strategy;

pub(super) use combat::DamageProgress;

pub(super) const WIN_VALUE: i32 = 10_000;
const CARD_VALUE: i32 = 8;
const INFORMATION_PER_CARD: i32 = 2;

// 評分只讀該席可見的資訊、公開的行動後果與候選牌面。
pub fn score(
    decision: &Decision,
    candidate: &Candidate,
    card_def: impl Fn(CardInstanceId) -> (Element, i32),
) -> i32 {
    Scoring::new(decision, card_def).candidate(candidate)
}

pub(super) fn position_scorer<'a>(
    state: &'a GameState,
    decision: &'a Decision,
    knowledge: &'a HandKnowledge,
    tactical: bool,
) -> Scoring<'a, impl Fn(CardInstanceId) -> (Element, i32) + 'a> {
    let scoring = Scoring::new(decision, |card| {
        let definition = state.card_def(card).expect("局面估分只使用可見牌面");
        (definition.element, definition.level.value() as i32)
    })
    .with_state(state)
    .with_knowledge(knowledge);
    if tactical {
        scoring.with_tactics()
    } else {
        scoring
    }
}

pub(super) struct Scoring<'a, F> {
    view: &'a PublicGameState,
    player: &'a PlayerId,
    previous: &'a PlayerId,
    next: &'a PlayerId,
    team: &'a TeamId,
    opponent: &'a TeamId,
    state: Option<&'a GameState>,
    knowledge: Option<&'a HandKnowledge>,
    tactical: bool,
    card_def: F,
    formations: OnceCell<FormationRegistry>,
    incoming_attacks: OnceCell<Vec<i32>>,
    profession_assets: RefCell<HashMap<ProfessionId, std::rc::Rc<position::ProfessionAssets>>>,
    matcher: OnceCell<crate::rules::FormationMatcher<'static>>,
    belief: OnceCell<Option<Belief>>,
    posterior_hands: RefCell<HashMap<PlayerId, Vec<hand::HandComposition>>>,
}

impl<'a, F: Fn(CardInstanceId) -> (Element, i32)> Scoring<'a, F> {
    pub(super) fn new(decision: &'a Decision, card_def: F) -> Self {
        let view = &decision.view;
        let player = &decision.player;
        let order = &view.turn_order;
        let index = order.iter().position(|seat| seat == player).unwrap();
        let previous = &order[(index + order.len() - 1) % order.len()];
        let next = &order[(index + 1) % order.len()];
        let team_for = |player: &PlayerId| {
            &view
                .players
                .iter()
                .find(|seat| &seat.id == player)
                .unwrap()
                .team
        };
        let team = team_for(player);
        let opponent = &view
            .players
            .iter()
            .find(|seat| &seat.team != team)
            .unwrap()
            .team;
        Self {
            view,
            player,
            previous,
            next,
            team,
            opponent,
            state: None,
            knowledge: None,
            tactical: false,
            card_def,
            formations: OnceCell::new(),
            incoming_attacks: OnceCell::new(),
            profession_assets: RefCell::new(HashMap::new()),
            matcher: OnceCell::new(),
            belief: OnceCell::new(),
            posterior_hands: RefCell::new(HashMap::new()),
        }
    }

    pub(super) fn with_state(mut self, state: &'a GameState) -> Self {
        self.state = Some(state);
        self
    }

    fn visible_belief(&self) -> Option<&Belief> {
        self.belief
            .get_or_init(|| {
                let empty = HandKnowledge::default();
                Belief::new(
                    self.state?,
                    self.view,
                    self.player,
                    self.knowledge.unwrap_or(&empty),
                    &OfficialRules::new(),
                )
            })
            .as_ref()
    }

    pub(super) fn with_knowledge(mut self, knowledge: &'a HandKnowledge) -> Self {
        self.knowledge = Some(knowledge);
        self
    }

    pub(super) fn with_tactics(mut self) -> Self {
        self.tactical = true;
        self
    }

    pub(super) fn ally_team(&self, team: &TeamId) -> bool {
        team == self.team
    }

    pub(super) fn draw_bonus_value(&self, hand_size: usize) -> i32 {
        self.player_draw_bonus_value(self.player, hand_size)
    }

    fn player_draw_bonus_value(&self, player: &PlayerId, hand_size: usize) -> i32 {
        if self.status_on(player, "CannotDraw") {
            return 0;
        }
        self.state.map_or(0, |state| {
            let scheduled = state
                .turn_draw_bonus_by_player
                .get(player)
                .copied()
                .unwrap_or(0);
            self.extra_draw_value(player, hand_size, scheduled)
        })
    }

    pub(super) fn opaque_effect_value(&self, candidate: &Candidate, estimate: i32) -> i32 {
        let retained = match &candidate.command {
            Command::TriggerSecretStrategy { decision, .. } => {
                self.pouch_reserve(decision.source_card()) - CARD_VALUE
            }
            _ => 0,
        };
        estimate - retained
    }

    fn pouch_reserve(&self, card: CardInstanceId) -> i32 {
        13 + self.pouch_value(card)
    }

    fn status_on(&self, player: &PlayerId, kind: &str) -> bool {
        self.view.statuses.iter().any(|status| {
            status.kind == kind
                && matches!(&status.owner, StatusOwner::Player(owner) if owner == player)
        })
    }

    fn remembered_hand_value(&self) -> i32 {
        self.knowledge.map_or(0, |knowledge| {
            self.view
                .hands
                .iter()
                .filter(|hand| !self.ally(&hand.player))
                .map(|hand| {
                    self.information_weight(&hand.player)
                        * knowledge.additional_cards(&hand.player, &hand.cards).len() as i32
                })
                .sum()
        })
    }

    fn information_weight(&self, target: &PlayerId) -> i32 {
        if !self.tactical {
            return INFORMATION_PER_CARD;
        }
        // 先前一席的手牌關係到攻擊與反制，下一席的手牌關係到能否扛住回擊。
        1 + i32::from(target == self.previous && self.shield(target) == 0)
            + i32::from(
                target == self.next
                    && self.shield(self.player) == 0
                    && self.hp(self.team) <= 30
                    && !self.status_on(target, "CannotAct"),
            )
    }

    fn hand_inspection_value(&self, player: &PlayerId, count: usize) -> i32 {
        if self.ally(player) {
            return 0;
        }
        let size = self.hand_size(player);
        let inspected = size.min(count.try_into().unwrap_or(i32::MAX));
        if inspected == 0 {
            return 0;
        }
        let unknown = self
            .view
            .hands
            .iter()
            .find(|hand| &hand.player == player)
            .map_or(0, |hand| {
                let unknown = match &hand.cards {
                    PublicCardRefs::Known(_) => 0,
                    PublicCardRefs::Hidden { count } => *count,
                    PublicCardRefs::PartiallyKnown { cards } => {
                        cards.iter().filter(|card| card.is_none()).count()
                    }
                };
                let remembered = self.knowledge.map_or(0, |knowledge| {
                    knowledge.additional_cards(player, &hand.cards).len()
                });
                unknown.saturating_sub(remembered) as i32
            });
        (self.information_weight(player) * unknown * inspected + size / 2) / size
    }

    fn inspect_effect_value(&self, player: &PlayerId, count: usize) -> i32 {
        let information = self.hand_inspection_value(player, count);
        let inspected = self
            .hand_size(player)
            .min(count.try_into().unwrap_or(i32::MAX));
        if inspected == 0
            || !self
                .view
                .spirits
                .iter()
                .any(|spirit| &spirit.player == self.player && spirit.spirit == SpiritKind::Evil)
        {
            return information;
        }
        // 戲鬧使用被檢視牌的最高牌面等級。候選尚未揭牌時，以檢視張數估計。
        information + self.damage_to_player(player, 2 * (2 + inspected.min(3)))
    }

    fn cover_value(&self, formation: &str) -> i32 {
        self.cover_threat(self.player, Some(formation))
    }

    fn cover_threat(&self, owner: &PlayerId, formation: Option<&str>) -> i32 {
        let next = self.next_after(owner);
        let hand = self.hand_size(next);
        if self.ally(owner) == self.ally(next)
            || hand == 0
            || self.status_on(next, "CannotAct")
            || self.status_on(next, GOLDEN_CICADA_STATUS)
        {
            return 0;
        }
        let shield = self.shield(owner);
        let prevented = if shield == 0 {
            self.shield_value(owner, 1)
        } else {
            let after = (shield - self.incoming_attack(owner)).max(0);
            self.shield_value(owner, shield) - self.shield_value(owner, after)
        };
        match formation {
            Some("empty-city") => {
                let revealed = owner != self.player
                    || self
                        .state
                        .and_then(|state| state.covered_passive(owner))
                        .is_some_and(|cover| {
                            matches!(
                                cover.state,
                                crate::domain::FormationAreaState::FaceDownWaiting {
                                    revealed: true,
                                    ..
                                }
                            )
                        });
                if revealed {
                    return 0;
                }
                // 空城只可能改變對手的選擇，真正反制可以避免更多損失。
                prevented / 3
            }
            Some(_) => prevented,
            None => prevented / 2,
        }
    }

    fn turn_denial_value(&self, player: &PlayerId, action_turns: i32, draw_turns: i32) -> i32 {
        let sign = if self.ally(player) { -1 } else { 1 };
        let hand = self.hand_size(player);
        let action = if hand == 0 { 0 } else { 8 + 3 * hand };
        let draw = if action_turns > 0 && hand >= 5 { 0 } else { 6 };
        sign * (action_turns * action + draw_turns * draw)
    }

    fn ongoing_turn_denial(&self) -> i32 {
        self.view
            .turn_order
            .iter()
            .map(|player| {
                self.turn_denial_value(
                    player,
                    self.denied_turns(player, "CannotAct"),
                    self.denied_turns(player, "CannotDraw"),
                )
            })
            .sum()
    }

    fn denied_turns(&self, player: &PlayerId, kind: &str) -> i32 {
        let order = &self.view.turn_order;
        let Some(current) = self
            .view
            .current_player
            .as_ref()
            .and_then(|id| order.iter().position(|seat| seat == id))
        else {
            return 0;
        };
        let Some(target) = order.iter().position(|seat| seat == player) else {
            return 0;
        };
        let distance = (target + order.len() - current) % order.len();
        let first = self.view.turn_number + distance as u64;
        self.view
            .statuses
            .iter()
            .filter(|status| {
                status.kind == kind
                    && matches!(&status.owner, StatusOwner::Player(owner) if owner == player)
            })
            .filter_map(|status| match status.duration {
                StatusDuration::UntilTurnEndNumber { turn_number, .. } if turn_number >= first => {
                    Some(1 + ((turn_number - first) / order.len() as u64).min(2) as i32)
                }
                StatusDuration::UntilTurnStart { .. } => None,
                StatusDuration::UntilTurnEndNumber { .. } => None,
                _ => Some(1),
            })
            .max()
            .unwrap_or(0)
    }

    fn disruption_value(&self, player: &PlayerId, turns: i32) -> i32 {
        if self.sword_guards(player) {
            return 0;
        }
        let turns = if self.view.rule_version == crate::domain::RuleVersion::Test
            && !self.ally(player)
            && self
                .profession_of(player)
                .is_some_and(|id| id.as_str() == crate::rules::jianghu::BOOK_IMMORTAL_ID)
            && !self.status_on(player, crate::rules::pouch::LURE_PLAYER_STATUS)
        {
            turns.min(1)
        } else {
            turns
        };
        self.turn_denial_value(
            player,
            (turns - self.denied_turns(player, "CannotAct")).max(0),
            (turns - self.denied_turns(player, "CannotDraw")).max(0),
        )
    }

    fn damage_to_player(&self, player: &PlayerId, amount: i32) -> i32 {
        self.damage_to_team(self.team_of(player), amount)
    }

    pub(super) fn candidate(&self, candidate: &Candidate) -> i32 {
        match &candidate.command {
            Command::ChooseInitialPouch { card, .. } => self.pouch_value(*card),
            Command::AnswerChoice { answer, .. } => self.answer_value(answer),
            Command::PerformFormation {
                formation_id,
                cards,
                ..
            }
            | Command::PerformFormationWithTrustedRandomness {
                formation_id,
                cards,
                ..
            } => {
                self.consequences(candidate, cards, formation_id)
                    + self.summoning_star_value(formation_id)
                    + self.formation_preparation_value(formation_id, cards)
                    - self.hand_payment(cards)
            }
            Command::ChangeProfession {
                profession, cards, ..
            } => self.profession_change_value(profession, cards) - self.hand_payment(cards),
            Command::ActivateProfessionAbility {
                ability_id,
                declared_element: Some(element),
                declared_level: Some(level),
                cards,
                ..
            } if ability_id == "illusion"
                && self.view.rule_version == crate::domain::RuleVersion::Test =>
            {
                // 搜尋只展開少數發動能力選項，必須在篩選前比較各行實際能打出的傷害。
                let points = if self
                    .profession_of(self.player)
                    .is_some_and(|p| p.as_str() == dual::MAGE_MESMER)
                {
                    12
                } else {
                    *level as i32 + 4
                };
                self.attack_value_with_element(
                    points,
                    ActionAttackCategory::Elemental,
                    "illusion",
                    Some(*element),
                    None,
                ) - self.hand_payment(cards)
            }
            Command::ActivateProfessionAbility { cards, .. } => {
                self.consequences(candidate, cards, "")
            }
            Command::UseSpiritSkill { selected_card, .. }
            | Command::UseSpiritSkillWithTrustedRandomness { selected_card, .. } => {
                self.consequences(candidate, selected_card.as_slice(), "")
            }
            Command::TriggerSecretStrategy { .. } | Command::RetrievePreviousTurnDiscard { .. } => {
                self.consequences(candidate, &[], "")
            }
            Command::PassAction { .. } => 0,
        }
    }

    fn consequences(
        &self,
        candidate: &Candidate,
        cards: &[CardInstanceId],
        formation: &str,
    ) -> i32 {
        candidate
            .consequences
            .iter()
            .map(|consequence| match consequence {
                RuleConsequence::ImmediateEffect { effect, .. } => match effect {
                    ImmediateEffect::Attack {
                        category, points, ..
                    } => {
                        let points =
                            self.attack_points(formation, cards)
                                .unwrap_or_else(|| match points {
                                    EffectAmount::Fixed { value } => *value as i32,
                                    EffectAmount::Formula { formula } => match formula {
                                        EffectFormula::LevelPlus { amount } => {
                                            self.level_sum(cards) + *amount as i32
                                        }
                                        EffectFormula::LevelSumTimes { multiplier } => {
                                            self.level_sum(cards) * *multiplier as i32
                                        }
                                        EffectFormula::TargetHandCountTimes { multiplier } => {
                                            self.hand_size(self.previous) * *multiplier as i32
                                        }
                                        EffectFormula::ElementProductTimes {
                                            element,
                                            multiplier,
                                        } => {
                                            cards
                                                .iter()
                                                .map(|&card| (self.card_def)(card))
                                                .filter(|(printed, _)| printed == element)
                                                .map(|(_, level)| level)
                                                .product::<i32>()
                                                * *multiplier as i32
                                        }
                                    },
                                });
                        self.attack_value(points, *category, formation)
                    }
                    ImmediateEffect::ResolveFormationEffect { effect } => {
                        self.formation_value(*effect, cards, formation, &candidate.command)
                    }
                    ImmediateEffect::ActivateProfessionAbility { effect } => {
                        self.profession_ability_value(*effect, cards)
                    }
                    ImmediateEffect::UseSpiritSkill { effect } => self.spirit_value(*effect, cards),
                    ImmediateEffect::MovePreviousTurnDiscardToDeckTop => self
                        .view
                        .last_completed_turn_discards
                        .iter()
                        .find(|entry| &entry.player == self.previous)
                        .map_or(0, |entry| 5 + self.level(entry.card) * 2),
                    ImmediateEffect::TriggerSecretStrategy { .. } => match &candidate.command {
                        Command::TriggerSecretStrategy { decision, .. } => {
                            self.strategy_value(decision)
                        }
                        _ => unreachable!("秘計效果須由含完整秘計選擇的命令承載"),
                    },
                },
                RuleConsequence::Cost { cost, .. } => match cost {
                    ActionCost::DiscardSelectedCards => -self.hand_payment(cards),
                    ActionCost::SpendSpiritPower { amount } => {
                        self.spirit_power_change(self.player, -(*amount as i32))
                    }
                    ActionCost::LoseHp { amount } => self.damage_to_team(self.team, *amount),
                    // 選用棄牌與它換到的迴響在延遲收益一起估值。
                    ActionCost::OptionalDiscardByPrintedElement { .. } => 0,
                    ActionCost::ConsumePouch => -CARD_VALUE,
                },
                RuleConsequence::DelayedEffect {
                    certainty, effect, ..
                } => match effect {
                    DelayedEffect::FanBeyondHeaven => self.fan_damage_value(self.previous),
                    DelayedEffect::SelectAndPerformMelodyMainEffect => 18,
                    DelayedEffect::RepeatMelodyMainEffect
                        if *certainty == ConsequenceCertainty::Conditional =>
                    {
                        self.optional_echo_value(candidate, cards, formation)
                    }
                    DelayedEffect::RepeatMelodyMainEffect => self.echo_value(formation),
                },
                RuleConsequence::RuleException { exception, .. } => match exception {
                    RuleException::LimitedUse { .. } => -4,
                    // 攻擊估值已按陣法是否穿透反制調整。
                    RuleException::IgnoresOtherFormationEffects => 0,
                },
                // 這些資料說明怎樣完成主效果，選擇和抽樣本身不再重複發給收益。
                RuleConsequence::FollowUpChoice { .. }
                | RuleConsequence::TrustedRandomness { .. } => 0,
            })
            .sum()
    }

    fn formation_value(
        &self,
        effect: FormationEffect,
        cards: &[CardInstanceId],
        formation: &str,
        command: &Command,
    ) -> i32 {
        use FormationEffect::*;
        match effect {
            TotemAzureHorn => {
                self.totem_formation_hp(self.player, 15)
                    + self.shield_change(self.player, self.shield(self.player), 15)
                    + self.environment_value(Element::Wood)
            }
            TotemWhiteFang => {
                self.totem_formation_hp(self.previous, -30) + self.environment_value(Element::Metal)
            }
            TotemVermilionFeather => {
                hand::ELEMENTS
                    .into_iter()
                    .map(|element| self.south_spirit_array_attack(element))
                    .max()
                    .unwrap_or(0)
                    + self.environment_value(Element::Fire)
            }
            TotemBlackShell if self.sword_guards(self.next) => {
                let kept = (self.hand_size(self.player) as usize).saturating_sub(cards.len());
                self.extra_draw_value(self.player, kept, 1) + self.environment_value(Element::Water)
            }
            TotemBlackShell => {
                let kept = (self.hand_size(self.player) as usize).saturating_sub(cards.len());
                self.extra_draw_value(self.player, kept, 1)
                    + self.inspect_effect_value(self.next, usize::MAX)
                    + self.disruption_value(self.next, 1)
                    + self.environment_value(Element::Water)
            }
            TotemYellowScales if self.sword_guards(self.next) => {
                self.environment_value(Element::Earth)
            }
            TotemYellowScales => {
                let (known, unknown) = self.visible_hand(self.next);
                let transfer = known
                    .iter()
                    .map(|&card| self.hand_transfer_value(self.next, cards, card))
                    .max()
                    .unwrap_or(0);
                let unknown_transfer = i32::from(unknown > 0)
                    * position::UNKNOWN_CARD_VALUE
                    * (1 - self.side(self.next));
                self.inspect_effect_value(self.next, usize::MAX)
                    + transfer.max(unknown_transfer)
                    + self.environment_value(Element::Earth)
            }
            DragonSearch | DrawCards => 2 * CARD_VALUE,
            CoverCounter => self.cover_value(formation),
            CopyPreviousTurnFormation => {
                self.view
                    .previous_turn_formation
                    .as_ref()
                    .map_or(0, |previous| match previous.formation_id.as_deref() {
                        Some("empty-city") => 0,
                        Some("five-elements-cycle") if &previous.player == self.previous => {
                            self.cycle_value()
                        }
                        Some(_) | None => 25,
                    })
            }
            PerformResidualAndSelectedResonance => 25,
            RecoverHp => {
                let level = self.effective_level_sum(cards);
                let amount = match formation {
                    "generating-formation" => 3 * level,
                    "return-to-origin" => 4 * level,
                    crate::rules::dark::DARK_RETURN_TO_ORIGIN => 6 * level,
                    crate::rules::confluence::FOREST_RESONANCE => 20,
                    "reincarnation" => match command {
                        Command::PerformFormation {
                            declared_targets, ..
                        } => declared_targets
                            .iter()
                            .find_map(|target| match target {
                                crate::domain::TargetDecl::FormationRole { role, card }
                                    if role == "standalone-wood" =>
                                {
                                    Some(25 * self.effective_level_sum(&[*card]))
                                }
                                _ => None,
                            })
                            .unwrap_or(0),
                        _ => 0,
                    },
                    _ => level,
                };
                self.recovery(amount)
            }
            ReturnTeamHp if formation == "five-elements-cycle" => self.cycle_value(),
            ReturnTeamHp => self.recovery(20),
            ReduceShield if formation == crate::rules::confluence::VOID_BARRIER => {
                let shields = self.view.shields.iter().filter(|shield| shield.value > 0);
                let reduction = shields
                    .clone()
                    .map(|shield| {
                        self.shield_change(&shield.player, shield.value, (shield.value - 20).max(0))
                    })
                    .sum::<i32>();
                reduction + self.damage_for_each_team(20, |player| self.shield(player) > 0)
            }
            ReduceShield => {
                let shield = self.shield(self.next);
                self.shield_change(
                    self.next,
                    shield,
                    (shield - 3 * self.effective_level_sum(cards)).max(0),
                )
            }
            InspectHand => self.inspection_formation_value(formation),
            CreateShield => {
                let level = self.effective_level_sum(cards);
                let after = match formation {
                    "purple-light-shield" => 5 * level,
                    crate::rules::dark::DARK_BARRIER => 6 * level,
                    crate::rules::confluence::EARTH_RESONANCE => 15,
                    _ => 4 * level,
                };
                self.shield_change(self.player, self.shield(self.player), after)
            }
            SwapTeamHp => self.cycle_value(),
            SummonSpirit => match formation {
                crate::rules::dark::EVIL_SPIRIT_SUMMONING => {
                    self.summon_or_charge_value(SpiritKind::Evil)
                }
                crate::rules::dark::DEATH_SPIRIT_SUMMONING => {
                    self.summon_or_charge_value(SpiritKind::Death)
                }
                _ => crate::rules::spirit::summoning_formation_spirit(formation)
                    .map_or(0, |kind| self.summon_value(kind)),
            },
            ClearEnvironment => self.clear_environment_value(),
            DamagePreviousTeamByLevelSumTimes { .. } | HalvePreviousTeamHp
                if self.sword_guards(self.previous) =>
            {
                0
            }
            DamageNextTeamAndTakeHighestLevelHandCard { .. } if self.sword_guards(self.next) => 0,
            DamagePreviousTeamByLevelSumTimes { multiplier } => {
                self.damage(self.level_sum(cards) * multiplier as i32)
            }
            HalvePreviousTeamHp => self.damage(self.hp(self.opponent) / 2),
            DamageNextTeamAndTakeHighestLevelHandCard { damage } => {
                self.damage_to_player(self.next, damage as i32)
                    + self.inspect_effect_value(self.next, usize::MAX)
                    + if self.hand_size(self.next) > 0 {
                        let (known, unknown) = self.visible_hand(self.next);
                        if unknown == 0 {
                            known
                                .into_iter()
                                .max_by_key(|&card| self.level(card))
                                .map_or(0, |card| self.hand_transfer_value(self.next, cards, card))
                        } else {
                            if self.ally(self.next) {
                                0
                            } else {
                                2 * position::UNKNOWN_CARD_VALUE
                            }
                        }
                    } else {
                        0
                    }
            }
            PerformAllFiveResonanceEffects => 54,
            PreventOtherPlayersFromActingOrDrawing { duration_turns } => self
                .view
                .turn_order
                .iter()
                .filter(|player| *player != self.player)
                .map(|player| self.disruption_value(player, duration_turns as i32))
                .sum(),
            ReverseGeneration => {
                let amount = (3 * self.effective_level_sum(cards) + 1) / 2;
                self.recovery(amount) + self.formation_damage(self.previous, amount)
            }
            Skyfall => self.draw_adjustment(cards.len(), -1),
            PhantomSwordProtection => self.sword_value(self.player),
            WaterDottingFan { threshold } => self.water_fan_value(threshold),
            WindRidingFan => {
                if self.state.is_some_and(|s| {
                    s.activated_profession_ability_turns.get(self.player) == Some(&s.turn_number)
                }) {
                    self.draw_adjustment(cards.len(), 1)
                } else {
                    0
                }
            }
            ShadowBind => {
                self.formation_damage(self.next, 15) + self.disruption_value(self.next, 1)
            }
            GainDivineCalculationProtection => 30,
            PoisonNextPlayer { duration_turns } => self.poison_added(self.next, duration_turns),
            DamageNextTeamAndPoisonNextPlayer {
                damage,
                duration_turns,
            } => {
                self.damage_to_player(self.next, damage as i32)
                    + self.poison_added(self.next, duration_turns)
            }
            WinIfNextTeamHpAtMost { hp_threshold } => {
                if self.hp(self.opponent) <= hp_threshold as i32 {
                    WIN_VALUE
                } else {
                    0
                }
            }
            ChangeEnvironment | TransferEnvironmentToUsedElement => cards
                .first()
                .map_or(6, |&card| self.environment_value((self.card_def)(card).0)),
            BreakProfession => {
                12 * self
                    .view
                    .professions
                    .iter()
                    .filter(|entry| &entry.player == self.next || &entry.player == self.previous)
                    .count() as i32
            }
            LimitedUseRecovery => {
                10 * self
                    .view
                    .limited_uses
                    .iter()
                    .filter(|entry| &entry.owner == self.player && entry.remaining < entry.maximum)
                    .count() as i32
            }
            ResolveMelodyMainEffect => self.melody_value(formation),
            BeginChainChoice => 26,
            ShatterSpirits => {
                self.damage_for_each_team(20, |player| {
                    !self.sword_guards(player)
                        && self
                            .view
                            .spirits
                            .iter()
                            .any(|spirit| &spirit.player == player)
                }) + self
                    .view
                    .spirits
                    .iter()
                    .map(|spirit| {
                        self.side(&spirit.player) * self.spirit_power_change(&spirit.player, -2)
                    })
                    .sum::<i32>()
            }
            BreakStars => 12 * (self.star_count(self.opponent) - self.star_count(self.team)),
            DamageEachTeamBy15 => {
                if self.hp(self.team) <= 15 {
                    -WIN_VALUE
                } else {
                    self.damage(15) + self.damage_to_team(self.team, 15)
                }
            }
            ApplyGaleRain => 10,
            ReduceEveryShieldBy20 => self
                .view
                .shields
                .iter()
                .map(|shield| {
                    self.shield_change(&shield.player, shield.value, (shield.value - 20).max(0))
                })
                .sum(),
            // 泥石轟流的八十點已在 attack_value 使用更新後的防護罩估算。
            AttackIncreasesTo80IfShieldReduced => 0,
            ChooseEnvironmentAndRequireMatchingCardOrRevealHand => 12,
            RevealTopEightDiscardLevelThreeOrHigherThenShuffle => 26,
        }
    }

    fn profession_ability_value(
        &self,
        effect: ProfessionAbilityEffect,
        cards: &[CardInstanceId],
    ) -> i32 {
        use ProfessionAbilityEffect::*;
        match effect {
            DamagePreviousTeamByCardLevelTimes { multiplier } => {
                self.damage(self.level_sum(cards) * multiplier as i32)
            }
            IncreaseTurnDraw { amount } => self.extra_draw_value(
                self.player,
                self.hand_size(self.player) as usize,
                amount as usize,
            ),
            DrawThreeThenChooseOne | DrawTwoThenReturnOne | RevealDeckTopAndChooseDiscard => {
                CARD_VALUE + 6
            }
            CreateVirtualFormationCard { .. } => 14,
            ApplyYangAura => {
                if self.status_on(self.player, crate::rules::jianghu::YANG_AURA_STATUS) {
                    0
                } else {
                    self.yang_aura_value(self.player, None)
                }
            }
            PrepareBacklight => 0,
            PrepareMeteorEffect => 22,
            PrepareFormationDrawBonus => 0,
            PrepareCardWithLevelBonus { .. } | PrepareCardAtDeclaredLevel => 12,
            RetrievePreviousPlayerDiscardForProfessionUse | RetrievePreviousPlayerDiscard => 12,
            ApplyShuffleRecovery => self.recovery(12),
        }
    }

    fn spirit_value(&self, effect: SpiritSkillEffect, cards: &[CardInstanceId]) -> i32 {
        use SpiritSkillEffect::*;
        match effect {
            DamagePreviousTeam { amount } => self.damage(amount as i32),
            RecoverOwnTeam { amount } => self.recovery(amount as i32),
            DiscardSelectedCardAndIncreaseTurnDraw { amount } => self.extra_draw_value(
                self.player,
                (self.hand_size(self.player) as usize).saturating_sub(cards.len()),
                amount as usize,
            ),
            IncreaseTurnDraw { amount } => self.extra_draw_value(
                self.player,
                self.hand_size(self.player) as usize,
                amount as usize,
            ),
            InterpretSelectedCardLevel => {
                if cards.is_empty() {
                    0
                } else {
                    13
                }
            }
            ProtectNextPlayerFromAttack => {
                -self.health_change(self.team, -self.incoming_attack(self.player)) / 3
            }
            SetOwnShield { amount } => {
                self.shield_change(self.player, self.shield(self.player), amount as i32)
            }
            InspectRandomNextPlayerHandCards { count } => {
                self.inspect_effect_value(self.next, count)
            }
            DiscardNextPlayerDeckAndDamageByHighestLevel { count, multiplier } => {
                3 * (count as i32 + 3 * multiplier as i32)
            }
        }
    }

    fn strategy_value(&self, decision: &SecretStrategyDecision) -> i32 {
        match decision {
            SecretStrategyDecision::NoInput {
                strategy,
                source_card,
            } => match strategy {
                SecretStrategy::GoldenCicada | SecretStrategy::WatchTheFire => 17,
                SecretStrategy::StealTheBeam => 5 * self.hand_size(self.player),
                SecretStrategy::MuddyWaters => {
                    self.extra_draw_value(self.player, self.hand_size(self.player) as usize, 1)
                }
                SecretStrategy::ReturnSoul => self.revive_value((self.card_def)(*source_card).0),
                SecretStrategy::DarkCrossing => {
                    if self
                        .view
                        .professions
                        .iter()
                        .any(|entry| &entry.player == self.player)
                    {
                        7
                    } else {
                        27
                    }
                }
                SecretStrategy::LureTheTigerAway
                | SecretStrategy::SheepStealing
                | SecretStrategy::DeceiveHeaven
                | SecretStrategy::Retreat => {
                    unreachable!("此秘計需要專屬輸入")
                }
            },
            SecretStrategyDecision::TargetPlayer { target_player, .. } => {
                if self.ally(target_player) {
                    return 0;
                }
                13 * i32::from(
                    self.view
                        .professions
                        .iter()
                        .any(|entry| &entry.player == target_player),
                ) + 13
                    * i32::from(
                        self.view
                            .spirits
                            .iter()
                            .any(|spirit| &spirit.player == target_player),
                    )
            }
            SecretStrategyDecision::Star {
                operation: SecretStrategyStarOperation::Gain { .. },
                ..
            } => 21 + 4 * self.star_count(self.team),
            SecretStrategyDecision::Star {
                operation: SecretStrategyStarOperation::Break { .. },
                ..
            } => 18 + 6 * self.star_count(self.opponent),
            SecretStrategyDecision::Environment {
                operation: SecretStrategyEnvironmentOperation::Clear,
                ..
            } => -self.environment_balance(self.view.environment),
            SecretStrategyDecision::Environment {
                operation: SecretStrategyEnvironmentOperation::TransferByDiscard { card },
                ..
            } => self.environment_value((self.card_def)(*card).0) - self.hand_payment(&[*card]),
            SecretStrategyDecision::SheepStealing { .. } => self
                .view
                .player_discards
                .iter()
                .find(|discard| &discard.player == self.player)
                .map_or(0, |discard| {
                    discard
                        .cards
                        .iter()
                        .map(|&card| (self.level(card) - 2).max(0))
                        .max()
                        .unwrap_or(0)
                        * 5
                }),
        }
    }

    fn inspection_formation_value(&self, formation: &str) -> i32 {
        use crate::rules::dark::{DARK_CHAOS, DARK_RADIANCE};
        let target = if formation == crate::rules::confluence::MIRROR_RESONANCE {
            self.previous
        } else {
            self.next
        };
        if self.sword_guards(target)
            || self.state.is_some_and(|state| {
                crate::rules::hero::target_ignores_disruptive_spell(state, self.player, formation)
                    .unwrap_or(false)
            })
        {
            return 0;
        }
        let next = self.next;
        let loss = |target, count: i32, value| {
            let (known, unknown) = self.visible_hand(target);
            let lost = count.min(self.hand_size(target));
            if lost == 0 {
                return 0;
            }
            let average = if unknown == 0 {
                self.hand_value(target, &known) / known.len() as i32
            } else {
                value
            };
            -self.side(target) * average * lost
        };
        match formation {
            "radiance" => {
                self.inspect_effect_value(next, usize::MAX) + self.disruption_value(next, 2)
            }
            "chaos" => {
                self.inspect_effect_value(next, usize::MAX)
                    + loss(next, 2, position::UNKNOWN_CARD_VALUE)
            }
            crate::rules::confluence::MIRROR_RESONANCE => {
                self.inspect_effect_value(self.previous, usize::MAX)
                    + loss(self.previous, 1, CARD_VALUE)
            }
            DARK_RADIANCE => self.damage_to_player(next, 15) + self.disruption_value(next, 2),
            DARK_CHAOS => {
                self.damage_to_player(next, 15) + loss(next, 2, position::UNKNOWN_CARD_VALUE)
            }
            _ => self.inspect_effect_value(next, usize::MAX),
        }
    }

    fn echo_value(&self, formation: &str) -> i32 {
        (self.melody_value(formation).clamp(0, 60) + 1) / 2
    }

    fn optional_echo_value(
        &self,
        candidate: &Candidate,
        spent: &[CardInstanceId],
        formation: &str,
    ) -> i32 {
        let Some(elements) =
            candidate
                .consequences
                .iter()
                .find_map(|consequence| match consequence {
                    RuleConsequence::Cost {
                        cost:
                            ActionCost::OptionalDiscardByPrintedElement {
                                allowed_printed_elements,
                            },
                        ..
                    } => Some(allowed_printed_elements),
                    _ => None,
                })
        else {
            return 0;
        };
        self.view
            .hands
            .iter()
            .find_map(|hand| match &hand.cards {
                PublicCardRefs::Known(cards) if &hand.player == self.player => cards
                    .iter()
                    .copied()
                    .filter(|card| {
                        !spent.contains(card) && elements.contains(&(self.card_def)(*card).0)
                    })
                    .map(|card| {
                        let mut spent_and_cost = spent.to_vec();
                        spent_and_cost.push(card);
                        self.hand_payment(&spent_and_cost) - self.hand_payment(spent)
                    })
                    .min(),
                _ => None,
            })
            .map_or(0, |cost| (self.echo_value(formation) - cost).max(0))
    }

    fn answer_value(&self, answer: &ChoiceAnswer) -> i32 {
        use PublicPendingChoicePresentation as Reason;
        let reason = match &self.view.pending_choice {
            Some(PublicPendingChoice::Visible { reason, .. }) => Some(reason),
            _ => None,
        };
        match answer {
            ChoiceAnswer::Cards { cards } => match reason {
                Some(Reason::EchoCost { melody }) => {
                    self.melody_value(match melody {
                        crate::public_view::PublicEchoMelodyPresentation::RingingMetal => {
                            crate::rules::echo::RINGING_METAL
                        }
                        crate::public_view::PublicEchoMelodyPresentation::FallingWood => {
                            crate::rules::echo::FALLING_WOOD
                        }
                        crate::public_view::PublicEchoMelodyPresentation::FlowingWater => {
                            crate::rules::echo::FLOWING_WATER
                        }
                        crate::public_view::PublicEchoMelodyPresentation::WarFire => {
                            crate::rules::echo::WAR_FIRE
                        }
                        crate::public_view::PublicEchoMelodyPresentation::SplitEarth => {
                            crate::rules::echo::SPLIT_EARTH
                        }
                    })
                    .min(38)
                        - self.hand_payment(cards)
                }
                Some(Reason::TurnDrawDiscard) => {
                    match (&self.view.pending_choice, cards.as_slice()) {
                        (
                            Some(PublicPendingChoice::Visible {
                                choice: PendingChoiceKind::Card { cards: drawn, .. },
                                ..
                            }),
                            [discard],
                        ) => self.retained_draw_value(
                            &self.visible_hand(self.player).0,
                            drawn,
                            *discard,
                        ),
                        _ => 0,
                    }
                }
                Some(Reason::AzureCloudStep)
                    if self.view.rule_version == crate::domain::RuleVersion::Test =>
                {
                    self.cloud_return_value(cards)
                }
                Some(Reason::CentralSpiritArrayCard) => cards
                    .first()
                    .map_or(0, |&card| self.hand_transfer_value(self.next, &[], card)),
                Some(Reason::DragonSearchDeckCard | Reason::EchoRingingMetalDeckCard) => cards
                    .first()
                    .map_or(0, |&card| self.prepared_draw_value(card)),
                Some(Reason::EarthRendingCard) => -self.hand_payment(cards),
                _ => self.level_sum(cards),
            },
            ChoiceAnswer::Player { player } => {
                let statuses = self.view.statuses.iter().filter(|entry| {
                    matches!(&entry.owner, StatusOwner::Player(owner) if owner == player)
                }).count() as i32;
                if matches!(reason, Some(Reason::EchoPureFirePlayer)) {
                    let effects = statuses
                        + self
                            .view
                            .scheduled_echoes
                            .iter()
                            .filter(|echo| &echo.player == player)
                            .count() as i32;
                    if self.ally(player) { -effects } else { effects }
                } else if self.ally(player) {
                    -self.hand_size(player)
                } else {
                    self.hand_size(player)
                }
            }
            ChoiceAnswer::Formation { formation_id } => {
                if matches!(reason, Some(Reason::EchoPlantEarthMelody)) {
                    self.melody_value(formation_id)
                } else if self
                    .view
                    .previous_turn_formation
                    .as_ref()
                    .and_then(|formation| formation.formation_id.as_ref())
                    == Some(formation_id)
                {
                    8
                } else {
                    0
                }
            }
            ChoiceAnswer::Environment { environment }
                if matches!(reason, Some(Reason::SouthSpiritArrayElement)) =>
            {
                self.south_spirit_array_attack(*environment)
            }
            ChoiceAnswer::Environment { environment } => self.environment_value(*environment),
            ChoiceAnswer::Chain { decision } => {
                let value = if self.ally(decision.pouch_owner()) {
                    self.pouch_value(decision.pouch_card())
                } else {
                    -self.pouch_value(decision.pouch_card())
                };
                value
                    + match decision {
                        ChainPouchDecision::PlaceOnly { .. } => 0,
                        ChainPouchDecision::PlaceAndTrigger { decision, .. } => {
                            self.strategy_value(decision)
                        }
                    }
            }
            ChoiceAnswer::SheepStealing {
                deck_cards,
                discard_cards,
            } => self.level_sum(discard_cards) - self.level_sum(deck_cards),
            ChoiceAnswer::Decline => 0,
        }
    }

    fn melody_value(&self, formation: &str) -> i32 {
        use crate::rules::echo::*;
        match formation {
            WAR_FIRE => self.damage(15),
            FALLING_WOOD => self.recovery(15),
            FLOWING_WATER => 17,
            RINGING_METAL => 16,
            SPLIT_EARTH => {
                self.inspect_effect_value(self.next, usize::MAX)
                    + (3 * self.hand_size(self.next)).min(15)
            }
            PURE_FIRE => 16,
            PLANT_EARTH => 16,
            _ => 0,
        }
    }

    fn summoning_star_value(&self, formation: &str) -> i32 {
        if !self
            .view
            .enabled_rule_modules
            .iter()
            .any(|module| module.as_str() == STAR_MODULE_ID)
        {
            return 0;
        }
        let Some(star) = crate::rules::star::summoning_formation_star(formation) else {
            return 0;
        };
        if self.view.team_stars.iter().any(|entry| entry.star == star) {
            return 0;
        }
        let new_star = if self.star_count(self.team) == 0 {
            22
        } else {
            0
        };
        let history = self
            .view
            .star_histories
            .iter()
            .find(|history| &history.player == self.player);
        let progress = history
            .filter(|history| !history.stars.contains(&star))
            .map_or(0, |history| {
                let count = history.stars.len();
                if count == 4 {
                    WIN_VALUE
                } else {
                    Self::star_progress(count + 1) - Self::star_progress(count)
                }
            });
        new_star + progress
    }

    fn star_count(&self, team: &TeamId) -> i32 {
        self.view
            .team_stars
            .iter()
            .filter(|entry| &entry.team == team)
            .count() as i32
    }

    fn environment_value(&self, element: Element) -> i32 {
        self.environment_balance(Some(element)) - self.environment_balance(self.view.environment)
    }

    fn pouch_value(&self, card: CardInstanceId) -> i32 {
        let (element, level) = (self.card_def)(card);
        let element_value = match element {
            Element::Water | Element::Wood => 3,
            _ => 0,
        };
        let level_value = match level {
            1 | 4 => 4,
            2 | 3 => 2,
            _ => 0,
        };
        element_value + level_value
    }

    fn hp(&self, team: &TeamId) -> i32 {
        self.view
            .hp
            .iter()
            .find(|entry| &entry.team == team)
            .map_or(0, |entry| entry.hp)
    }

    fn damage(&self, amount: i32) -> i32 {
        self.damage_to_team(self.opponent, amount)
    }

    fn totem_formation_hp(&self, target: &PlayerId, delta: i32) -> i32 {
        use crate::domain::hp::HpChangeRequest;
        let team = self.team_of(target);
        if self.sword_guards(target)
            || self.state.is_some_and(|state| {
                matches!(
                    crate::rules::base::formation_use::formation_hp_request(
                        state,
                        self.player,
                        team,
                        delta,
                    ),
                    HpChangeRequest::Prevented(_)
                )
            })
        {
            0
        } else if delta > 0 {
            self.side(target) * self.health_change(team, delta)
        } else {
            self.damage_to_team(team, -delta)
        }
    }

    fn poison_added(&self, target: &PlayerId, turns: u32) -> i32 {
        let ongoing = self.poison_turns(target);
        -self.side(target)
            * (self.poison_pressure(target, ongoing.saturating_add(turns))
                - self.poison_pressure(target, ongoing))
    }

    fn poison_pressure(&self, target: &PlayerId, turns: u32) -> i32 {
        let source = self.profession_of(self.previous_before(target));
        self.poison_pressure_from(target, turns, source)
    }

    fn poison_pressure_from(
        &self,
        target: &PlayerId,
        turns: u32,
        source: Option<&ProfessionId>,
    ) -> i32 {
        let damage = crate::rules::jianghu::poison_damage_per_turn(source) as u64;
        // 尚未結算的扣血折半計價。已扣的生命由局面差反映。
        let team = self.team_of(target);
        let total = (damage * u64::from(turns)).min(self.hp(team).max(0) as u64) as i32;
        self.health_loss(team, total) / 2
    }

    fn south_spirit_array_attack(&self, element: Element) -> i32 {
        let (points, checked_counter) = match self
            .state
            .and_then(|state| state.pending_resolution.as_ref())
        {
            Some(PendingResolution::SouthSpiritArrayElement {
                damage_prevented: true,
                ..
            }) => return 0,
            Some(PendingResolution::SouthSpiritArrayElement {
                split_attack_damage,
                ..
            }) => (20, Some(*split_attack_damage)),
            _ => (20, None),
        };
        self.attack_value_with_element(
            points,
            ActionAttackCategory::Elemental,
            crate::rules::totem::SOUTH,
            Some(element),
            checked_counter,
        )
    }

    fn attack_value(&self, points: i32, category: ActionAttackCategory, formation: &str) -> i32 {
        self.attack_value_with_element(
            points,
            category,
            formation,
            self.attack_element(formation),
            None,
        )
    }

    fn attack_value_with_element(
        &self,
        points: i32,
        category: ActionAttackCategory,
        formation: &str,
        element: Option<Element>,
        checked_counter: Option<bool>,
    ) -> i32 {
        let protected = self.status_on(self.player, GOLDEN_CICADA_STATUS);
        if self.attack_prevented(self.player) {
            return 0;
        }
        let mut shield = self.shield(self.previous);
        if shield == 0
            && self.status_on(self.previous, crate::rules::dual::PROTECTION)
            && crate::rules::sacred_beast_element(formation).is_none()
        {
            return 0;
        }
        let base_points = points;
        let mut points = points;
        // 泥石轟流先扣盾，再用更新後的局面結算攻擊。
        if formation == crate::rules::tribulation::MUDSLIDE_TORRENT
            && self.view.shields.iter().any(|shield| shield.value > 0)
        {
            shield = (shield - 20).max(0);
            points = 80;
        }
        if let Some(element) = element {
            let previous_element = self
                .view
                .previous_turn_formation
                .as_ref()
                .filter(|previous| &previous.player == self.previous)
                .and_then(|previous| self.attack_element(previous.formation_id.as_deref()?));
            let environment = self.view.environment.filter(|_| {
                self.view
                    .enabled_rule_modules
                    .iter()
                    .any(|module| module.as_str() == FIVE_DIRECTIONS_LEGEND_MODULE_ID)
            });
            let matches_totem = |player| {
                self.view.totems.iter().any(|entry| {
                    &entry.player == player && crate::rules::totem::element(entry.totem) == element
                })
            };
            let ignores_totem = crate::rules::sacred_beast_element(formation).is_some();
            let breakdown = elemental_attack_point_breakdown(
                element,
                points,
                previous_element,
                environment,
                shield > 0,
                !ignores_totem && matches_totem(self.player),
                !ignores_totem && shield == 0 && matches_totem(self.previous),
            );
            points = breakdown.final_amount;
            if checked_counter == Some(true) {
                points = (points + 1) / 2;
            }
            if breakdown.damage_transform == DamageTransform::HealTarget {
                let team = self.team_of(self.previous);
                return self.side(self.previous) * self.health_change(team, points);
            }
            if shield == 0
                && self.state.is_some_and(|state| {
                    crate::rules::jianghu::halves_incoming_damage(
                        state,
                        self.previous,
                        &AttackCategory::Elemental(element),
                    )
                })
            {
                points = (points + 1) / 2;
            }
        }
        if shield > 0 {
            // 防護罩承受整次攻擊，破盾後的剩餘攻擊點數也不扣生命。
            let shield_damage = if category == ActionAttackCategory::Physical {
                points * 2
            } else {
                points
            };
            return self.shield_change(self.previous, shield, (shield - shield_damage).max(0));
        }
        if self.view.rule_version == crate::domain::RuleVersion::Test
            && let Some(state) = self.state
        {
            let incoming = match category {
                ActionAttackCategory::Elemental => element.map(AttackCategory::Elemental),
                ActionAttackCategory::Physical => Some(AttackCategory::Physical),
                ActionAttackCategory::Special => Some(AttackCategory::Special),
            };
            if let Some(incoming) = incoming {
                match hero::incoming_damage_modifier(state, self.previous, &incoming, true) {
                    hero::IncomingDamageModifier::HalfRoundUp => points = (points + 1) / 2,
                    hero::IncomingDamageModifier::Prevent => return 0,
                    hero::IncomingDamageModifier::None => {}
                }
            }
        }
        // 暗置咒符的身分不可用來估分。若有可能遭反制，折減未受保護的攻擊收益。
        if checked_counter.is_none()
            && formation != dual::SKYFALL
            && !protected
            && crate::rules::sacred_beast_element(formation).is_none()
            && self.view.covered_passives.iter().any(|passive| {
                &passive.owner == self.previous
                    && passive.formation_id.as_deref() != Some("empty-city")
            })
            && !(self.view.rule_version == crate::domain::RuleVersion::Test
                && self.state.is_some_and(|state| {
                    hero::windwalking_applies(state, self.player, base_points)
                }))
        {
            let team = self.team_of(self.previous);
            return -self.side(self.previous) * self.health_loss(team, points) * 2 / 3;
        }
        self.damage_to_player(self.previous, points)
    }

    fn attack_points(&self, formation: &str, cards: &[CardInstanceId]) -> Option<i32> {
        let plan = self.attack_plan(formation)?;
        if self.view.rule_version == crate::domain::RuleVersion::Test {
            return preview_attack_points(self.state?, self.player, formation, plan, cards).ok();
        }
        // 規則公式只查自己的選牌和牌面詮釋，以及攻擊目標的公開手牌張數。
        compute_attack_points(
            self.state?,
            self.player,
            &plan.point_formula,
            cards,
            self.previous,
        )
        .ok()
    }

    fn formation_registry(&self) -> &FormationRegistry {
        self.formations.get_or_init(|| {
            crate::rules::official_formation_registry(
                self.view.rule_version,
                &self.view.enabled_rule_modules,
            )
        })
    }

    fn attack_plan(&self, formation: &str) -> Option<&AttackPlanDef> {
        let registry = self.formation_registry();
        match &registry.effect_for(registry.formation(formation)?)?.plan {
            EffectPlan::Attack(plan) => Some(plan),
            EffectPlan::ActiveSpell(_) | EffectPlan::PassiveSpell(_) => None,
        }
    }

    fn attack_element(&self, formation: &str) -> Option<Element> {
        match self.attack_plan(formation)?.category {
            AttackCategory::Elemental(element) => Some(element),
            AttackCategory::Physical | AttackCategory::Special => None,
        }
    }

    fn formation_preparation_value(&self, formation: &str, cards: &[CardInstanceId]) -> i32 {
        use crate::rules::jianghu::{YANG_AURA_STATUS, dancing_yang_adds_draw};

        let aura = if self.status_on(self.player, YANG_AURA_STATUS)
            && let Some(element) = self.attack_element(formation)
        {
            self.yang_aura_value(self.player, Some(element))
                - self.yang_aura_value(self.player, self.elemental_attack_before_reply(self.player))
        } else {
            0
        };
        let draw = if let Some(state) = self.state
            && dancing_yang_adds_draw(state, self.player, formation, cards)
        {
            let kept = (self.hand_size(self.player) as usize).saturating_sub(cards.len());
            let scheduled = state
                .turn_draw_bonus_by_player
                .get(self.player)
                .copied()
                .unwrap_or(0);
            self.extra_draw_value(self.player, kept + scheduled, 1)
        } else {
            0
        };
        aura + draw
    }

    fn cycle_value(&self) -> i32 {
        if self.team_guarded(self.team) || self.team_guarded(self.opponent) {
            return 0;
        }
        let gain = self.hp(self.opponent) - self.hp(self.team);
        if gain >= 0 {
            self.health_change(self.team, gain) + self.health_loss(self.opponent, gain)
        } else {
            -self.health_loss(self.team, -gain) - self.health_change(self.opponent, -gain)
        }
    }

    fn recovery(&self, amount: i32) -> i32 {
        self.health_change(self.team, amount)
    }

    fn ally(&self, player: &PlayerId) -> bool {
        self.view
            .players
            .iter()
            .any(|entry| &entry.id == player && &entry.team == self.team)
    }

    fn shield(&self, player: &PlayerId) -> i32 {
        self.view
            .shields
            .iter()
            .find(|entry| &entry.player == player)
            .map_or(0, |entry| entry.value)
    }

    fn hand_size(&self, player: &PlayerId) -> i32 {
        self.view
            .hands
            .iter()
            .find(|hand| &hand.player == player)
            .map_or(0, |hand| match &hand.cards {
                PublicCardRefs::Known(cards) => cards.len(),
                PublicCardRefs::Hidden { count } => *count,
                PublicCardRefs::PartiallyKnown { cards } => cards.len(),
            }) as i32
    }

    fn level(&self, card: CardInstanceId) -> i32 {
        (self.card_def)(card).1
    }

    fn level_sum(&self, cards: &[CardInstanceId]) -> i32 {
        cards.iter().map(|&card| self.level(card)).sum()
    }

    fn effective_level_sum(&self, cards: &[CardInstanceId]) -> i32 {
        cards
            .iter()
            .map(|&card| {
                self.state
                    .and_then(|state| state.card_level_for(self.player, card))
                    .map_or_else(|| self.level(card), |level| level.value() as i32)
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{CardMoveDelta, CardZone, GameEvent, GameSetup};
    use crate::public_view::{Viewer, state_for};

    #[test]
    fn early_damage_is_worth_more_than_safe_recovery_and_survives_search_scoring() {
        let [player, opponent] = ["p1", "p2"].map(PlayerId::new);
        let mut state =
            GameState::from_setup(&GameSetup::two_player(player.clone(), opponent, 100));
        state.hp[0].hp = 80;
        let decision = Decision {
            player: player.clone(),
            view: state_for(&state, Viewer::Player(player)),
            candidates: Vec::new(),
        };
        let scoring = Scoring::new(&decision, |_| (Element::Fire, 3));
        let progress = scoring.damage_progress();
        assert_eq!(scoring.recovery(10), 10);
        assert_eq!(scoring.damage(10), 30);

        state.hp[1].hp -= 10;
        assert_eq!(progress.score(&state), 20);
        state.hp[0].hp -= 10;
        assert_eq!(progress.score(&state), 0);
        state.hp[0].hp += 10;
        state.hp[1].hp += 10;
        assert_eq!(progress.score(&state), 0);
    }

    #[test]
    fn recovering_life_is_worth_more_inside_the_next_attack_range() {
        let [player, opponent] = ["p1", "p2"].map(PlayerId::new);
        let mut state =
            GameState::from_setup(&GameSetup::two_player(player.clone(), opponent, 100));
        let score = |state: &GameState, threat: bool| {
            let mut view = state_for(state, Viewer::Player(player.clone()));
            if threat {
                view.hands[1].cards =
                    PublicCardRefs::Known((1..=3).map(CardInstanceId::new).collect());
            }
            Scoring::new(
                &Decision {
                    player: player.clone(),
                    view,
                    candidates: Vec::new(),
                },
                |_| (Element::Fire, 3),
            )
            .recovery(10)
        };
        state.hp[0].hp = 60;
        assert_eq!(score(&state, true), 10);
        state.hp[0].hp = 12;
        assert_eq!(score(&state, false), 18);
        assert_eq!(score(&state, true), 50);
        state.hp[0].hp = 100;
        assert_eq!(score(&state, true), 0);
    }

    #[test]
    fn shield_damage_matches_the_value_of_removing_that_shield() {
        let [player, opponent] = ["p1", "p2"].map(PlayerId::new);
        let mut state = GameState::from_setup(&GameSetup::two_player(
            player.clone(),
            opponent.clone(),
            100,
        ));
        state.shields[1].value = 10;
        state.hands[0].cards = vec![CardInstanceId::new(1)];
        let decision = Decision {
            player: player.clone(),
            view: state_for(&state, Viewer::Player(player)),
            candidates: Vec::new(),
        };
        let scoring = Scoring::new(&decision, |_| (Element::Metal, 3));
        assert_eq!(
            scoring.attack_value(5, ActionAttackCategory::Physical, "weapon"),
            scoring.shield_change(&opponent, 10, 0)
        );
        assert!(scoring.shield_value(&opponent, 1) > 0);
    }

    #[test]
    fn replacing_a_charged_spirit_counts_both_the_old_and_new_spirit() {
        let [player, opponent] = ["p1", "p2"].map(PlayerId::new);
        let mut state =
            GameState::from_setup(&GameSetup::two_player(player.clone(), opponent, 100));
        let score = |state: &GameState| {
            let mut view = state_for(state, Viewer::Player(player.clone()));
            view.spirits.push(crate::domain::PlayerSpirit {
                player: player.clone(),
                spirit: SpiritKind::Metal,
                power: 6,
            });
            let decision = Decision {
                player: player.clone(),
                view,
                candidates: Vec::new(),
            };
            let scoring = Scoring::new(&decision, |_| (Element::Metal, 3));
            (
                scoring.summon_value(SpiritKind::Wood),
                scoring.spirit_reserve(&player, SpiritKind::Wood, 2)
                    - scoring.spirit_reserve(&player, SpiritKind::Metal, 6),
            )
        };
        let (healthy, delta) = score(&state);
        assert_eq!(healthy, delta);
        assert!(healthy < 0);
        state.hp[0].hp = 8;
        assert!(score(&state).0 > healthy);
    }

    #[test]
    fn inspection_values_only_new_cards_the_seat_can_still_use() {
        let player = PlayerId::new("p1");
        let target = PlayerId::new("p2");
        let mut state =
            GameState::from_setup(&GameSetup::two_player(player.clone(), target.clone(), 100));
        let cards = (1..=5).map(CardInstanceId::new).collect::<Vec<_>>();
        *state.hand_mut(&target).unwrap() = cards.clone();
        let decision = Decision {
            player: player.clone(),
            view: state_for(&state, Viewer::Player(player.clone())),
            candidates: Vec::new(),
        };
        let value = |knowledge: &HandKnowledge, count| {
            Scoring::new(&decision, |_| (Element::Fire, 3))
                .with_knowledge(knowledge)
                .hand_inspection_value(&target, count)
        };
        let mut knowledge = HandKnowledge::default();
        assert_eq!(value(&knowledge, 5), 10);
        assert_eq!(value(&knowledge, 2), 4);
        knowledge.observe(
            &player,
            &[GameEvent::HandInspected {
                viewer: target.clone(),
                target: target.clone(),
                cards: cards.clone(),
            }],
        );
        assert_eq!(value(&knowledge, 5), 10);
        knowledge.observe(
            &player,
            &[GameEvent::HandInspected {
                viewer: player.clone(),
                target: target.clone(),
                cards: cards[..2].to_vec(),
            }],
        );
        assert_eq!(value(&knowledge, 5), 6);
        assert_eq!(value(&knowledge, 2), 2);
        knowledge.observe(
            &player,
            &[GameEvent::HandInspected {
                viewer: player.clone(),
                target: target.clone(),
                cards: cards.clone(),
            }],
        );
        assert_eq!(value(&knowledge, 5), 0);

        knowledge.observe(
            &player,
            &[GameEvent::CardsDealt {
                player: target.clone(),
                cards: vec![CardInstanceId::new(6)],
            }],
        );
        assert_eq!(value(&knowledge, 5), 0);
        knowledge.observe(
            &player,
            &[GameEvent::CardsMoved {
                card_moves: vec![CardMoveDelta {
                    card: cards[4],
                    from: CardZone::Hand(target.clone()),
                    to: CardZone::Discard,
                }],
            }],
        );
        assert_eq!(value(&knowledge, 5), 2);
        knowledge.observe(
            &player,
            &[GameEvent::CardsMoved {
                card_moves: vec![CardMoveDelta {
                    card: cards[0],
                    from: CardZone::Hand(target.clone()),
                    to: CardZone::DeckTop,
                }],
            }],
        );
        assert_eq!(value(&knowledge, 5), 10);
    }

    #[test]
    fn empty_city_is_a_bluff_and_only_has_value_when_the_next_opponent_can_act() {
        let player = PlayerId::new("p1");
        let target = PlayerId::new("p2");
        let mut state =
            GameState::from_setup(&GameSetup::two_player(player.clone(), target.clone(), 100));
        *state.hand_mut(&target).unwrap() = (1..=5).map(CardInstanceId::new).collect();
        let value = |state: &GameState, id| {
            let decision = Decision {
                player: player.clone(),
                view: state_for(state, Viewer::Player(player.clone())),
                candidates: Vec::new(),
            };
            Scoring::new(&decision, |_| (Element::Fire, 3)).cover_value(id)
        };
        let safe_bluff = value(&state, "empty-city");
        let safe_counter = value(&state, "defense");
        assert!(0 < safe_bluff && safe_bluff < safe_counter);
        state.hp[0].hp = 20;
        assert!(value(&state, "empty-city") > safe_bluff);
        assert!(value(&state, "defense") > safe_counter);
        state.hand_mut(&target).unwrap().clear();
        assert_eq!(value(&state, "empty-city"), 0);
    }
}
