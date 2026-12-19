//! 測試版的留牌、接招與防護判斷。只使用該席看得到的牌與公開狀態。
use super::{
    GOLDEN_CICADA_STATUS, PendingChoiceKind, PublicCardRefs, PublicPendingChoice, Scoring,
    WATCH_FIRE_STATUS,
};
use crate::domain::{
    CONFLUENCE_GENERATION_MODULE_ID, CardInstanceId, Element, PlayerId, ProfessionId, RuleVersion,
    SUPER_DUAL_SCHOOLS_MODULE_ID, TeamId,
};
use crate::rules::{OVERCOMING_CYCLE, dual, hero, jianghu};

impl<F: Fn(CardInstanceId) -> (Element, i32)> Scoring<'_, F> {
    pub(super) fn sword_guards(&self, target: &PlayerId) -> bool {
        target != self.player && self.status_on(target, dual::PROTECTION)
    }

    // 虛空斷脈術與五行輪迴以「方」為對象，對個人的攻擊不套用隊友的保護。
    pub(super) fn team_guarded(&self, team: &TeamId) -> bool {
        self.view
            .players
            .iter()
            .any(|seat| &seat.team == team && self.sword_guards(&seat.id))
    }

    pub(super) fn sword_value(&self, owner: &PlayerId) -> i32 {
        let threat = self.incoming_attack(owner);
        let hp = self.hp(self.team_of(owner));
        let at_risk = self.shield(owner) == 0 && threat >= hp;
        // 即使有盾，仍能擋住術式與手牌干擾。
        8 + threat.min(24) + 24 * i32::from(at_risk)
    }

    fn blocked_by_watch_fire(&self) -> bool {
        self.status_on(self.player, WATCH_FIRE_STATUS)
            && !self.status_on(self.player, GOLDEN_CICADA_STATUS)
    }

    pub(super) fn formation_damage(&self, target: &PlayerId, amount: i32) -> i32 {
        if self.sword_guards(target) || self.blocked_by_watch_fire() {
            0
        } else {
            self.damage_to_player(target, amount)
        }
    }

    pub(super) fn clear_environment_value(&self) -> i32 {
        let Some(environment) = self.view.environment else {
            return 0;
        };
        let removal = -self.environment_balance(Some(environment));
        if self.view.rule_version != RuleVersion::Test {
            return removal;
        }
        let hp: i32 = [self.team, self.opponent]
            .into_iter()
            .filter(|team| !self.blocked_by_watch_fire() && !self.team_guarded(team))
            .map(|team| self.damage_to_team(team, 20))
            .sum();
        removal + hp - self.totem_value()
    }

    pub(super) fn fan_damage_value(&self, target: &PlayerId) -> i32 {
        if self.sword_guards(target) || self.blocked_by_watch_fire() {
            return 0;
        }
        // 天外飛扇在上家行動後才扣血，仍有回復或自保的機會，不能算成立即勝利。
        self.delayed_fan_pressure(target)
    }

    pub(super) fn delayed_fan_pressure(&self, target: &PlayerId) -> i32 {
        let team = self.team_of(target);
        let lethal = self.hp(team) <= 20;
        -self.side(target) * (self.health_loss(team, 20) * 2 / 3 + 20 * i32::from(lethal))
    }

    pub(super) fn water_fan_value(&self, threshold: u32) -> i32 {
        let Some(last) = self
            .view
            .previous_turn_formation
            .as_ref()
            .filter(|f| &f.player == self.previous)
        else {
            return 0;
        };
        // 暗置陣法不能從完整局面偷看身分。
        let (Some(id), PublicCardRefs::Known(cards)) = (&last.formation_id, &last.cards) else {
            return 0;
        };
        if self
            .formation_registry()
            .formation(id)
            .and_then(|f| f.pattern.card_count(cards.len()))
            .is_some_and(|n| n >= threshold as usize)
        {
            self.disruption_value(self.previous, 1)
        } else {
            0
        }
    }

    pub(super) fn draw_adjustment(&self, spent: usize, change: i32) -> i32 {
        if self.status_on(self.player, "CannotDraw") {
            return 0;
        }
        let kept = (self.hand_size(self.player) as usize).saturating_sub(spent);
        let (limit, base) = self.state.map_or((5, 2), |s| {
            (
                s.hand_limit,
                s.base_draw
                    + s.turn_draw_bonus_by_player
                        .get(self.player)
                        .copied()
                        .unwrap_or_default(),
            )
        });
        let space = limit.saturating_sub(kept) as i32;
        let retained = |count: i32| count.clamp(0, space);
        (retained(base as i32 + change) - retained(base as i32))
            * super::position::UNKNOWN_CARD_VALUE
    }

    pub(super) fn cloud_return_value(&self, selected: &[CardInstanceId]) -> i32 {
        let Some(PublicPendingChoice::Visible {
            choice: PendingChoiceKind::Card { cards: drawn, .. },
            ..
        }) = &self.view.pending_choice
        else {
            return 0;
        };
        // 暫時抽到的兩張均會離手，只把放回牌堆頂的那張算入下次補牌。
        let mut kept = self.visible_hand(self.player).0;
        kept.retain(|card| !drawn.contains(card));
        kept.extend_from_slice(selected);
        self.hand_value(self.player, &kept)
    }

    // 只給尚未兌現的配牌小額分數。實際出牌及轉職仍由合法行動與模擬決定。
    pub(super) fn school_hand_value(
        &self,
        id: Option<&ProfessionId>,
        hand: &[CardInstanceId],
    ) -> i32 {
        if self.view.rule_version != RuleVersion::Test || hand.is_empty() {
            return 0;
        }
        let Some(id) = id else { return 0 };
        let role = id.as_str();
        let enabled = |id| {
            self.view
                .enabled_rule_modules
                .iter()
                .any(|m| m.as_str() == id)
        };
        let count = |rank| hand.iter().filter(|&&c| self.level(c) == rank).count();
        let pair = |minimum| {
            hand.iter().enumerate().any(|(i, &card)| {
                let face = (self.card_def)(card);
                face.1 >= minimum
                    && hand[..i]
                        .iter()
                        .any(|&other| (self.card_def)(other) == face)
            })
        };
        match role {
            hero::FIRST_WANDERER_ID if enabled(CONFLUENCE_GENERATION_MODULE_ID) => {
                10 * i32::from(pair(3))
            }
            jianghu::INK_SEEKER_ID | jianghu::BOOK_IMMORTAL_ID => {
                let threes = count(3);
                let step_and_fan = threes > 0
                    && hand
                        .iter()
                        .copied()
                        .map(&self.card_def)
                        .any(|(element, level)| {
                            matches!(element, Element::Water | Element::Wood)
                                && (level != 3 || threes >= 2)
                        });
                let upgrade = role == jianghu::INK_SEEKER_ID && pair(5);
                12 * i32::from(upgrade)
                    + 3 * i32::from(step_and_fan)
                    + 4 * i32::from(count(1) > 0)
                    + 6 * i32::from(role == jianghu::BOOK_IMMORTAL_ID && count(5) > 0)
            }
            dual::BATTLE_MAGE => {
                let best = (1..=5).map(count).max().unwrap_or_default();
                match best {
                    4.. => 24,
                    3 => 12,
                    2 => 4,
                    _ => 0,
                }
            }
            dual::WAR_SEEKER => {
                let distinct = (1..=5).filter(|&level| count(level) > 0).count();
                match distinct {
                    4.. => 22,
                    3 => 10,
                    2 => 3,
                    _ => 0,
                }
            }
            dual::SHADOW_SEEKER => {
                8 * i32::from(can_bind(
                    &hand.iter().copied().map(&self.card_def).collect::<Vec<_>>(),
                ))
            }
            dual::ILLUSION_WALKER => 16 * i32::from(pair(1)),
            dual::MAGE_MESMER => 4 * i32::from(count(1) > 0) + 5 * i32::from(hand.len() >= 2),
            _ if hero::is_first_tier(id) && enabled(SUPER_DUAL_SCHOOLS_MODULE_ID) => {
                7 * i32::from(dual::promotion_elements(role).any(|element| {
                    hand.iter()
                        .copied()
                        .map(&self.card_def)
                        .filter(|&(e, _)| e == element)
                        .map(|(_, level)| level)
                        .sum::<i32>()
                        >= dual::PROMOTION_LEVEL as i32
                }))
            }
            _ => 0,
        }
    }
}

// 每一行只需看可見牌中最高的一張，相剋順序與規則引擎共用。
pub(super) fn can_bind(cards: &[(Element, i32)]) -> bool {
    let high = OVERCOMING_CYCLE.map(|e| {
        cards
            .iter()
            .filter(|&&(el, _)| el == e)
            .map(|&(_, l)| l)
            .max()
            .unwrap_or_default()
    });
    (0..5).any(|start| {
        let trio = [0, 1, 2].map(|n| high[(start + n) % 5]);
        !trio.contains(&0) && trio.iter().sum::<i32>() >= 10
    })
}
