use super::{Candidate, Decision};
use crate::domain::{
    CardInstanceId, ChainPouchDecision, ChoiceAnswer, Command, DamageTransform, Element,
    FIVE_DIRECTIONS_LEGEND_MODULE_ID, PlayerId, STAR_MODULE_ID, SecretStrategy,
    SecretStrategyDecision, SecretStrategyEnvironmentOperation, SecretStrategyStarOperation,
    StatusOwner, TeamId,
};
use crate::public_view::{
    PublicCardRefs, PublicGameState, PublicPendingChoice, PublicPendingChoicePresentation,
};
use crate::rules::{
    ActionAttackCategory, ActionCost, AttackCategory, ConsequenceCertainty, EffectAmount,
    EffectFormula, EffectPlan, FormationEffect, FormationRegistry, ImmediateEffect,
    MainPhaseCommandRole, ProfessionAbilityEffect, RuleConsequence, SpiritSkillEffect,
};
use std::cell::OnceCell;

const WIN_VALUE: i32 = 10_000;
const ACTIVE_EFFECT_PRIORITY: i32 = 1_000;
const CARD_VALUE: i32 = 8;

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
        Self {
            view,
            player,
            previous,
            next,
            team: team_for(player),
            opponent: team_for(previous),
            card_def,
            formations: OnceCell::new(),
        }
    }

    pub(super) fn candidate(&self, candidate: &Candidate) -> i32 {
        let value = match &candidate.command {
            Command::ChooseInitialPouch { card, .. } => self.pouch_value(*card),
            Command::AnswerChoice { answer, .. } => self.answer_value(answer),
            Command::PerformFormation {
                formation_id,
                cards,
                ..
            } => {
                self.consequences(candidate, cards, formation_id)
                    + self.summoning_star_value(formation_id)
                    - self.card_cost(cards)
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
                    16 + 9 * gain.min(3) - self.card_cost(cards)
                } else {
                    -self.card_cost(cards)
                }
            }
            Command::ActivateProfessionAbility { cards, .. } => {
                self.consequences(candidate, cards, "")
            }
            Command::UseSpiritSkill { selected_card, .. } => {
                self.consequences(candidate, selected_card.as_slice(), "")
            }
            Command::TriggerSecretStrategy { decision, .. } => {
                self.strategy_value(decision) - CARD_VALUE
            }
            Command::RetrievePreviousTurnDiscard { .. } => self.consequences(candidate, &[], ""),
            _ => 0,
        };

        // 有收益的主動效果可先使用，之後通常仍能施展陣法。能立即結束對局的招式則優先。
        if candidate.role == Some(MainPhaseCommandRole::ActiveEffect)
            && (1..WIN_VALUE / 2).contains(&value)
        {
            ACTIVE_EFFECT_PRIORITY + value
        } else {
            value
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
                        let points = match points {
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
                        };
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
                    ImmediateEffect::TriggerSecretStrategy { .. } => 0,
                },
                RuleConsequence::Cost { cost, .. } => match cost {
                    ActionCost::DiscardSelectedCards => -self.card_cost(cards),
                    ActionCost::SpendSpiritPower { amount } => -(*amount as i32) * 2,
                    ActionCost::LoseHp { amount } if self.hp(self.team) <= *amount => -WIN_VALUE,
                    ActionCost::LoseHp { amount } => -3 * amount,
                    ActionCost::OptionalDiscardByPrintedElement { .. }
                    | ActionCost::ConsumePouch => 0,
                },
                RuleConsequence::DelayedEffect { certainty, .. } => match certainty {
                    ConsequenceCertainty::Scheduled => 14,
                    _ => 5,
                },
                RuleConsequence::TrustedRandomness {
                    operation: crate::rules::TrustedRandomness::SelectHiddenHandCards { count },
                    ..
                } => CARD_VALUE * (*count as i32).min(self.hand_size(self.next)),
                _ => 0,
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
            CoverCounter => {
                if self
                    .view
                    .covered_passives
                    .iter()
                    .any(|passive| &passive.owner == self.player)
                {
                    8
                } else {
                    22
                }
            }
            CopyPreviousTurnFormation | PerformResidualAndSelectedResonance => 25,
            RecoverHp => self.recovery(self.level_sum(cards)),
            ReturnTeamHp => self.recovery(20),
            ReduceShield => self.shield(self.previous).min(20),
            InspectHand => 2 * self.hand_size(self.next),
            CreateShield => (4 * self.level_sum(cards) - self.shield(self.player)).max(0),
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
            ClearEnvironment => {
                if self.view.environment.is_some() {
                    8
                } else {
                    0
                }
            }
            DamagePreviousTeamByLevelSumTimes { multiplier } => {
                self.damage(self.level_sum(cards) * multiplier as i32)
            }
            HalvePreviousTeamHp => self.damage(self.hp(self.opponent) / 2),
            DamageNextTeamAndTakeHighestLevelHandCard { damage } => {
                self.damage(damage as i32)
                    + if self.hand_size(self.next) > 0 {
                        CARD_VALUE * 2
                    } else {
                        0
                    }
            }
            PerformAllFiveResonanceEffects => 54,
            PreventOtherPlayersFromActingOrDrawing { duration_turns } => 28 * duration_turns as i32,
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
                3 * (count as i32).min(self.hand_size(self.next))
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
                _ => 0,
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
            } => {
                if self.view.environment.is_some() {
                    9
                } else {
                    0
                }
            }
            SecretStrategyDecision::Environment {
                operation: SecretStrategyEnvironmentOperation::TransferByDiscard { card },
                ..
            } => self.environment_value((self.card_def)(*card).0) - self.card_cost(&[*card]),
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
                        - self.card_cost(cards)
                }
                Some(Reason::TurnDrawDiscard | Reason::EarthRendingCard) => -self.level_sum(cards),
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
            SPLIT_EARTH => 15 + self.hand_size(self.next),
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
        if self
            .view
            .team_stars
            .iter()
            .any(|entry| &entry.team == self.team && entry.star == star)
        {
            0
        } else {
            15 + 5 * self.star_count(self.team)
        }
    }

    fn star_count(&self, team: &TeamId) -> i32 {
        self.view
            .team_stars
            .iter()
            .filter(|entry| &entry.team == team)
            .count() as i32
    }

    fn environment_value(&self, element: Element) -> i32 {
        if self.view.environment == Some(element) {
            return 0;
        }
        self.view
            .hands
            .iter()
            .find(|hand| &hand.player == self.player)
            .and_then(|hand| match &hand.cards {
                PublicCardRefs::Known(cards) => Some(cards),
                _ => None,
            })
            .map_or(0, |cards| {
                4 * cards
                    .iter()
                    .filter(|&&card| (self.card_def)(card).0 == element)
                    .count() as i32
            })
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
        if self.view.statuses.iter().any(|status| {
            matches!(&status.owner, StatusOwner::Player(player) if player == self.player)
                && matches!(
                    status.kind.as_str(),
                    "SpiritStoneShield" | crate::rules::pouch::WATCH_FIRE_STATUS
                )
        }) {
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
            let breakdown = crate::rules::base::attack_resolution::elemental_attack_point_breakdown(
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
        self.damage(points)
    }

    fn attack_element(&self, formation: &str) -> Option<Element> {
        let registry = self.formations.get_or_init(|| {
            crate::rules::official_formation_registry(&self.view.enabled_rule_modules)
        });
        match &registry.effect_for(registry.formation(formation)?)?.plan {
            EffectPlan::Attack(plan) => match plan.category {
                AttackCategory::Elemental(element) => Some(element),
                AttackCategory::Physical | AttackCategory::Special => None,
            },
            EffectPlan::ActiveSpell(_) | EffectPlan::PassiveSpell(_) => None,
        }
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
        recovered + if hp < initial / 2 { recovered } else { 0 }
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
}
