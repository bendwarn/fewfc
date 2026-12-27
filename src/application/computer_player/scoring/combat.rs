use super::{GOLDEN_CICADA_STATUS, Scoring, WATCH_FIRE_STATUS, WIN_VALUE};
use crate::domain::{
    CardInstanceId, GameState, PlayerId, PlayerSpirit, SpiritKind, SpiritSkill, TeamId,
};
use crate::rules::SpiritSkillEffect;
use crate::rules::pouch::LURE_SPIRIT_STATUS;
use crate::rules::spirit::{player_facing_effect, skill_cost, skills_for};

const SPIRIT_SKILL_WEIGHTS: [i32; 6] = [45, 42, 37, 29, 20, 11];

pub(in crate::application::computer_player) struct DamageProgress<'a> {
    own: TeamPressure<'a>,
    opponent: TeamPressure<'a>,
}

struct TeamPressure<'a> {
    team: &'a TeamId,
    initial_hp: i32,
    danger: i32,
}

impl DamageProgress<'_> {
    pub(in crate::application::computer_player) fn score(&self, state: &GameState) -> i32 {
        let pressure = |baseline: &TeamPressure<'_>| {
            state
                .hp
                .iter()
                .find(|entry| &entry.team == baseline.team)
                .map_or(0, |entry| {
                    damage_bonus(baseline.initial_hp, entry.hp, baseline.danger)
                })
        };
        pressure(&self.opponent) - pressure(&self.own)
    }
}

fn damage_bonus(before: i32, after: i32, danger: i32) -> i32 {
    let after = after.min(before);
    // 將危險範圍之外的傷害補到每點三分，回復仍依生命曲線計價。
    (before.max(danger) - after.max(danger)) + (before.max(2 * danger) - after.max(2 * danger))
}

impl<'a, F: Fn(CardInstanceId) -> (crate::domain::Element, i32)> Scoring<'a, F> {
    pub(super) fn team_of(&self, player: &PlayerId) -> &TeamId {
        &self
            .view
            .players
            .iter()
            .find(|seat| &seat.id == player)
            .unwrap()
            .team
    }

    fn health_danger(&self, team: &TeamId) -> i32 {
        self.view
            .players
            .iter()
            .filter(|seat| &seat.team == team)
            .map(|seat| {
                let attacker = self.next_after(&seat.id);
                let direct = self
                    .view
                    .spirits
                    .iter()
                    .find(|spirit| {
                        &spirit.player == attacker
                            && spirit.spirit == SpiritKind::Metal
                            && !self.status_on(attacker, LURE_SPIRIT_STATUS)
                            && self.team_of(attacker) != team
                    })
                    .map_or(0, |spirit| match spirit.power {
                        6.. => 40,
                        2.. => 10,
                        _ => 0,
                    });
                self.incoming_attack(&seat.id) + direct
            })
            .max()
            .unwrap_or(0)
            .max(10)
    }

    pub(super) fn health_value(&self, team: &TeamId, hp: i32) -> i32 {
        let danger = self.health_danger(team);
        // 危險、緩衝與安全區間的邊際回復價值分別為五、二與一分。
        hp - (2 * danger - hp).max(0) - 3 * (danger - hp).max(0)
    }

    pub(in crate::application::computer_player) fn damage_progress(&self) -> DamageProgress<'a> {
        let baseline = |team: &'a TeamId| TeamPressure {
            team,
            initial_hp: self.hp(team),
            danger: self.health_danger(team),
        };
        DamageProgress {
            own: baseline(self.team),
            opponent: baseline(self.opponent),
        }
    }

    pub(super) fn health_change(&self, team: &TeamId, change: i32) -> i32 {
        let hp = self.hp(team);
        let after = hp.saturating_add(change).clamp(0, self.hp_cap(team));
        self.health_value(team, after) - self.health_value(team, hp)
    }

    pub(super) fn health_loss(&self, team: &TeamId, amount: i32) -> i32 {
        let hp = self.hp(team);
        let damage = amount.clamp(0, hp);
        let danger = self.health_danger(team);
        let dangerous_damage = damage.min((danger - (hp - damage)).max(0));
        3 * damage + 2 * dangerous_damage
    }

    pub(super) fn damage_to_team(&self, team: &TeamId, amount: i32) -> i32 {
        let terminal = amount > 0
            && amount >= self.hp(team)
            && !self.view.spirits.iter().any(|spirit| {
                spirit.spirit == SpiritKind::Wood
                    && spirit.power == 6
                    && self.team_of(&spirit.player) == team
                    && !self.status_on(&spirit.player, LURE_SPIRIT_STATUS)
            });
        let loss = self.health_loss(team, amount) + WIN_VALUE * i32::from(terminal);
        if team == self.team { -loss } else { loss }
    }

    pub(super) fn damage_for_each_team(
        &self,
        amount: i32,
        affected: impl Fn(&PlayerId) -> bool,
    ) -> i32 {
        [self.team, self.opponent]
            .into_iter()
            .map(|team| {
                let affected_seats = self
                    .view
                    .players
                    .iter()
                    .filter(|seat| &seat.team == team && affected(&seat.id))
                    .count() as i32;
                self.damage_to_team(team, amount * affected_seats)
            })
            .sum()
    }

    pub(super) fn attack_prevented(&self, player: &PlayerId) -> bool {
        self.status_on(player, "SpiritStoneShield")
            || (!self.status_on(player, GOLDEN_CICADA_STATUS)
                && self.status_on(player, WATCH_FIRE_STATUS))
    }

    pub(super) fn incoming_attack(&self, target: &PlayerId) -> i32 {
        let values = self.incoming_attacks.get_or_init(|| {
            self.view
                .turn_order
                .iter()
                .map(|owner| {
                    let attacker = self.next_after(owner);
                    if self.team_of(attacker) == self.team_of(owner)
                        || self.status_on(attacker, "CannotAct")
                        || self.attack_prevented(attacker)
                    {
                        return 0;
                    }
                    self.hand_attack_pressure(attacker)
                })
                .collect()
        });
        let seat = self
            .view
            .turn_order
            .iter()
            .position(|player| player == target)
            .unwrap();
        values[seat]
    }

    pub(super) fn shield_value(&self, owner: &PlayerId, shield: i32) -> i32 {
        if shield <= 0 {
            return 0;
        }
        // 防護罩即使只剩一點也能吸收一次攻擊。厚度另計吸收後繼續留場的價值。
        let team = self.team_of(owner);
        let attack = self.incoming_attack(owner);
        let hp = self.hp(team);
        let prevented = -self.health_change(team, -attack);
        let lethal_pressure = if hp > 0 && attack >= hp {
            12 + 4 * (attack - hp)
        } else {
            0
        };
        (prevented + lethal_pressure) / 3 + shield / 2
    }

    pub(super) fn shield_change(&self, owner: &PlayerId, before: i32, after: i32) -> i32 {
        self.side(owner) * (self.shield_value(owner, after) - self.shield_value(owner, before))
    }

    pub(super) fn spirit_reserve(&self, owner: &PlayerId, kind: SpiritKind, power: u32) -> i32 {
        if power == 0 {
            return 0;
        }
        let target = self.previous_before(owner);
        let next = self.next_after(owner);
        let own_team = self.team_of(owner);
        let target_team = self.team_of(target);
        let skill_values = skills_for(kind)
            .into_iter()
            .map(|skill| {
                let effect = player_facing_effect(skill);
                let value = match effect {
                    SpiritSkillEffect::DamagePreviousTeam { amount } if target_team != own_team => {
                        self.health_loss(target_team, amount as i32)
                    }
                    SpiritSkillEffect::RecoverOwnTeam { amount } => {
                        let available = self.health_change(own_team, amount as i32);
                        if skill == SpiritSkill::Bloom && power == skill_cost(skill) {
                            // 滿靈力木靈也能在遭受致命傷害時自動綻放。
                            available.max(self.incoming_attack(owner).min(amount as i32) * 2)
                        } else {
                            available
                        }
                    }
                    SpiritSkillEffect::DiscardSelectedCardAndIncreaseTurnDraw { amount } => {
                        let (cards, unknown) = self.visible_hand(owner);
                        cards
                            .iter()
                            .map(|&card| self.level(card))
                            .chain((unknown > 0).then_some(super::position::UNKNOWN_CARD_VALUE))
                            .min()
                            .map_or(0, |cost| {
                                let kept = (self.hand_size(owner) as usize).saturating_sub(2);
                                self.extra_draw_value(owner, kept, amount as usize) - cost
                            })
                    }
                    SpiritSkillEffect::IncreaseTurnDraw { amount } => self.extra_draw_value(
                        owner,
                        (self.hand_size(owner) as usize).saturating_sub(1),
                        amount as usize,
                    ),
                    SpiritSkillEffect::InterpretSelectedCardLevel => {
                        let (cards, unknown) = self.visible_hand(owner);
                        let lowest = cards.iter().map(|&card| self.level(card)).min();
                        let desired_level = if skill == SpiritSkill::Glimmer { 3 } else { 5 };
                        4 * lowest
                            .or((unknown > 0).then_some(3))
                            .map_or(0, |level| (desired_level - level).max(0))
                    }
                    SpiritSkillEffect::ProtectNextPlayerFromAttack => {
                        -self.health_change(own_team, -self.incoming_attack(owner))
                    }
                    SpiritSkillEffect::SetOwnShield { amount } => {
                        self.shield_value(owner, amount as i32)
                            - self.shield_value(owner, self.shield(owner))
                    }
                    SpiritSkillEffect::InspectRandomNextPlayerHandCards { count }
                        if self.team_of(next) != own_team =>
                    {
                        2 * (count as i32).min(self.visible_hand(next).1)
                    }
                    SpiritSkillEffect::DiscardNextPlayerDeckAndDamageByHighestLevel {
                        multiplier,
                        ..
                    } if self.team_of(next) != own_team => {
                        self.health_loss(self.team_of(next), 4 * multiplier as i32)
                    }
                    _ => 0,
                };
                (skill_cost(skill), value.max(0))
            })
            .collect::<Vec<_>>();
        let has_three_power_skill = skill_values.iter().any(|&(cost, _)| cost == 3);
        let ready_weight = SPIRIT_SKILL_WEIGHTS[0];
        let best = skill_values
            .iter()
            .map(|&(cost, value)| {
                let charges_needed = cost.saturating_sub(power) as usize;
                let first_use = value * SPIRIT_SKILL_WEIGHTS[charges_needed.min(5)];
                let remaining = power.saturating_sub(cost);
                let second_use = if has_three_power_skill && remaining > 0 {
                    // 靈力有剩才能保留精靈，下一回合仍付得起的技能折算成延後收益。
                    skill_values
                        .iter()
                        .filter(|&&(cost, _)| cost <= remaining)
                        .map(|&(_, value)| value)
                        .max()
                        .unwrap_or(0)
                        * ready_weight
                        * ready_weight
                        / 100
                } else {
                    0
                };
                first_use + second_use
            })
            .max()
            .unwrap_or(0);
        let skill_reserve = (best + 50 * i32::from(has_three_power_skill)) / 100;
        let availability = if self.status_on(owner, LURE_SPIRIT_STATUS) {
            2
        } else {
            1
        };
        let shared_fate = if kind == SpiritKind::Death && self.shared_fate_threat(owner) {
            // 同命只回應陣法效果扣血，下家扣十點，自己仍會受傷。
            self.health_loss(self.team_of(next), 10) / 2
        } else {
            0
        };
        (8 + 2 * power.min(6) as i32 + skill_reserve + shared_fate) / availability
    }

    pub(super) fn spirit_power_change(&self, change: i32) -> i32 {
        self.view
            .spirits
            .iter()
            .find(|spirit| &spirit.player == self.player)
            .map_or(0, |spirit| {
                let after = spirit.power.saturating_add_signed(change).min(6);
                self.spirit_replacement(spirit.spirit, after)
            })
    }

    pub(super) fn summon_value(&self, kind: SpiritKind) -> i32 {
        self.spirit_replacement(kind, 2)
    }

    pub(super) fn summon_or_charge_value(&self, kind: SpiritKind) -> i32 {
        if self
            .view
            .spirits
            .iter()
            .any(|spirit| &spirit.player == self.player && spirit.spirit == kind)
        {
            self.spirit_power_change(2)
        } else {
            self.summon_value(kind)
        }
    }

    pub(super) fn revive_value(&self, element: crate::domain::Element) -> i32 {
        let power = if self.status_on(self.player, LURE_SPIRIT_STATUS) {
            1
        } else {
            1 + self
                .view
                .spirits
                .iter()
                .find(|spirit| &spirit.player == self.player)
                .map_or(0, |spirit| spirit.power.min(5))
        };
        self.spirit_replacement(crate::rules::pouch::spirit_for_element(element), power)
    }

    pub(super) fn spirit_replacement(&self, kind: SpiritKind, power: u32) -> i32 {
        let owner = self.player;
        let spirits = &self.view.spirits;
        let previous = spirits
            .iter()
            .find(|s| &s.player == owner)
            .map_or(0, |s| self.spirit_reserve(owner, s.spirit, s.power));
        let change = self.spirit_reserve(owner, kind, power) - previous;
        if !spirits
            .iter()
            .any(|s| &s.player != owner && self.ally(&s.player))
        {
            return change;
        }
        // 換靈、充能與耗盡靈力都只算風險差額，避免每次換靈重扣雙精靈的代價。
        let mut after = spirits.clone();
        after.retain(|s| &s.player != owner);
        if power > 0 {
            after.push(PlayerSpirit {
                player: owner.clone(),
                spirit: kind,
                power,
            });
        }
        change + self.double_spirit_risk(spirits) - self.double_spirit_risk(&after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::computer_player::Decision;
    use crate::domain::{
        Element, FIVE_DIRECTIONS_LEGEND_MODULE_ID, GameSetup, HERO_SCHOOLS_MODULE_ID, PlayerSpirit,
        RuleModuleId, SPIRIT_MODULE_ID, STAR_MODULE_ID,
    };
    use crate::public_view::{Viewer, state_for};
    use crate::rules::OfficialRules;

    #[test]
    fn three_power_skill_prices_the_next_skill_of_the_surviving_spirit() {
        let player = PlayerId::new("p1");
        let seats = GameSetup::two_player(player.clone(), PlayerId::new("p2"), 100);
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
        let card = CardInstanceId::new(1);
        *state.hand_mut(&player).unwrap() = vec![card];
        for (kind, element) in [
            (SpiritKind::Fire, Element::Fire),
            (SpiritKind::Water, Element::Water),
        ] {
            let reserve = |power| {
                let mut state = state.clone();
                state.spirits.push(PlayerSpirit {
                    player: player.clone(),
                    spirit: kind,
                    power,
                });
                let decision = Decision {
                    player: player.clone(),
                    view: state_for(&state, Viewer::Player(player.clone())),
                    candidates: Vec::new(),
                };
                let scoring = Scoring::new(&decision, |_| (element, 1));
                (
                    scoring.spirit_reserve(&player, kind, power),
                    scoring.spirit_power_change(-3),
                )
            };
            let (at_three, cost_at_three) = reserve(3);
            let (at_four, cost_at_four) = reserve(4);
            let (at_six, cost_at_six) = reserve(6);
            assert_eq!(at_three + cost_at_three, 0);
            assert_eq!(at_four + cost_at_four, reserve(1).0);
            assert_eq!(at_six + cost_at_six, at_three);
            assert!(cost_at_four > cost_at_three);
            // 滿靈力再多三點的用途包含另一回合可用的技能，超過三點靈力的基本分。
            assert!(at_six > at_three + 6, "{kind:?}");
        }
    }
}
