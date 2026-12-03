use super::{Scoring, position::UNKNOWN_CARD_VALUE};
use crate::domain::{
    CardInstanceId, DamageTransform, Element, FIVE_DIRECTIONS_LEGEND_MODULE_ID, PlayerId,
};
use crate::rules::base::attack_resolution::elemental_attack_point_breakdown;

pub(super) const ELEMENTS: [Element; 5] = [
    Element::Wood,
    Element::Fire,
    Element::Earth,
    Element::Metal,
    Element::Water,
];

#[derive(Default)]
struct HandComposition {
    levels: [[i32; 3]; 5],
    material: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::computer_player::Decision;
    use crate::domain::{GameSetup, GameState};
    use crate::public_view::{Viewer, state_for};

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
}

impl HandComposition {
    fn new(cards: impl Iterator<Item = (Element, i32)>) -> Self {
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
    fn attacks(&self) -> impl Iterator<Item = (Option<Element>, i32)> + '_ {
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

    fn generating_recovery(&self) -> i32 {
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
    pub(super) fn visible_hand(&self, player: &PlayerId) -> (Vec<CardInstanceId>, i32) {
        self.view
            .hands
            .iter()
            .find(|hand| &hand.player == player)
            .map_or_else(Default::default, |hand| {
                self.known_cards(player, &hand.cards)
            })
    }

    fn estimated_attack_points(&self, element: Option<Element>, points: i32) -> i32 {
        let environment = self.view.environment.filter(|_| {
            self.view
                .enabled_rule_modules
                .iter()
                .any(|module| module.as_str() == FIVE_DIRECTIONS_LEGEND_MODULE_ID)
        });
        match (element, environment) {
            (Some(element), Some(environment)) => {
                let attack = elemental_attack_point_breakdown(
                    element,
                    points,
                    None,
                    Some(environment),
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
            _ => points,
        }
    }

    pub(super) fn hand_attack_pressure(&self, attacker: &PlayerId) -> i32 {
        let (cards, unknown) = self.visible_hand(attacker);
        let hand = HandComposition::new(cards.iter().copied().map(&self.card_def));
        let visible_attack = hand
            .attacks()
            .map(|(element, points)| self.estimated_attack_points(element, points))
            .max()
            .unwrap_or(0);
        let unseen_attack = if unknown == 0 {
            0
        } else {
            7 + 2 * (unknown - 1)
        };
        visible_attack.max(unseen_attack)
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
                    levels[0] > 0 && self.estimated_attack_points(Some(*element), levels[0] + 4) > 0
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
                    let points = self.estimated_attack_points(element, points);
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
        hand.material + alternatives + attack.max(recovery).max(hand.near_attack())
    }

    pub(super) fn unknown_hand_value(&self, known: usize, unknown: usize) -> i32 {
        UNKNOWN_CARD_VALUE * unknown as i32 + self.hand_curve.delta(known, known + unknown)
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
        let improvement =
            (self.hand_value(self.player, &hand) - before - UNKNOWN_CARD_VALUE).max(0);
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
                        self.spirit_power_change(self.player, 1)
                    } else {
                        0
                    }
                })
            })
            .unwrap_or(0);
        self.hand_value(self.player, &kept) + charge
    }
}
