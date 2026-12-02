use super::{Candidate, Decision, HandCountCurve, knowledge::HandKnowledge};
use crate::domain::{
    CardInstanceId, ChainPouchDecision, ChoiceAnswer, Command, DamageTransform, Element,
    FIVE_DIRECTIONS_LEGEND_MODULE_ID, GameState, PlayerId, STAR_MODULE_ID, SecretStrategy,
    SecretStrategyDecision, SecretStrategyEnvironmentOperation, SecretStrategyStarOperation,
    SpiritKind, StatusDuration, StatusOwner, TeamId,
};
use crate::public_view::{
    PublicCardRefs, PublicGameState, PublicPendingChoice, PublicPendingChoicePresentation,
};
use crate::rules::base::attack_resolution::{
    compute_attack_points, elemental_attack_point_breakdown,
};
use crate::rules::pouch::{GOLDEN_CICADA_STATUS, WATCH_FIRE_STATUS};
use crate::rules::{
    ActionAttackCategory, ActionCost, AttackCategory, AttackPlanDef, ConsequenceCertainty,
    DelayedEffect, EffectAmount, EffectFormula, EffectPlan, FormationEffect, FormationRegistry,
    ImmediateEffect, ProfessionAbilityEffect, RuleConsequence, RuleException, SpiritSkillEffect,
};
use std::cell::OnceCell;

mod position;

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

pub(super) struct Scoring<'a, F> {
    view: &'a PublicGameState,
    player: &'a PlayerId,
    previous: &'a PlayerId,
    next: &'a PlayerId,
    team: &'a TeamId,
    opponent: &'a TeamId,
    state: Option<&'a GameState>,
    knowledge: Option<&'a HandKnowledge>,
    hand_curve: HandCountCurve,
    tactical: bool,
    card_def: F,
    formations: OnceCell<FormationRegistry>,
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
            hand_curve: HandCountCurve::default(),
            tactical: false,
            card_def,
            formations: OnceCell::new(),
        }
    }

    pub(super) fn with_state(mut self, state: &'a GameState) -> Self {
        self.state = Some(state);
        self
    }

    pub(super) fn with_knowledge(mut self, knowledge: &'a HandKnowledge) -> Self {
        self.knowledge = Some(knowledge);
        self
    }

    pub(super) fn with_hand_curve(mut self, hand_curve: HandCountCurve) -> Self {
        self.hand_curve = hand_curve;
        self
    }

    pub(super) fn with_tactics(mut self) -> Self {
        self.tactical = true;
        self
    }

    pub(super) fn hand_count_adjustment(&self, before: usize, after: usize) -> i32 {
        self.hand_curve.delta(before, after)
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
            let room = state.hand_limit.saturating_sub(state.base_draw);
            let card_value = CARD_VALUE + 2 * i32::from(hand_size <= 2);
            scheduled.min(room) as i32 * card_value
        })
    }

    pub(super) fn drawn_card_value(&self, card: CardInstanceId) -> (i32, i32) {
        let retained = self.card_cost(&[card]);
        let charge = self
            .state
            .and_then(|state| {
                state.spirit_for(self.player).map(|spirit| {
                    if spirit.power < 6
                        && !crate::rules::pouch::spirit_is_suppressed(state, self.player)
                        && crate::rules::spirit::turn_discard_charges(state, spirit.spirit, card)
                    {
                        Self::spirit_reserve(spirit.power + 1) - Self::spirit_reserve(spirit.power)
                    } else {
                        0
                    }
                })
            })
            .unwrap_or(0);
        (retained, charge - retained)
    }

    pub(super) fn opaque_effect_value(&self, candidate: &Candidate, estimate: i32) -> i32 {
        let retained = match &candidate.command {
            Command::UseSpiritSkill { skill, .. } => self
                .view
                .spirits
                .iter()
                .find(|spirit| &spirit.player == self.player)
                .map_or(0, |spirit| {
                    let cost = crate::rules::spirit::skill_cost(*skill);
                    Self::spirit_reserve(spirit.power)
                        - Self::spirit_reserve(spirit.power.saturating_sub(cost))
                        - 2 * cost as i32
                }),
            Command::TriggerSecretStrategy { decision, .. } => {
                self.pouch_reserve(decision.source_card()) - CARD_VALUE
            }
            _ => 0,
        };
        estimate - retained
    }

    // 靈力越接近高階靈技，留到下一回合的價值越高。
    fn spirit_reserve(power: u32) -> i32 {
        let power = power.min(6) as i32;
        if power == 0 {
            0
        } else {
            14 + 3 * power + 2 * power * power
        }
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
                if self.tactical {
                    // 留牌後是否真的改變下家的回應，交由不同蓋牌樣本上的對手選擇。
                    return 2 * i32::from(self.shield(owner) == 0 && hand >= 2);
                }
                2 * hand.min(4) + 2 * i32::from(self.hp(self.team) <= 20)
            }
            Some(_) => 22,
            None => 12,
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
        self.turn_denial_value(
            player,
            (turns - self.denied_turns(player, "CannotAct")).max(0),
            (turns - self.denied_turns(player, "CannotDraw")).max(0),
        )
    }

    fn damage_to_player(&self, player: &PlayerId, amount: i32) -> i32 {
        if self.ally(player) {
            -3 * amount.min(self.hp(self.team))
                - WIN_VALUE * i32::from(amount >= self.hp(self.team))
        } else {
            self.damage(amount)
        }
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
                    - self.hand_payment(cards)
            }
            Command::ChangeProfession {
                profession, cards, ..
            } => {
                let ability_count = |profession| {
                    crate::rules::profession::effective_ability_ids(
                        &self.view.enabled_rule_modules,
                        profession,
                    )
                    .len() as i32
                };
                let prior = self
                    .view
                    .professions
                    .iter()
                    .find(|entry| &entry.player == self.player)
                    .map_or(0, |entry| ability_count(&entry.profession));
                let gain = ability_count(profession) - prior;
                if gain > 0 {
                    16 + 9 * gain.min(3) - self.hand_payment(cards)
                } else {
                    -self.hand_payment(cards)
                }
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
                        self.formation_value(*effect, cards, formation)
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
                    ActionCost::SpendSpiritPower { amount } => -(*amount as i32) * 2,
                    ActionCost::LoseHp { amount } if self.hp(self.team) <= *amount => -WIN_VALUE,
                    ActionCost::LoseHp { amount } => -3 * amount,
                    // 選用棄牌與它換到的迴響在延遲收益一起估值。
                    ActionCost::OptionalDiscardByPrintedElement { .. } => 0,
                    ActionCost::ConsumePouch => -CARD_VALUE,
                },
                RuleConsequence::DelayedEffect {
                    certainty, effect, ..
                } => match effect {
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
    ) -> i32 {
        use FormationEffect::*;
        match effect {
            TotemAzureHorn
            | TotemWhiteFang
            | TotemVermilionFeather
            | TotemBlackShell
            | TotemYellowScales => 28,
            DragonSearch | DrawCards => 2 * CARD_VALUE,
            CoverCounter => self.cover_value(formation),
            CopyPreviousTurnFormation => {
                self.view
                    .previous_turn_formation
                    .as_ref()
                    .map_or(0, |previous| match previous.formation_id.as_deref() {
                        Some("empty-city") => 0,
                        Some(_) | None => 25,
                    })
            }
            PerformResidualAndSelectedResonance => 25,
            RecoverHp => self.recovery(self.level_sum(cards)),
            ReturnTeamHp => self.recovery(20),
            ReduceShield => self.shield(self.previous).min(20),
            InspectHand => self.inspection_formation_value(formation),
            CreateShield => {
                let shield = self.shield(self.player);
                let gain = (4 * self.level_sum(cards) - shield).max(0);
                gain + if self.tactical && shield == 0 && gain > 0 {
                    2 * (self.incoming_pressure() - self.hp(self.team) + 6).clamp(0, 14)
                } else {
                    0
                }
            }
            SwapTeamHp => 3 * (self.hp(self.opponent) - self.hp(self.team)),
            SummonSpirit => {
                if self
                    .view
                    .spirits
                    .iter()
                    .any(|spirit| &spirit.player == self.player)
                {
                    12
                } else {
                    32
                }
            }
            ClearEnvironment => -self.environment_balance(self.view.environment),
            DamagePreviousTeamByLevelSumTimes { multiplier } => {
                self.damage(self.level_sum(cards) * multiplier as i32)
            }
            HalvePreviousTeamHp => self.damage(self.hp(self.opponent) / 2),
            DamageNextTeamAndTakeHighestLevelHandCard { damage } => {
                self.damage_to_player(self.next, damage as i32)
                    + self.inspect_effect_value(self.next, usize::MAX)
                    + if self.hand_size(self.next) > 0 {
                        let own =
                            (self.hand_size(self.player) as usize).saturating_sub(cards.len());
                        let target = self.hand_size(self.next) as usize;
                        let target_sign = if self.ally(self.next) { 1 } else { -1 };
                        CARD_VALUE * if self.ally(self.next) { 0 } else { 2 }
                            + self.hand_curve.delta(own, own + 1)
                            + target_sign * self.hand_curve.delta(target, target - 1)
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
            GainDivineCalculationProtection => 30,
            PoisonNextPlayer { duration_turns } => 12 * duration_turns as i32,
            DamageNextTeamAndPoisonNextPlayer {
                damage,
                duration_turns,
            } => self.damage(damage as i32) + 12 * duration_turns as i32,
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
                16 * self
                    .view
                    .spirits
                    .iter()
                    .map(|spirit| if self.ally(&spirit.player) { -1 } else { 1 })
                    .sum::<i32>()
            }
            BreakStars => 12 * (self.star_count(self.opponent) - self.star_count(self.team)),
            DamageEachTeamBy15 => {
                if self.hp(self.team) <= 15 {
                    -WIN_VALUE
                } else {
                    self.damage(15) - 45
                }
            }
            ApplyGaleRain => 10,
            ReduceEveryShieldBy20 => self
                .view
                .shields
                .iter()
                .map(|shield| {
                    if self.ally(&shield.player) {
                        -shield.value.min(20)
                    } else {
                        shield.value.min(20)
                    }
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
            IncreaseTurnDraw { amount } => CARD_VALUE * amount as i32,
            DrawThreeThenChooseOne | DrawTwoThenReturnOne | RevealDeckTopAndChooseDiscard => {
                CARD_VALUE + 6
            }
            CreateVirtualFormationCard { .. } => 14,
            ApplyYangAura | PrepareMeteorEffect => 22,
            PrepareFormationDrawBonus
            | PrepareCardWithLevelBonus { .. }
            | PrepareCardAtDeclaredLevel => 12,
            RetrievePreviousPlayerDiscardForProfessionUse | RetrievePreviousPlayerDiscard => 12,
            ApplyShuffleRecovery => self.recovery(12),
        }
    }

    fn spirit_value(&self, effect: SpiritSkillEffect, cards: &[CardInstanceId]) -> i32 {
        use SpiritSkillEffect::*;
        match effect {
            DamagePreviousTeam { amount } => self.damage(amount as i32),
            RecoverOwnTeam { amount } => self.recovery(amount as i32),
            DiscardSelectedCardAndIncreaseTurnDraw { amount } | IncreaseTurnDraw { amount } => {
                CARD_VALUE * amount as i32
            }
            InterpretSelectedCardLevel => {
                if cards.is_empty() {
                    0
                } else {
                    13
                }
            }
            ProtectNextPlayerFromAttack => {
                if self.ally(self.next) {
                    0
                } else {
                    16
                }
            }
            SetOwnShield { amount } => ((amount as i32 - self.shield(self.player)).max(0) * 2) / 3,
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
            SecretStrategyDecision::NoInput { strategy, .. } => match strategy {
                SecretStrategy::GoldenCicada | SecretStrategy::WatchTheFire => 17,
                SecretStrategy::StealTheBeam => 5 * self.hand_size(self.player),
                SecretStrategy::MuddyWaters => 3 * CARD_VALUE,
                SecretStrategy::ReturnSoul => {
                    if self
                        .view
                        .spirits
                        .iter()
                        .any(|spirit| &spirit.player == self.player)
                    {
                        5
                    } else {
                        33
                    }
                }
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
        if self.state.is_some_and(|state| {
            crate::rules::hero::target_ignores_disruptive_spell(state, self.player, formation)
                .unwrap_or(false)
        }) {
            return 0;
        }
        let next = self.next;
        let loss = |target, count: i32, value| {
            let sign = if self.ally(target) { -1 } else { 1 };
            let before = self.hand_size(target);
            let lost = count.min(before);
            sign * (value * lost
                - self
                    .hand_curve
                    .delta(before as usize, (before - lost) as usize))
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
                        let size = cards.len().saturating_sub(spent.len());
                        self.card_cost(&[card])
                            - self.hand_curve.delta(size, size.saturating_sub(1))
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
                Some(Reason::TurnDrawDiscard) => cards
                    .iter()
                    .map(|&card| self.drawn_card_value(card).1)
                    .sum(),
                Some(Reason::EarthRendingCard) => -self.level_sum(cards),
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
        let remaining = self.hp(self.opponent);
        3 * amount.min(remaining)
            + if amount > 0 && amount >= remaining {
                WIN_VALUE
            } else {
                0
            }
    }

    fn attack_value(&self, points: i32, category: ActionAttackCategory, formation: &str) -> i32 {
        let protected = self.status_on(self.player, GOLDEN_CICADA_STATUS);
        if self.status_on(self.player, "SpiritStoneShield")
            || (!protected && self.status_on(self.player, WATCH_FIRE_STATUS))
        {
            return 0;
        }
        let mut shield = self.shield(self.previous);
        let mut points = points;
        // 泥石轟流先扣盾，再用更新後的局面結算攻擊。
        if formation == crate::rules::tribulation::MUDSLIDE_TORRENT
            && self.view.shields.iter().any(|shield| shield.value > 0)
        {
            shield = (shield - 20).max(0);
            points = 80;
        }
        if let Some(element) = self.attack_element(formation) {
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
            if breakdown.damage_transform == DamageTransform::HealTarget {
                return -3 * points;
            }
        }
        if shield > 0 {
            // 防護罩承受整次攻擊，破盾後的剩餘攻擊點數也不扣生命。
            let shield_damage = if category == ActionAttackCategory::Physical {
                points * 2
            } else {
                points
            };
            return 4 * shield_damage.min(shield);
        }
        // 暗置咒符的身分不可用來估分。若有可能遭反制，折減未受保護的攻擊收益。
        if !protected
            && crate::rules::sacred_beast_element(formation).is_none()
            && self.view.covered_passives.iter().any(|passive| {
                &passive.owner == self.previous
                    && passive.formation_id.as_deref() != Some("empty-city")
            })
        {
            return 2 * points.min(self.hp(self.opponent));
        }
        self.damage(points)
    }

    fn attack_points(&self, formation: &str, cards: &[CardInstanceId]) -> Option<i32> {
        let plan = self.attack_plan(formation)?;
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

    fn attack_plan(&self, formation: &str) -> Option<&AttackPlanDef> {
        let registry = self.formations.get_or_init(|| {
            crate::rules::official_formation_registry(&self.view.enabled_rule_modules)
        });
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

    fn incoming_pressure(&self) -> i32 {
        if self.ally(self.next) || self.status_on(self.next, "CannotAct") {
            return 0;
        }
        let Some(hand) = self
            .view
            .hands
            .iter()
            .find(|hand| &hand.player == self.next)
        else {
            return 0;
        };
        let (cards, unknown) = self.known_cards(self.next, &hand.cards);
        let best = cards
            .iter()
            .map(|&card| self.level(card) + 4)
            .max()
            .unwrap_or(0);
        let combo = self.hand_options(self.next, &cards);
        best.max(7 * i32::from(unknown > 0)) + combo + 2 * (unknown - 1).max(0)
    }

    fn recovery(&self, amount: i32) -> i32 {
        let hp = self.hp(self.team);
        let initial = self
            .view
            .initial_hp
            .iter()
            .find(|entry| &entry.team == self.team)
            .map_or(hp, |entry| entry.hp);
        let recovered = amount.min((initial - hp).max(0));
        let safety = if self.tactical && self.shield(self.player) == 0 && recovered > 0 {
            let pressure = self.incoming_pressure();
            2 * i32::from(hp <= pressure && hp + recovered > pressure) * recovered.min(8)
        } else {
            0
        };
        recovered + if hp < initial / 2 { recovered } else { 0 } + safety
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

    fn card_cost(&self, cards: &[CardInstanceId]) -> i32 {
        self.level_sum(cards) + 3 * cards.len() as i32
    }

    fn hand_payment(&self, cards: &[CardInstanceId]) -> i32 {
        let before = self.hand_size(self.player) as usize;
        let options = match (
            self.tactical,
            self.view
                .hands
                .iter()
                .find(|hand| &hand.player == self.player),
        ) {
            (true, Some(hand)) => {
                let (held, _) = self.known_cards(self.player, &hand.cards);
                let kept = held
                    .iter()
                    .copied()
                    .filter(|card| !cards.contains(card))
                    .collect::<Vec<_>>();
                self.hand_options(self.player, &held) - self.hand_options(self.player, &kept)
            }
            _ => 0,
        };
        self.card_cost(cards) + options
            - self
                .hand_curve
                .delta(before, before.saturating_sub(cards.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{CardMoveDelta, CardZone, GameEvent, GameSetup};
    use crate::public_view::{Viewer, state_for};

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
            Scoring::new(&decision, |_| (Element::Fire, 3)).formation_value(
                FormationEffect::CoverCounter,
                &[],
                id,
            )
        };
        assert_eq!(value(&state, "empty-city"), 8);
        assert_eq!(value(&state, "defense"), 22);
        state.hp[0].hp = 20;
        assert_eq!(value(&state, "empty-city"), 10);
        state.hand_mut(&target).unwrap().clear();
        assert_eq!(value(&state, "empty-city"), 0);
    }
}
