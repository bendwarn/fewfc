use super::super::{TacticalScores, TacticalWeights};
use super::{Scoring, WATCH_FIRE_STATUS};
use crate::domain::{
    CardInstanceId, DamageTransform, Element, GameOutcome, GameStatus, JianghuStateKind, Phase,
    PlayerId, ProfessionId, StatusOwner,
};
use crate::public_view::{PublicCardInterpretation, PublicCardRefs};
use crate::rules::base::attack_resolution::elemental_attack_point_breakdown;
use crate::rules::jianghu::YANG_AURA_STATUS;
use crate::rules::pouch::{LURE_PLAYER_STATUS, LURE_SPIRIT_STATUS};

// 看不到牌面時，以三級牌的基礎價值估計。
pub(super) const UNKNOWN_CARD_VALUE: i32 = 3;

pub(super) struct ProfessionAssets {
    abilities: i32,
    pub(super) formations: Vec<crate::rules::FormationDef>,
    progressions: i32,
}

impl ProfessionAssets {
    fn value(&self, reserve: i32) -> i32 {
        let membership =
            |low, high| 100 * reserve.clamp(low, high).saturating_sub(low) / (high - low);
        let urgent = 100 - membership(10, 45);
        let growth = membership(55, 85);
        let balanced = 100 - urgent - growth;
        // 危急局面折減後續機會，生命充足時提高陣法與升階的投資價值。
        // 每回合只有一次主行動。每招基準分相同，取平均等同只計一招。
        let formations =
            i32::from(!self.formations.is_empty()) * (3 * urgent + 5 * balanced + 7 * growth);
        let progressions = self.progressions * (urgent + 3 * balanced + 5 * growth);
        let value = 7 * self.abilities + (formations + progressions + 50) / 100;
        value + 13 * i32::from(value > 0)
    }
}

impl<F: Fn(CardInstanceId) -> (Element, i32)> Scoring<'_, F> {
    pub(in crate::application::computer_player) fn position_value(&self) -> i32 {
        if let GameStatus::Finished { conclusion } = &self.view.status {
            return match &conclusion.outcome {
                GameOutcome::Winner(team) if team == self.team => super::WIN_VALUE,
                GameOutcome::Winner(_) => -super::WIN_VALUE,
                GameOutcome::Draw => 0,
            };
        }
        self.board_value()
    }

    pub(super) fn board_value(&self) -> i32 {
        self.tactical_scores().total()
    }

    pub(in crate::application::computer_player) fn tactical_weights(&self) -> TacticalWeights {
        let threat = self.incoming_attack(self.player);
        let unshielded_threat = if self.shield(self.player) > 0 {
            0
        } else {
            threat
        };
        let reserve = ((i64::from(self.hp(self.team)) - i64::from(unshielded_threat)) * 100
            / i64::from(self.hp_cap(self.team).max(1)))
        .clamp(0, 100) as i32;
        let damage = crate::rules::jianghu::poison_damage_per_turn(self.profession_of(self.player));
        let next_poison_tick_lethal = !self.ally(self.next)
            && self.poison_turns(self.next) > 0
            && !(self.status_on(self.next, WATCH_FIRE_STATUS)
                && !self.status_on(self.next, super::GOLDEN_CICADA_STATUS))
            && !self.view.spirits.iter().any(|spirit| {
                spirit.spirit == crate::domain::SpiritKind::Wood
                    && spirit.power == 6
                    && !self.ally(&spirit.player)
                    && !self.status_on(&spirit.player, LURE_SPIRIT_STATUS)
            })
            && self.hp(self.opponent) <= damage;
        TacticalWeights::new(
            reserve,
            self.hand_size(self.player),
            next_poison_tick_lethal,
        )
    }

    pub(in crate::application::computer_player) fn tactical_scores(&self) -> TacticalScores {
        // 座次、階段、上回合事實與待選擇事項用來決定可用效果。
        // 選擇與隨機性本身由搜尋結算，公開的持續資源在下列各項計分。
        let initiative = self
            .view
            .current_player
            .as_ref()
            .filter(|player| {
                matches!(self.view.phase, Phase::TurnStart | Phase::ActiveEffects)
                    && !self.status_on(player, "CannotAct")
                    && self.view.pending_choice.is_none()
            })
            .map_or(0, |player| 3 * self.side(player));
        let mut scores = self.material();
        scores.survival += self.health_value(self.team, self.hp(self.team));
        scores.pressure -= self.health_value(self.opponent, self.hp(self.opponent));
        for poison in self
            .view
            .jianghu_states
            .iter()
            .filter(|effect| effect.kind == JianghuStateKind::Poison)
        {
            let pressure = self.poison_pressure(&poison.owner, poison.remaining_turns);
            if self.ally(&poison.owner) {
                scores.survival -= pressure;
            } else {
                scores.pressure += pressure;
            }
        }
        scores.hand += self.remembered_hand_value();
        scores.investment += self.stars_and_totems();
        scores.tempo = initiative
            + self.ongoing_turn_denial()
            + self.status_effects()
            + self.prepared_effects()
            + self.delayed_effects()
            + self.environment_balance(self.view.environment);
        scores
    }

    pub(super) fn side(&self, player: &PlayerId) -> i32 {
        if self.ally(player) { 1 } else { -1 }
    }

    pub(super) fn next_after(&self, player: &PlayerId) -> &PlayerId {
        let order = &self.view.turn_order;
        let index = order.iter().position(|id| id == player).unwrap();
        &order[(index + 1) % order.len()]
    }

    pub(super) fn previous_before(&self, player: &PlayerId) -> &PlayerId {
        let order = &self.view.turn_order;
        let index = order.iter().position(|seat| seat == player).unwrap();
        &order[(index + order.len() - 1) % order.len()]
    }

    pub(super) fn profession_value(&self, owner: &PlayerId, id: &ProfessionId) -> i32 {
        self.profession_value_with_hand(owner, id, &self.visible_hand(owner).0)
    }

    pub(super) fn profession_value_with_hand(
        &self,
        owner: &PlayerId,
        id: &ProfessionId,
        hand: &[CardInstanceId],
    ) -> i32 {
        let assets = self.assets_for(id);
        let team = self.team_of(owner);
        let threat = self.incoming_attack(owner);
        let hp = self.hp(team).saturating_add(self.shield(owner).min(threat));
        let reserve = (hp - 2 * threat).saturating_mul(100) / self.hp_cap(team).max(1);
        assets.value(reserve) + self.profession_opportunity(owner, id, hand, reserve)
    }

    pub(super) fn assets_for(&self, id: &ProfessionId) -> std::rc::Rc<ProfessionAssets> {
        self.profession_assets
            .borrow_mut()
            .entry(id.clone())
            .or_insert_with(|| {
                let modules = &self.view.enabled_rule_modules;
                let catalog =
                    crate::rules::profession::catalog_for_version(modules, self.view.rule_version);
                std::rc::Rc::new(ProfessionAssets {
                    abilities: if crate::rules::hero::is_first_tier(id) {
                        // 五個一階學派的專精是不同打法，依局面計價。
                        2
                    } else {
                        crate::rules::profession::effective_ability_ids_in_catalog(&catalog, id)
                            .len() as i32
                    },
                    formations: crate::rules::profession::profession_formations(
                        self.view.rule_version,
                        modules,
                        id,
                    ),
                    progressions: crate::rules::profession::progression_count(&catalog, id) as i32,
                })
            })
            .clone()
    }

    fn material(&self) -> TacticalScores {
        let hands = self
            .view
            .hands
            .iter()
            .map(|hand| {
                let (known, unknown) = self.known_cards(&hand.player, &hand.cards);
                self.side(&hand.player)
                    * (self.hand_value(&hand.player, &known)
                        + self.unknown_hand_value(unknown as usize))
            })
            .sum::<i32>();
        let pouches = self
            .view
            .pouches
            .iter()
            .map(|pouch| {
                self.side(&pouch.owner) * pouch.card.map_or(16, |card| self.pouch_reserve(card))
            })
            .sum::<i32>();
        let spirits = self
            .view
            .spirits
            .iter()
            .map(|spirit| {
                self.side(&spirit.player)
                    * self.spirit_reserve(&spirit.player, spirit.spirit, spirit.power)
            })
            .sum::<i32>();
        let professions = self
            .view
            .professions
            .iter()
            .map(|entry| {
                self.side(&entry.player) * self.profession_value(&entry.player, &entry.profession)
            })
            .sum::<i32>();
        let limited = self
            .view
            .limited_uses
            .iter()
            .map(|usage| self.side(&usage.owner) * 4 * usage.remaining as i32)
            .sum::<i32>();
        let mut scores = TacticalScores {
            hand: hands + self.draw_supply(),
            investment: pouches + spirits + professions + limited
                - self.double_spirit_risk(&self.view.spirits),
            ..TacticalScores::default()
        };
        for shield in &self.view.shields {
            let value = self.shield_change(&shield.player, 0, shield.value);
            if self.ally(&shield.player) {
                scores.survival += value;
            } else {
                scores.pressure += value;
            }
        }
        scores
    }

    pub(super) fn known_cards(
        &self,
        player: &PlayerId,
        refs: &PublicCardRefs,
    ) -> (Vec<CardInstanceId>, i32) {
        let (mut visible, count) = match refs {
            PublicCardRefs::Known(cards) => return (cards.clone(), 0),
            PublicCardRefs::Hidden { count } => (Vec::new(), *count),
            PublicCardRefs::PartiallyKnown { cards } => {
                (cards.iter().flatten().copied().collect(), cards.len())
            }
        };
        if let Some(knowledge) = self.knowledge {
            visible.extend(knowledge.additional_cards(player, refs));
        }
        let unknown = count.saturating_sub(visible.len()) as i32;
        (visible, unknown)
    }

    fn draw_supply(&self) -> i32 {
        let Some(state) = self.state else { return 0 };
        self.view
            .hands
            .iter()
            .map(|hand| {
                let player = &hand.player;
                let size = self.hand_size(player) as usize;
                let bonus = self.player_draw_bonus_value(player, size);
                let personal_deck = self
                    .view
                    .player_decks
                    .iter()
                    .find(|pile| &pile.player == player);
                let supply = if let Some(deck) = personal_deck {
                    let count = match &deck.cards {
                        PublicCardRefs::Known(cards) => cards.len(),
                        PublicCardRefs::PartiallyKnown { cards } => cards.len(),
                        PublicCardRefs::Hidden { count } => *count,
                    };
                    count
                        + self
                            .view
                            .player_discards
                            .iter()
                            .find(|pile| &pile.player == player)
                            .map_or(0, |pile| pile.cards.len())
                } else {
                    self.view.deck_count + self.view.discard.len()
                };
                // 牌堆與棄牌堆都能供抽牌。只扣短缺，避免把即時可用的手牌和未抽的牌等價。
                let demand = if self.status_on(player, "CannotDraw") {
                    0
                } else {
                    state.base_draw + 1
                };
                self.side(player) * (bonus - 3 * demand.saturating_sub(supply) as i32)
            })
            .sum()
    }

    fn prepared_effects(&self) -> i32 {
        let covers = self
            .view
            .covered_passives
            .iter()
            .map(|cover| {
                self.side(&cover.owner)
                    * self.cover_threat(&cover.owner, cover.formation_id.as_deref())
            })
            .sum::<i32>();
        let counters = self
            .view
            .counter_effects
            .iter()
            .map(|counter| {
                let value = if self.hand_size(self.next_after(&counter.owner)) > 0
                    && !self.status_on(self.next_after(&counter.owner), "CannotAct")
                {
                    14
                } else {
                    0
                };
                self.side(&counter.owner) * value
            })
            .sum::<i32>();
        let interpretations = self
            .view
            .card_interpretations
            .iter()
            .map(|interpretation| {
                let (owner, card, level) = match interpretation {
                    PublicCardInterpretation::ProfessionAbility {
                        player,
                        card,
                        level,
                        ..
                    }
                    | PublicCardInterpretation::SpiritSkill {
                        player,
                        card,
                        level,
                        ..
                    } => (player, card, *level),
                };
                let printed = card.map_or(3, |card| self.level(card));
                self.side(owner) * (level as i32 - printed)
            })
            .sum::<i32>();
        let obligations = self
            .view
            .confluence_card_obligations
            .iter()
            .map(|obligation| {
                let other_cards = (self.hand_size(&obligation.owner) - 1).clamp(0, 3);
                -self.side(&obligation.owner)
                    * other_cards
                    * if obligation.allow_profession_formation {
                        1
                    } else {
                        2
                    }
            })
            .sum::<i32>();
        covers + counters + interpretations + obligations
    }

    fn delayed_effects(&self) -> i32 {
        let echoes = self
            .view
            .scheduled_echoes
            .iter()
            .map(|echo| {
                self.side(&echo.player)
                    * if &echo.player == self.player {
                        self.echo_value(&echo.melody_id)
                    } else {
                        use crate::rules::echo::*;
                        match echo.melody_id.as_str() {
                            WAR_FIRE => 22,
                            FALLING_WOOD => {
                                let team = &self
                                    .view
                                    .players
                                    .iter()
                                    .find(|seat| seat.id == echo.player)
                                    .unwrap()
                                    .team;
                                (self.hp_cap(team) - self.hp(team)).clamp(0, 15)
                            }
                            FLOWING_WATER | RINGING_METAL | SPLIT_EARTH | PURE_FIRE => 8,
                            PLANT_EARTH => 18,
                            _ => 0,
                        }
                    }
            })
            .sum::<i32>();
        let plant_earth = self
            .view
            .scheduled_plant_earth
            .iter()
            .map(|echo| self.side(&echo.player) * 18)
            .sum::<i32>();
        let flow = self
            .view
            .flow_states
            .iter()
            .map(|flow| self.side(&flow.player) * 4 * flow.layers.min(3) as i32)
            .sum::<i32>();
        let suppression = self
            .view
            .formation_suppressions
            .iter()
            .filter(|entry| entry.expires_on_turn_number >= self.view.turn_number)
            .map(|entry| -self.side(&entry.target) * self.hand_size(&entry.target).clamp(0, 4))
            .sum::<i32>();
        echoes + plant_earth + flow + suppression
    }

    fn status_effects(&self) -> i32 {
        let jianghu = self
            .view
            .jianghu_states
            .iter()
            .map(|effect| {
                self.side(&effect.owner)
                    * match effect.kind {
                        JianghuStateKind::Poison => 0,
                        JianghuStateKind::SnowTreading => 8,
                        JianghuStateKind::ThousandBlades => 10,
                    }
            })
            .sum::<i32>();
        let active = self
            .view
            .statuses
            .iter()
            .map(|status| {
                let StatusOwner::Player(owner) = &status.owner else {
                    return 0;
                };
                let hand = self.hand_size(owner);
                self.side(owner)
                    * match status.kind.as_str() {
                        "DivineCalculation" => 16,
                        "GaleRain" => -6,
                        crate::rules::dual::PROTECTION => self.sword_value(owner),
                        crate::rules::dual::DRAW_PENALTY if owner == self.player => {
                            self.draw_adjustment(0, -1)
                        }
                        "JianghuFanBeyondHeaven"
                            if self.view.rule_version == crate::domain::RuleVersion::Test =>
                        {
                            if self.status_on(owner, crate::rules::dual::PROTECTION) {
                                0
                            } else {
                                self.side(owner) * self.delayed_fan_pressure(owner)
                            }
                        }
                        "JianghuFanBeyondHeaven" => -(status.value.unwrap_or(20).max(0) * 3 / 2),
                        YANG_AURA_STATUS => {
                            self.yang_aura_value(owner, self.elemental_attack_before_reply(owner))
                        }
                        "JianghuMeteor" => 3 * hand.min(3),
                        super::GOLDEN_CICADA_STATUS => {
                            let incoming = self
                                .view
                                .covered_passives
                                .iter()
                                .any(|cover| self.next_after(&cover.owner) == owner);
                            if incoming || self.status_on(owner, WATCH_FIRE_STATUS) {
                                8
                            } else {
                                0
                            }
                        }
                        LURE_PLAYER_STATUS
                            if self
                                .view
                                .professions
                                .iter()
                                .any(|entry| &entry.player == owner) =>
                        {
                            -12
                        }
                        LURE_SPIRIT_STATUS
                            if self.view.spirits.iter().any(|entry| &entry.player == owner) =>
                        {
                            -14
                        }
                        "CannotChangeProfession" if hand > 0 => -4,
                        // 石盾及觀火可能重疊，稍後依玩家只扣一次。
                        _ => 0,
                    }
            })
            .sum::<i32>();
        let prevented = self
            .view
            .players
            .iter()
            .map(|seat| {
                let watch = self.status_on(&seat.id, WATCH_FIRE_STATUS)
                    && !self.status_on(&seat.id, super::GOLDEN_CICADA_STATUS);
                // 鄰座是一般攻擊的實際目標，以該座防護罩及隊伍生命衡量損失。
                let target = self
                    .view
                    .players
                    .iter()
                    .find(|target| self.next_after(&target.id) == &seat.id)
                    .unwrap();
                let hand = self.hand_size(&seat.id);
                if !(watch || self.status_on(&seat.id, "SpiritStoneShield"))
                    || self.status_on(&seat.id, "CannotAct")
                    || hand == 0
                    || target.team == seat.team
                {
                    return 0;
                }
                let urgency = match self.hp(&target.team) {
                    ..=20 => 30,
                    ..=40 => 12,
                    _ => 0,
                };
                -self.side(&seat.id)
                    * (8 + 4 * hand + urgency - self.shield(&target.id).min(16)).max(0)
            })
            .sum::<i32>();
        jianghu + active + prevented
    }

    fn stars_and_totems(&self) -> i32 {
        let active = 22 * (self.star_count(self.team) - self.star_count(self.opponent));
        let progress = self
            .view
            .star_histories
            .iter()
            .map(|history| self.side(&history.player) * Self::star_progress(history.stars.len()))
            .sum::<i32>();
        active + progress + self.totem_value()
    }

    pub(super) fn totem_value(&self) -> i32 {
        self.view
            .totems
            .iter()
            .map(|totem| self.side(&totem.player) * 10)
            .sum()
    }

    pub(super) fn star_progress(count: usize) -> i32 {
        // 星辰即使破除，個人的五星連珠召喚歷史仍保留。
        [0, 0, 4, 12, 27, 60][count.min(5)]
    }

    pub(super) fn environment_balance(&self, environment: Option<Element>) -> i32 {
        let Some(environment) = environment else {
            return 0;
        };
        if !self
            .view
            .enabled_rule_modules
            .iter()
            .any(|module| module.as_str() == super::FIVE_DIRECTIONS_LEGEND_MODULE_ID)
        {
            return 0;
        }
        self.view
            .hands
            .iter()
            .map(|hand| {
                let (known, _) = self.known_cards(&hand.player, &hand.cards);
                let totem = self
                    .view
                    .totems
                    .iter()
                    .find(|totem| totem.player == hand.player)
                    .map(|totem| crate::rules::totem::element(totem.totem));
                let impact = known
                    .iter()
                    .map(|&card| {
                        let (element, _) = (self.card_def)(card);
                        let attack = elemental_attack_point_breakdown(
                            element,
                            4,
                            None,
                            Some(environment),
                            false,
                            totem == Some(element),
                            false,
                        );
                        if attack.damage_transform == DamageTransform::HealTarget {
                            -4
                        } else {
                            attack.final_amount - 4
                        }
                    })
                    .sum::<i32>();
                self.side(&hand.player) * impact
            })
            .sum()
    }

    pub(super) fn hp_cap(&self, team: &crate::domain::TeamId) -> i32 {
        self.view
            .initial_hp
            .iter()
            .find(|entry| &entry.team == team)
            .map_or_else(|| self.hp(team), |entry| entry.hp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::computer_player::{Decision, knowledge::HandKnowledge};
    use crate::domain::{
        CounterEffect, GameSetup, GameState, JIANGHU_MODULE_ID, JianghuState, PlayerSpirit,
        PlayerStarHistory, PlayerTotem, RuleModuleId, SPIRIT_MODULE_ID, ScheduledEcho, SpiritKind,
        StarKind, TeamId, TotemKind,
    };
    use crate::public_view::{PublicFlowState, PublicGameState, PublicPouch, Viewer, state_for};

    #[test]
    fn only_an_unprevented_poison_tick_in_the_next_enemy_turn_triggers_finishing_weights() {
        let actor = PlayerId::new("first");
        let enemy = PlayerId::new("second");
        let setup =
            GameSetup::two_player(actor.clone(), enemy.clone(), 100).with_rule_modules(vec![
                RuleModuleId::new(JIANGHU_MODULE_ID),
                RuleModuleId::new(SPIRIT_MODULE_ID),
            ]);
        let mut state = GameState::from_setup(&setup);
        let team = state.players[1].team.clone();
        let weights = |state: &GameState| {
            let decision = Decision {
                player: actor.clone(),
                view: state_for(state, Viewer::Player(actor.clone())),
                candidates: Vec::new(),
            };
            super::super::position_scorer(state, &decision, &HandKnowledge::default(), true)
                .tactical_weights()
        };
        let set_enemy_hp = |state: &mut GameState, hp| {
            state
                .hp
                .iter_mut()
                .find(|entry| entry.team == team)
                .unwrap()
                .hp = hp
        };
        set_enemy_hp(&mut state, 10);
        assert!(!weights(&state).next_poison_tick_lethal);
        state.jianghu_states.push(JianghuState {
            owner: enemy.clone(),
            kind: JianghuStateKind::Poison,
            remaining_turns: 1,
            expires_on_turn: None,
            last_resolved_turn: None,
        });
        assert!(weights(&state).next_poison_tick_lethal);
        set_enemy_hp(&mut state, 11);
        assert!(!weights(&state).next_poison_tick_lethal);
        set_enemy_hp(&mut state, 10);
        state.spirits.push(PlayerSpirit {
            player: enemy,
            spirit: SpiritKind::Wood,
            power: 6,
        });
        assert!(!weights(&state).next_poison_tick_lethal);
    }

    #[test]
    fn unknown_hand_value_tracks_count_for_both_teams_without_reading_hidden_cards() {
        let [player, opponent, teammate, other_opponent] =
            ["p1", "p2", "p3", "p4"].map(PlayerId::new);
        let mut state = GameState::from_setup(&GameSetup::team_mode(
            TeamId::new("a"),
            vec![player.clone(), teammate.clone()],
            TeamId::new("b"),
            vec![opponent.clone(), other_opponent.clone()],
            100,
        ));
        let score = |state: &GameState| {
            Scoring::new(
                &Decision {
                    player: player.clone(),
                    view: state_for(state, Viewer::Player(player.clone())),
                    candidates: Vec::new(),
                },
                |_| panic!("不該讀取未知牌面"),
            )
            .with_state(state)
            .position_value()
        };
        let baseline = score(&state);
        for count in (1..=5).rev() {
            *state.hand_mut(&opponent).unwrap() = (1..=count).map(CardInstanceId::new).collect();
            assert_eq!(score(&state) - baseline, -UNKNOWN_CARD_VALUE * count as i32);
        }
        state.hand_mut(&opponent).unwrap().clear();
        state
            .hand_mut(&teammate)
            .unwrap()
            .push(CardInstanceId::new(9));
        assert_eq!(score(&state) - baseline, UNKNOWN_CARD_VALUE);
        state
            .hand_mut(&other_opponent)
            .unwrap()
            .push(CardInstanceId::new(10));
        assert_eq!(score(&state), baseline);
    }

    #[test]
    fn standing_effects_change_the_position_score_in_the_owning_teams_direction() {
        let [player, opponent] = ["p1", "p2"].map(PlayerId::new);
        let state = GameState::from_setup(&GameSetup::two_player(
            player.clone(),
            opponent.clone(),
            100,
        ));
        let mut board = state_for(&state, Viewer::Player(player.clone()));
        board.hands[0].cards = PublicCardRefs::Known(vec![CardInstanceId::new(1)]);
        let score = |view: &PublicGameState| {
            Scoring::new(
                &Decision {
                    player: player.clone(),
                    view: view.clone(),
                    candidates: Vec::new(),
                },
                |_| (Element::Water, 3),
            )
            .position_value()
        };
        let mut previous = score(&board);
        let mut delta = |board: &PublicGameState| {
            let current = score(board);
            let change = current - previous;
            previous = current;
            change
        };

        board.pouches.push(PublicPouch {
            owner: opponent.clone(),
            card: None,
        });
        assert_eq!(delta(&board), -16);
        board.counter_effects.push(CounterEffect {
            owner: opponent.clone(),
            effect_id: "defense".into(),
            established_on_turn: 1,
        });
        assert_eq!(delta(&board), -14);
        board.totems.push(PlayerTotem {
            player: opponent.clone(),
            totem: TotemKind::WhiteFang,
        });
        assert_eq!(delta(&board), -10);
        board.scheduled_echoes.push(ScheduledEcho {
            player: opponent.clone(),
            melody_id: crate::rules::echo::WAR_FIRE.into(),
            due_turn_number: 2,
        });
        assert_eq!(delta(&board), -22);
        board.flow_states.push(PublicFlowState {
            player: opponent.clone(),
            layers: 2,
        });
        assert_eq!(delta(&board), -8);
        board.jianghu_states.push(JianghuState {
            owner: opponent.clone(),
            kind: JianghuStateKind::Poison,
            remaining_turns: 2,
            expires_on_turn: None,
            last_resolved_turn: None,
        });
        assert_eq!(delta(&board), 30);
        board.star_histories.push(PlayerStarHistory {
            player: opponent,
            stars: vec![
                StarKind::Metal,
                StarKind::Wood,
                StarKind::Water,
                StarKind::Fire,
            ],
        });
        assert_eq!(delta(&board), -27);
    }

    #[test]
    fn profession_development_changes_gradually_with_life_reserve() {
        let assets = ProfessionAssets {
            abilities: 2,
            formations: crate::rules::dark::profession_formations(
                &[],
                &ProfessionId::new(crate::rules::dark::DARK_WALKER_ID),
            ),
            progressions: 3,
        };
        let values = [-10, 10, 30, 50, 70, 85, 100].map(|reserve| assets.value(reserve));
        assert_eq!(values, [33, 33, 38, 41, 45, 49, 49]);
        assert_eq!(assets.formations.len(), 5);
        let mut single = assets;
        single.formations.truncate(1);
        assert_eq!(
            values,
            [-10, 10, 30, 50, 70, 85, 100].map(|reserve| single.value(reserve))
        );
    }
}
