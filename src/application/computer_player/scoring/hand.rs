use super::{Scoring, position::UNKNOWN_CARD_VALUE};
use crate::application::computer_player::rollout::SimulationRng;
use crate::domain::{
    CardInstanceId, DamageTransform, Element, FIVE_DIRECTIONS_LEGEND_MODULE_ID, Phase, PlayerId,
};
use crate::rules::base::attack_resolution::{
    elemental_attack_point_breakdown, resolved_formation_element,
};

pub(super) const ELEMENTS: [Element; 5] = [
    Element::Wood,
    Element::Fire,
    Element::Earth,
    Element::Metal,
    Element::Water,
];

#[derive(Default)]
pub(super) struct HandComposition {
    levels: [[i32; 3]; 5],
    material: i32,
}

pub(super) fn filling_chance(
    held: usize,
    required: usize,
    draws: usize,
    density: f64,
    pool: Option<&[(Element, i32)]>,
    matches: impl Fn((Element, i32)) -> bool,
) -> f64 {
    let missing = required.saturating_sub(held);
    if missing == 0 {
        return 1.0;
    }
    let remaining = pool.map(|pool| {
        (
            pool.iter().copied().filter(|&card| matches(card)).count(),
            pool.len(),
        )
    });
    let chance = |draw, found: usize| {
        remaining.map_or(density, |(good, size)| {
            good.saturating_sub(found) as f64 / (size - draw) as f64
        })
    };
    // 由已知牌池不放回估算補牌，無法重建時採用平均密度。
    let mut seen = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    for draw in 0..draws.min(seen.len() - 1) {
        for found in (1..=draw + 1).rev() {
            seen[found] = seen[found] * (1.0 - chance(draw, found))
                + seen[found - 1] * chance(draw, found - 1);
        }
        seen[0] *= 1.0 - chance(draw, 0);
    }
    seen[missing..].iter().sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::computer_player::Decision;
    use crate::domain::{GameSetup, GameState, LastFormationUse};
    use crate::public_view::{PublicCardRefs, Viewer, state_for};
    use crate::rules::OfficialRules;

    #[test]
    fn keeping_the_card_that_completes_a_formation_depends_on_the_position() {
        let [player, opponent] = ["p1", "p2"].map(PlayerId::new);
        let mut state =
            GameState::from_setup(&GameSetup::two_player(player.clone(), opponent, 100));
        let [metal_a, metal_b, water_one, metal_three, fire_five] =
            [1, 2, 3, 4, 5].map(CardInstanceId::new);
        let hand = [metal_a, metal_b, water_one];
        let drawn = [metal_three, fire_five];
        let draw_scores = |state: &GameState| {
            let decision = Decision {
                player: player.clone(),
                view: state_for(state, Viewer::Player(player.clone())),
                candidates: Vec::new(),
            };
            let scoring = Scoring::new(&decision, |card| match card {
                card if card == metal_a || card == metal_b => (Element::Metal, 4),
                card if card == metal_three => (Element::Metal, 3),
                card if card == water_one => (Element::Water, 1),
                _ => (Element::Fire, 5),
            });
            (
                scoring.retained_draw_value(&hand, &drawn, fire_five),
                scoring.retained_draw_value(&hand, &drawn, metal_three),
            )
        };
        let (make_trio, keep_higher_card) = draw_scores(&state);
        assert!(make_trio > keep_higher_card);
        state.hp[1].hp = 8;
        let (make_trio, keep_higher_card) = draw_scores(&state);
        assert!(keep_higher_card > make_trio);
    }

    #[test]
    fn yang_aura_loses_value_when_the_next_player_has_an_elemental_counter() {
        let [player, opponent] = ["p1", "p2"].map(PlayerId::new);
        let mut state = GameState::from_setup(&GameSetup::two_player(
            player.clone(),
            opponent.clone(),
            100,
        ));
        let [matching, counter] = [1, 2].map(CardInstanceId::new);
        for (formation, element, counter_element) in [
            ("wood-strike", Element::Wood, Element::Metal),
            ("fire-strike", Element::Fire, Element::Water),
        ] {
            let value = |state: &GameState| {
                let mut view = state_for(state, Viewer::Player(player.clone()));
                view.hands
                    .iter_mut()
                    .find(|hand| hand.player == opponent)
                    .unwrap()
                    .cards = PublicCardRefs::Known(vec![matching, counter]);
                let decision = Decision {
                    player: player.clone(),
                    view,
                    candidates: Vec::new(),
                };
                let scoring = Scoring::new(&decision, |card| {
                    if card == matching {
                        (element, 5)
                    } else {
                        (counter_element, 1)
                    }
                })
                .with_state(state);
                scoring.yang_aura_value(&player, scoring.elemental_attack_before_reply(&player))
            };
            state.last_formation_by_player.clear();
            assert!(value(&state) > 0);
            state.last_formation_by_player.insert(
                player.clone(),
                LastFormationUse {
                    formation_id: formation.to_string(),
                    resolved_effect_id: formation.to_string(),
                    used_cards: Vec::new(),
                    resolved_turn: state.turn_number,
                },
            );
            assert_eq!(value(&state), 0);
        }
    }

    #[test]
    fn yang_aura_uses_public_discards_to_update_the_threat_of_one_unknown_card() {
        let [player, opponent] = ["p1", "p2"].map(PlayerId::new);
        let duel = GameSetup::two_player(player.clone(), opponent.clone(), 200);
        let setup = OfficialRules::new()
            .configure_game(duel.players, duel.turn_order, Vec::new())
            .unwrap();
        let mut state = GameState::from_setup(&setup);
        let card = |element| {
            state
                .card_instances
                .iter()
                .find(|card| state.card_def(card.instance).unwrap().element == element)
                .unwrap()
                .instance
        };
        let fire = card(Element::Fire);
        let metal = card(Element::Metal);
        state.discard = state
            .card_instances
            .iter()
            .map(|card| card.instance)
            .filter(|&card| card != fire && card != metal)
            .collect();
        let value = |state: &GameState| {
            let decision = Decision {
                player: player.clone(),
                view: state_for(state, Viewer::Player(player.clone())),
                candidates: Vec::new(),
            };
            Scoring::new(&decision, |card| {
                let definition = state.card_def(card).unwrap();
                (definition.element, definition.level.value() as i32)
            })
            .with_state(state)
            .yang_aura_value(&player, None)
        };
        state.deck = vec![metal];
        state.hand_mut(&opponent).unwrap().push(fire);
        let unknown = value(&state);

        state.deck = vec![fire];
        *state.hand_mut(&opponent).unwrap() = vec![metal];
        assert_eq!(value(&state), unknown);
        state.deck.clear();
        state.discard.push(fire);
        assert_eq!(value(&state), 0);

        *state.discard.last_mut().unwrap() = metal;
        *state.hand_mut(&opponent).unwrap() = vec![fire];
        assert_eq!(value(&state), 2 * unknown);
    }
}

impl HandComposition {
    pub(super) fn new(cards: impl Iterator<Item = (Element, i32)>) -> Self {
        let mut hand = Self::default();
        for (element, level) in cards {
            hand.material += level;
            let index = ELEMENTS.iter().position(|&kind| kind == element).unwrap();
            let mut level = level;
            for high in &mut hand.levels[index] {
                if level > *high {
                    std::mem::swap(high, &mut level);
                }
            }
        }
        hand
    }

    // 用基礎陣形的牌型預估後續機會。實際出牌仍以規則引擎的可用行動為準。
    pub(super) fn attacks(&self) -> impl Iterator<Item = (Option<Element>, i32)> + '_ {
        ELEMENTS
            .into_iter()
            .zip(&self.levels)
            .flat_map(|(element, &[first, second, third])| {
                [
                    (first > 0).then_some((Some(element), first + 4)),
                    (third > 0).then_some((Some(element), 3 * (first + second + third))),
                ]
                .into_iter()
                .flatten()
            })
            .chain(
                (self.levels[3][1] > 0)
                    .then_some((None, 2 * (self.levels[3][0] + self.levels[3][1]))),
            )
    }

    fn near_attack(&self) -> i32 {
        self.levels
            .iter()
            .filter(|levels| levels[1] > 0)
            .map(|levels| (levels[0] + levels[1]) / 2)
            .max()
            .unwrap_or(0)
    }

    pub(super) fn generating_recovery(&self) -> i32 {
        (0..5)
            .filter_map(|start| {
                let levels = [0, 1, 2].map(|offset| self.levels[(start + offset) % 5][0]);
                levels
                    .iter()
                    .all(|&level| level > 0)
                    .then(|| 3 * levels.iter().sum::<i32>())
            })
            .max()
            .unwrap_or(0)
    }
}

impl<F: Fn(CardInstanceId) -> (Element, i32)> Scoring<'_, F> {
    pub(super) fn small_deck_pool(
        &self,
        owner: &PlayerId,
        draws: usize,
    ) -> Option<Vec<(Element, i32)>> {
        let remaining = self.state?.deck_for(owner)?.len();
        // 牌堆縮小時，公開棄牌對補牌機會的影響較大。
        (draws > 0 && (draws..=24).contains(&remaining))
            .then(|| self.visible_belief()?.deck_pool(owner))
            .flatten()
    }

    pub(super) fn visible_hand(&self, player: &PlayerId) -> (Vec<CardInstanceId>, i32) {
        self.view
            .hands
            .iter()
            .find(|hand| &hand.player == player)
            .map_or_else(Default::default, |hand| {
                self.known_cards(player, &hand.cards)
            })
    }

    pub(super) fn estimated_attack_points(
        &self,
        element: Option<Element>,
        points: i32,
        previous_attack: Option<Element>,
    ) -> i32 {
        let environment = self.view.environment.filter(|_| {
            self.view
                .enabled_rule_modules
                .iter()
                .any(|module| module.as_str() == FIVE_DIRECTIONS_LEGEND_MODULE_ID)
        });
        let Some(element) = element else {
            return points;
        };
        let attack = elemental_attack_point_breakdown(
            element,
            points,
            previous_attack,
            environment,
            false,
            false,
            false,
        );
        if attack.damage_transform == DamageTransform::HealTarget {
            0
        } else {
            attack.final_amount
        }
    }

    pub(super) fn hand_attack_pressure(&self, attacker: &PlayerId) -> i32 {
        let (cards, unknown) = self.visible_hand(attacker);
        let hand = HandComposition::new(cards.iter().copied().map(&self.card_def));
        let visible_attack = hand
            .attacks()
            .map(|(element, points)| self.estimated_attack_points(element, points, None))
            .max()
            .unwrap_or(0);
        let unseen_attack = if unknown == 0 {
            0
        } else {
            7 + 2 * (unknown - 1)
        };
        visible_attack.max(unseen_attack)
    }

    pub(super) fn elemental_attack_before_reply(&self, owner: &PlayerId) -> Option<Element> {
        let state = self.state?;
        let current = state.current_player()?;
        let turn = if current == owner {
            state.turn_number
        } else if current == self.next_after(owner) {
            state.turn_number.checked_sub(1)?
        } else {
            return None;
        };
        resolved_formation_element(state, owner, turn)
    }

    pub(super) fn yang_aura_value(
        &self,
        owner: &PlayerId,
        previous_attack: Option<Element>,
    ) -> i32 {
        let attacker = self.next_after(owner);
        let team = self.team_of(owner);
        if self.team_of(attacker) == team
            || self.shield(owner) > 0
            || self.status_on(owner, crate::rules::pouch::LURE_PLAYER_STATUS)
            || self.status_on(attacker, "CannotAct")
            || self.attack_prevented(attacker)
            || (self.view.current_player.as_ref() == Some(attacker)
                && !matches!(self.view.phase, Phase::TurnStart | Phase::ActiveEffects))
        {
            return 0;
        }

        let reply = |element: Option<Element>, points: i32| {
            let damage = self.estimated_attack_points(element, points, previous_attack);
            let reduced = if matches!(element, Some(Element::Wood | Element::Fire)) {
                (damage + 1) / 2
            } else {
                damage
            };
            (damage, reduced)
        };
        let (cards, unknown) = self.visible_hand(attacker);
        let hand = HandComposition::new(cards.iter().copied().map(&self.card_def));
        let strongest_reply = |hand: &HandComposition| {
            hand.attacks()
                .map(|(element, points)| reply(element, points))
                .fold((0, 0), |(best, best_with_aura), (damage, reduced)| {
                    (best.max(damage), best_with_aura.max(reduced))
                })
        };
        let saved =
            |damage, reduced| self.health_loss(team, damage) - self.health_loss(team, reduced);
        let (known, known_with_aura) = strongest_reply(&hand);
        if unknown == 0 {
            return saved(known, known_with_aura);
        }

        let mut posterior = self.posterior_hands.borrow_mut();
        let replies = posterior.entry(attacker.clone()).or_insert_with(|| {
            self.visible_belief()
                .and_then(|belief| {
                    belief.hand_samples(attacker, &mut SimulationRng(self.view.turn_number), 16)
                })
                .unwrap_or_default()
                .into_iter()
                .map(|cards| HandComposition::new(cards.into_iter()))
                .collect()
        });
        if !replies.is_empty() {
            return replies
                .iter()
                .map(|hand| {
                    let (damage, reduced) = strongest_reply(hand);
                    saved(damage, reduced)
                })
                .sum::<i32>()
                / replies.len() as i32;
        }

        // 無法重建完整牌池時，仍用可見牌與手牌張數估計五行。
        let unseen_attack = 7 + 2 * (unknown - 1);
        ELEMENTS
            .into_iter()
            .map(|element| {
                let (damage, reduced) = reply(Some(element), unseen_attack);
                saved(known.max(damage), known_with_aura.max(reduced))
            })
            .sum::<i32>()
            / ELEMENTS.len() as i32
    }

    pub(in crate::application::computer_player) fn hand_value(
        &self,
        owner: &PlayerId,
        cards: &[CardInstanceId],
    ) -> i32 {
        let hand = HandComposition::new(cards.iter().copied().map(&self.card_def));
        let target = self.previous_before(owner);
        let own_team = self.team_of(owner);
        let target_team = self.team_of(target);
        let alternatives = if own_team == target_team {
            0
        } else {
            ELEMENTS
                .into_iter()
                .zip(&hand.levels)
                .filter(|(element, levels)| {
                    levels[0] > 0
                        && self.estimated_attack_points(Some(*element), levels[0] + 4, None) > 0
                })
                .count()
                .saturating_sub(1) as i32
                * 3
        };
        let attack = if own_team == target_team {
            0
        } else {
            let shield = self.shield(target);
            hand.attacks()
                .map(|(element, points)| {
                    let points = self.estimated_attack_points(element, points, None);
                    if shield > 0 {
                        let wear = if element.is_none() {
                            2 * points
                        } else {
                            points
                        };
                        wear.min(shield) + 4 * i32::from(wear >= shield)
                    } else {
                        points.min(self.hp(target_team))
                            + 8 * i32::from(points >= self.hp(target_team))
                    }
                })
                .max()
                .unwrap_or(0)
                / 3
        };
        let recovery = self.health_change(own_team, hand.generating_recovery()) / 10;
        // 可能補齊的同五行攻擊只給小額估值。抽牌樣本實際湊成時再按成陣計價。
        hand.material
            + alternatives
            + attack.max(recovery).max(hand.near_attack())
            + self.profession_hand_value(owner, self.profession_of(owner), cards)
    }

    pub(super) fn unknown_hand_value(&self, unknown: usize) -> i32 {
        UNKNOWN_CARD_VALUE * unknown as i32
    }

    pub(super) fn extra_draw_value(
        &self,
        player: &PlayerId,
        hand_size: usize,
        amount: usize,
    ) -> i32 {
        if self.status_on(player, "CannotDraw") {
            return 0;
        }
        let (hand_limit, base_draw) = self
            .state
            .map_or((5, 2), |state| (state.hand_limit, state.base_draw));
        let extra_space = hand_limit.saturating_sub(hand_size + base_draw);
        amount.min(extra_space) as i32 * UNKNOWN_CARD_VALUE
    }

    pub(super) fn hand_payment(&self, cards: &[CardInstanceId]) -> i32 {
        if cards.is_empty() {
            return 0;
        }
        let (held, _) = self.visible_hand(self.player);
        let kept = held
            .iter()
            .copied()
            .filter(|card| !cards.contains(card))
            .collect::<Vec<_>>();
        self.hand_value(self.player, &held) - self.hand_value(self.player, &kept)
    }

    pub(super) fn prepared_draw_value(&self, card: CardInstanceId) -> i32 {
        if self.status_on(self.player, "CannotDraw") {
            return 0;
        }
        let (mut hand, _) = self.visible_hand(self.player);
        let before = self.hand_value(self.player, &hand);
        let draw_now = self.state.is_none_or(|state| hand.len() < state.hand_limit);
        hand.push(card);
        // 確定的牌堆頂也可能直接補齊扇法。原先估算的隨機補牌機會只計入差額。
        let fan_gain = self
            .profession_of(self.player)
            .filter(|id| {
                self.view.rule_version == crate::domain::RuleVersion::Test
                    && matches!(
                        id.as_str(),
                        crate::rules::jianghu::INK_SEEKER_ID
                            | crate::rules::jianghu::BOOK_IMMORTAL_ID
                    )
            })
            .map_or(0, |id| {
                self.profession_value_with_hand(self.player, id, &hand)
                    - self.profession_value(self.player, id)
            });
        let improvement =
            (self.hand_value(self.player, &hand) - before - UNKNOWN_CARD_VALUE + fan_gain).max(0);
        // 牌堆頂只改善下一抽的牌質，未抽到前仍不能使用這張牌。
        if draw_now {
            improvement
        } else {
            improvement / 2
        }
    }

    pub(super) fn hand_transfer_value(
        &self,
        from: &PlayerId,
        spent: &[CardInstanceId],
        card: CardInstanceId,
    ) -> i32 {
        let mut own = self.visible_hand(self.player).0;
        own.retain(|card| !spent.contains(card));
        let own_before = self.hand_value(self.player, &own);
        own.push(card);
        let gain = self.hand_value(self.player, &own) - own_before;
        let mut other = self.visible_hand(from).0;
        let other_before = self.hand_value(from, &other);
        other.retain(|&held| held != card);
        gain + self.side(from) * (self.hand_value(from, &other) - other_before)
    }

    pub(in crate::application::computer_player) fn retained_draw_value(
        &self,
        hand: &[CardInstanceId],
        drawn: &[CardInstanceId],
        discard: CardInstanceId,
    ) -> i32 {
        let kept = hand
            .iter()
            .copied()
            .chain(drawn.iter().copied().filter(|&card| card != discard))
            .collect::<Vec<_>>();
        let charge = self
            .state
            .and_then(|state| {
                state.spirit_for(self.player).map(|spirit| {
                    if spirit.power < 6
                        && !crate::rules::pouch::spirit_is_suppressed(state, self.player)
                        && crate::rules::spirit::turn_discard_charges(state, spirit.spirit, discard)
                    {
                        self.spirit_power_change(1)
                    } else {
                        0
                    }
                })
            })
            .unwrap_or(0);
        self.hand_value(self.player, &kept) + charge
    }
}
