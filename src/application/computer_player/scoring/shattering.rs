//! 團戰中評估虛空碎靈術。只用公開精靈及此席已知的手牌估計下一輪威脅。
use super::{GOLDEN_CICADA_STATUS, Scoring, WATCH_FIRE_STATUS, WIN_VALUE, hand::filling_chance};
use crate::domain::{
    CardInstanceId, Element, PlayerId, PlayerSpirit, SPIRIT_MODULE_ID, SpiritKind,
};
use crate::rules::{dark, dual};

impl<F: Fn(CardInstanceId) -> (Element, i32)> Scoring<'_, F> {
    fn shattering_chance(&self, caster: &PlayerId) -> f64 {
        if self.hand_size(caster) < 3
            || self.denied_turns(caster, "CannotAct") > 0
            || self.view.formation_suppressions.iter().any(|entry| {
                &entry.target == caster
                    && entry.formation_id == "void-spirit-shattering"
                    && Some(entry.expires_on_turn_number) == self.next_action_turn(caster)
            })
        {
            return 0.0;
        }
        let (known, hidden) = self.visible_hand(caster);
        let pool = self.small_deck_pool(caster, hidden as usize);
        // 一般手牌上限五張，不會同時有兩組不同等級的三張。沒有牌池資訊時按平均牌組估計。
        (1..=5)
            .map(|level| {
                let held = known
                    .iter()
                    .filter(|&&card| self.level(card) == level)
                    .count();
                filling_chance(
                    held,
                    3,
                    hidden as usize,
                    0.2,
                    pool.as_deref(),
                    |(_, rank)| rank == level,
                )
            })
            .sum::<f64>()
            .min(1.0)
    }

    pub(super) fn double_spirit_risk(&self, spirits: &[PlayerSpirit]) -> i32 {
        if spirits.iter().filter(|s| self.ally(&s.player)).count() < 2
            || !self
                .view
                .enabled_rule_modules
                .iter()
                .any(|m| m.as_str() == SPIRIT_MODULE_ID)
        {
            return 0;
        }
        // 各對手須獨自湊齊三張同級牌。兩人都能反擊時，只估一次碎靈。
        let mut remaining = 1.0;
        let mut risk = 0.0;
        let mut caster = self.next;
        while caster != self.player && remaining > 0.0 {
            if !self.ally(caster) {
                let chance = self.shattering_chance(caster);
                if chance > 0.0 {
                    // 保留終局分數給已結算的勝負。可能致命的反擊以四十點危急生命估價。
                    let cost = (-self.shattering_value(caster, spirits)).clamp(0, 40 * 5);
                    if cost > 0 {
                        risk += remaining * chance * f64::from(cost);
                        remaining *= 1.0 - chance;
                    }
                }
            }
            caster = self.next_after(caster);
        }
        risk.round() as i32
    }

    // 從目前決策者的角度估計雙方淨損益。實際結算仍交由規則引擎。
    pub(super) fn shattering_value(&self, caster: &PlayerId, spirits: &[PlayerSpirit]) -> i32 {
        let blocked = self.status_on(caster, WATCH_FIRE_STATUS)
            && !self.status_on(caster, GOLDEN_CICADA_STATUS);
        let mut hp_loss = [0, 0];
        let side = |player| usize::from(!self.ally(player));
        let mut value = 0;
        for s in spirits {
            let owner = &s.player;
            if !blocked && (owner == caster || !self.status_on(owner, dual::PROTECTION)) {
                hp_loss[side(owner)] += 20;
            }
            let mut power = s.power.saturating_sub(2);
            if power == 0
                && matches!(s.spirit, SpiritKind::Evil | SpiritKind::Death)
                && let Some(id) = self
                    .profession_of(owner)
                    .filter(|id| id.as_str() == dark::DEMON_SPIRIT_MASTER_ID)
            {
                power = 2;
                value -= self.side(owner) * self.profession_value(owner, id);
            }
            value += self.side(owner)
                * (self.spirit_reserve(owner, s.spirit, power)
                    - self.spirit_reserve(owner, s.spirit, s.power));
        }
        // 只看這次陣法直接扣血的隊伍。破除後復活的死精靈不追溯觸發同命。
        let direct_loss = hp_loss;
        for s in spirits {
            if s.spirit == SpiritKind::Death && s.power > 2 && direct_loss[side(&s.player)] > 0 {
                hp_loss[side(self.next_after(&s.player))] += 10;
            }
        }
        // 所有精靈先失去兩點靈力，滿靈力木精靈也無法自動綻放。
        match (
            hp_loss[0] >= self.hp(self.team),
            hp_loss[1] >= self.hp(self.opponent),
        ) {
            (true, true) => 0,
            (true, false) => -WIN_VALUE,
            (false, true) => WIN_VALUE,
            (false, false) => {
                value + self.health_loss(self.opponent, hp_loss[1])
                    - self.health_loss(self.team, hp_loss[0])
            }
        }
    }
}
