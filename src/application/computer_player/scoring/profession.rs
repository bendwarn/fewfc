use super::{Scoring, hand::HandComposition};
use crate::domain::{
    CardInstanceId, Command, Element, JianghuStateKind, PlayerId, ProfessionId, SpiritKind,
};
use crate::rules::{FormationDef, dark, dual, hero, jianghu, profession};

impl<F: Fn(CardInstanceId) -> (Element, i32)> Scoring<'_, F> {
    pub(super) fn profession_of(&self, owner: &PlayerId) -> Option<&ProfessionId> {
        self.view
            .professions
            .iter()
            .find(|entry| &entry.player == owner)
            .map(|entry| &entry.profession)
    }

    pub(super) fn poison_turns(&self, target: &PlayerId) -> u32 {
        self.view
            .jianghu_states
            .iter()
            .find(|state| &state.owner == target && state.kind == JianghuStateKind::Poison)
            .map_or(0, |state| state.remaining_turns)
    }

    pub(super) fn profession_change_value(
        &self,
        profession: &ProfessionId,
        paid: &[CardInstanceId],
    ) -> i32 {
        let prior = self.profession_of(self.player);
        let previous_value = prior.map_or(0, |id| self.profession_value(self.player, id));
        let mut kept = self.visible_hand(self.player).0;
        kept.retain(|card| !paid.contains(card));
        let turns = self.poison_turns(self.next);
        let poison_change = self.poison_pressure_from(self.next, turns, Some(profession))
            - self.poison_pressure_from(self.next, turns, prior);
        let transform = self
            .transformation(profession, paid)
            .map_or(0, |(kind, power)| self.spirit_replacement(kind, power));
        self.profession_value_with_hand(self.player, profession, &kept) + transform
            - previous_value
            - self.side(self.next) * poison_change
            + self.profession_hand_value(self.player, Some(profession), &kept)
            - self.profession_hand_value(self.player, prior, &kept)
    }

    fn transformation(
        &self,
        id: &ProfessionId,
        paid: &[CardInstanceId],
    ) -> Option<(SpiritKind, u32)> {
        if id.as_str() != dark::DEMON_SPIRIT_MASTER_ID {
            return None;
        }
        let spirit = self
            .view
            .spirits
            .iter()
            .find(|s| &s.player == self.player)?;
        let level = self.effective_level_sum(&[*paid.first()?]);
        Some((dark::transformed_spirit(level as u32)?, spirit.power))
    }

    // 上家有機會交換生命時，風行者能留下土牌於下一回合用幻化換回來。
    fn cycle_reply(&self, owner: &PlayerId, hand: &[CardInstanceId], confirmed_only: bool) -> i32 {
        let previous = self.previous_before(owner);
        let lead = self.hp(self.team_of(owner)) - self.hp(self.team_of(previous));
        if lead <= 0
            || self.status_on(previous, "CannotAct")
            || (self.view.environment == Some(Element::Wood)
                && self
                    .view
                    .enabled_rule_modules
                    .iter()
                    .any(|m| m.as_str() == crate::domain::FIVE_DIRECTIONS_LEGEND_MODULE_ID))
            || hand.len() < 2
            || hand
                .iter()
                .filter(|&&c| (self.card_def)(c).0 == Element::Earth)
                .count()
                != 1
        {
            return 0;
        }
        let proficient = hero::profession_has_ability(
            &self.view.enabled_rule_modules,
            self.profession_of(previous),
            hero::ProfessionAbility::FiveElementsCycleProficiency,
        ) && !self.status_on(previous, crate::rules::pouch::LURE_PLAYER_STATUS);
        let required = if proficient { 4 } else { 5 };
        let (known, unknown) = self.visible_hand(previous);
        let distinct = super::hand::ELEMENTS
            .into_iter()
            .filter(|&e| known.iter().any(|&card| (self.card_def)(card).0 == e))
            .count() as i32;
        if distinct + unknown < required || (confirmed_only && distinct < required) {
            return 0;
        }
        if distinct >= required {
            lead.min(60)
        } else {
            lead.min(60) / 4
        }
    }

    pub(in crate::application::computer_player) fn targeted_change(
        &self,
        command: &Command,
    ) -> bool {
        let Command::ChangeProfession {
            profession, cards, ..
        } = command
        else {
            return false;
        };
        match profession.as_str() {
            hero::WINDWALKER_ID => {
                let mut kept = self.visible_hand(self.player).0;
                kept.retain(|c| !cards.contains(c));
                self.cycle_reply(self.player, &kept, true) > 0
            }
            dark::DEMON_SPIRIT_MASTER_ID => {
                matches!(
                    self.transformation(profession, cards),
                    Some((SpiritKind::Death, _))
                ) && self.shared_fate_threat(self.player)
                    && !self
                        .view
                        .spirits
                        .iter()
                        .any(|s| &s.player == self.player && s.spirit == SpiritKind::Death)
            }
            hero::WARRIOR_ID => self.profession_defence(self.player, hero::WARRIOR_ID) > 0,
            _ => false,
        }
    }

    pub(super) fn profession_hand_value(
        &self,
        owner: &PlayerId,
        id: Option<&ProfessionId>,
        hand: &[CardInstanceId],
    ) -> i32 {
        let Some(id) = id else { return 0 };
        let school = self.school_hand_value(Some(id), hand);
        let assets = self.assets_for(id);
        // 轉職、選擇留牌與搜尋終點共用同一筆配牌價值。
        let ready = self.can_form(owner, hand, assets.formations.iter());
        school.max(6 * i32::from(ready))
    }

    // 同命不會因一般攻擊傷害而觸發。只對可見牌能湊出的扣血效果給予反制優先權。
    pub(super) fn shared_fate_threat(&self, owner: &PlayerId) -> bool {
        let team = self.team_of(owner);
        if self.team_of(self.next_after(owner)) == team {
            return false;
        }
        self.view.turn_order.iter().any(|source| {
            if self.team_of(source) == team
                || self.status_on(source, "CannotAct")
                || self.status_on(source, crate::rules::pouch::LURE_PLAYER_STATUS)
            {
                return false;
            }
            let known = self.visible_hand(source).0;
            if known.is_empty() {
                return false;
            }
            let assets = self.profession_of(source).map(|id| self.assets_for(id));
            let threats = assets.iter().flat_map(|a| &a.formations).filter(|f| {
                let target = match f.id.as_str() {
                    dark::AFTERIMAGE_SLASH
                    | dark::BERSERK_AFTERIMAGE_SLASH
                    | "shadow-assault"
                    | "instant-shadow-death" => self.previous_before(source),
                    dark::DARK_RADIANCE
                    | dark::DARK_CHAOS
                    | dark::DARK_CYCLE
                    | "holy-wind"
                    | dual::BIND
                    | jianghu::THOUSAND_POISON_HAND => self.next_after(source),
                    _ => return false,
                };
                self.team_of(target) == team
                    && !self.state.is_some_and(|s| {
                        crate::rules::environment_makes_formation_ineffective(s, &f.id)
                    })
            });
            let severing = self.view.environment.and_then(|_| {
                self.formation_registry()
                    .formation("void-meridian-severing")
            });
            self.can_form(source, &known, threats.chain(severing))
        })
    }

    fn can_form<'a>(
        &self,
        owner: &PlayerId,
        hand: &[CardInstanceId],
        formations: impl Iterator<Item = &'a FormationDef> + Clone,
    ) -> bool {
        if hand.is_empty() || formations.clone().next().is_none() {
            return false;
        }
        let matcher = self
            .matcher
            .get_or_init(crate::rules::base_formation_matcher);
        let residual = self
            .state
            .and_then(|s| crate::rules::confluence::residual_card_facts(s, owner));
        super::super::commands::card_selections(hand, 1, hand.len().min(5), false)
            .iter()
            .any(|selection| {
                let facts = selection
                    .iter()
                    .map(|&card| {
                        let (element, level) = (self.card_def)(card);
                        crate::rules::SubmittedCardFacts {
                            element,
                            level: crate::domain::EffectiveCardLevel::new(level as u32),
                        }
                    })
                    .collect::<Vec<_>>();
                formations
                    .clone()
                    .any(|formation| matcher.matches_formation(formation, residual, &facts))
            })
    }

    pub(super) fn profession_opportunity(
        &self,
        owner: &PlayerId,
        id: &ProfessionId,
        hand: &[CardInstanceId],
        reserve: i32,
    ) -> i32 {
        let legendary = profession::is_legendary(id);
        let role = id.as_str();
        if matches!(role, dual::BATTLE_MAGE | dual::WAR_SEEKER) {
            return self.profession_defence(owner, hero::WARRIOR_ID);
        }
        let revised = self.view.rule_version == crate::domain::RuleVersion::Test;
        if !legendary
            && !(revised
                && matches!(
                    role,
                    dual::SHADOW_SEEKER
                        | dual::ILLUSION_WALKER
                        | dual::MAGE_MESMER
                        | jianghu::INK_SEEKER_ID
                ))
            && !hero::is_first_tier(id)
            && !matches!(role, hero::WAR_GOD_ID | jianghu::POISONER_ID)
        {
            return 0;
        }
        let previous = self.previous_before(owner);
        let next = self.next_after(owner);
        let rival_ahead = self.team_of(previous) != self.team_of(owner);
        let rival_behind = self.team_of(next) != self.team_of(owner);
        let cards = hand.iter().copied().map(&self.card_def).collect::<Vec<_>>();
        let level_count = |level| {
            cards
                .iter()
                .filter(|&&(_, printed)| printed == level)
                .count()
        };
        let element_count = |wanted| {
            cards
                .iter()
                .filter(|&&(element, _)| element == wanted)
                .count()
        };
        let draws = self
            .state
            .map_or(2, |state| {
                if revised {
                    crate::rules::base::turn_draw_count(state, owner, cards.len()).saturating_sub(1)
                } else {
                    state
                        .base_draw
                        .min(state.hand_limit.saturating_sub(cards.len()))
                }
            })
            .min(5)
            * usize::from(!self.status_on(owner, "CannotDraw"));
        let reflects_or_blocks_attack = |id| {
            matches!(
                id,
                "defense"
                    | "dao-defense"
                    | "countershock"
                    | "magic-shock"
                    | jianghu::FLOWING_SHADOW_SWORD
            )
        };
        let counter =
            self.view.covered_passives.iter().any(|entry| {
                &entry.owner == previous
                    && entry
                        .formation_id
                        .as_deref()
                        .is_none_or(reflects_or_blocks_attack)
            }) || self.view.counter_effects.iter().any(|entry| {
                &entry.owner == previous && reflects_or_blocks_attack(&entry.effect_id)
            });
        let defence = self.profession_defence(owner, role);
        let protection = if legendary && rival_behind && self.hp(self.team_of(next)) > 20 {
            let (known, _) = self.visible_hand(next);
            let low = [1, 2].map(|level| {
                known
                    .iter()
                    .filter(|&&card| self.level(card) == level)
                    .count()
            });
            // 下家保留低階虛空返璞術的配牌時，免於破職才有額外價值。
            6 * low.into_iter().max().unwrap_or(0).saturating_sub(1).min(2) as i32
        } else {
            0
        };
        let opportunity = match role {
            // 轉職要花一次主行動，依付完牌後下一回合可用的招式估值。
            dual::SHADOW_SEEKER => {
                let high = super::hand::ELEMENTS.map(|e| {
                    cards
                        .iter()
                        .filter(|&&(element, _)| element == e)
                        .map(|&(_, level)| level)
                        .max()
                        .unwrap_or(0)
                });
                let pair = (0..5)
                    .map(|i| [high[i], high[(i + 1) % 5]])
                    .filter(|pair| !pair.contains(&0))
                    .map(|[a, b]| 3 * (a + b))
                    .max()
                    .unwrap_or(0);
                let full = HandComposition::new(cards.iter().copied()).generating_recovery();
                let points = (pair.max(full) + 1) / 2;
                let drain = if rival_ahead {
                    self.health_change(self.team_of(owner), points)
                        + self.health_loss(self.team_of(previous), points)
                } else {
                    0
                };
                let bind = if rival_behind && super::schools::can_bind(&cards) {
                    self.health_loss(self.team_of(next), 15) + self.hand_size(next) * 3
                } else {
                    0
                };
                drain.max(bind) / 2
            }
            dual::ILLUSION_WALKER if rival_ahead => {
                let sword = cards
                    .iter()
                    .enumerate()
                    .any(|(i, card)| cards[..i].contains(card));
                if sword {
                    self.profession_attack_opportunity(previous, 20) + self.sword_value(owner) / 2
                } else {
                    6 * i32::from(counter)
                }
            }
            dual::MAGE_MESMER if rival_ahead && cards.len() + draws >= 2 => {
                let best = super::hand::ELEMENTS
                    .into_iter()
                    .map(|e| self.estimated_attack_points(Some(e), 12, None))
                    .max()
                    .unwrap_or(0);
                self.profession_attack_opportunity(previous, best)
                    + 6 * i32::from(level_count(1) > 0)
            }
            jianghu::INK_SEEKER_ID | jianghu::BOOK_IMMORTAL_ID if revised && rival_ahead => {
                let book = role == jianghu::BOOK_IMMORTAL_ID;
                let pool = self.profession_draw_pool(owner, draws);
                let chance = |rank| {
                    filling_chance(
                        level_count(rank),
                        1,
                        draws,
                        if rank == 5 { 0.16 } else { 0.2 },
                        pool.as_deref(),
                        |(_, level)| level == rank,
                    )
                };
                let wind = self.profession_attack_opportunity(previous, 10)
                    + 6 * i32::from(cards.iter().any(|&(e, level)| {
                        matches!(e, Element::Wood | Element::Water) && level != 3
                    }));
                let water =
                    self.profession_attack_opportunity(previous, 5) + if book { 12 } else { 5 };
                let heaven = if book {
                    self.health_loss(self.team_of(previous), 20) * 2 / 3
                } else {
                    0
                };
                // 每回合只能出一招，估算備用扇法補上沒有主力牌的機會。
                let attack =
                    chance(3) * f64::from(wind) + (1.0 - chance(3)) * chance(1) * f64::from(water);
                (chance(5) * f64::from(heaven)).max(attack).round() as i32 + 6 * i32::from(book)
            }
            hero::WARRIOR_ID if rival_ahead => {
                let metal = element_count(Element::Metal);
                5 * i32::from(metal > 0) + (self.shield(previous) / 8).min(10)
            }
            hero::SEEKER_ID => {
                let hand = HandComposition::new(cards.iter().copied());
                (hand.generating_recovery() / 3).min(9)
                    + 6 * i32::from(
                        self.view.enabled_rule_modules.iter().any(|module| {
                            module.as_str() == crate::domain::DISCARD_RETRIEVAL_MODULE_ID
                        }) && self.hp(self.team_of(owner)) >= 20,
                    )
            }
            hero::MESMER_ID if rival_ahead && cards.len() >= 2 => {
                // 水牌已付掉時，仍可將其他配牌交給幻術來應對環境。
                let printed_best = cards
                    .iter()
                    .map(|&(element, level)| {
                        self.estimated_attack_points(Some(element), level + 4, None)
                    })
                    .max()
                    .unwrap_or(0);
                let flexible = super::hand::ELEMENTS
                    .into_iter()
                    .map(|element| self.estimated_attack_points(Some(element), 9, None))
                    .max()
                    .unwrap_or(0);
                3 + (flexible - printed_best).clamp(0, 12)
            }
            hero::MAGE_ID if rival_ahead => {
                8 * i32::from(
                    super::hand::ELEMENTS
                        .into_iter()
                        .any(|element| element_count(element) >= 2),
                )
            }
            hero::WINDWALKER_ID if rival_ahead && counter => {
                let reply = self.cycle_reply(owner, hand, false);
                let chip = cards
                    .iter()
                    .filter(|&&(_, level)| level + 4 <= 15)
                    .map(|&(element, level)| {
                        self.estimated_attack_points(Some(element), level + 4, None)
                    })
                    .max()
                    .unwrap_or(0);
                reply.max(chip.min(15) * 2)
            }
            hero::WINDWALKER_ID if rival_ahead => self.cycle_reply(owner, hand, false),
            hero::IMMORTAL_ID if rival_ahead => {
                let pool = self.profession_draw_pool(owner, draws);
                let same_level = |level, density| {
                    filling_chance(
                        level_count(level),
                        3,
                        draws,
                        density,
                        pool.as_deref(),
                        |(_, r)| r == level,
                    )
                };
                let arrow = (1..=5)
                    .map(|level| same_level(level, if level == 5 { 0.16 } else { 0.2 }))
                    .fold(0.0, f64::max);
                let bow = same_level(5, 0.16);
                let sustain = if self.status_on(owner, "CannotDraw") {
                    0
                } else {
                    10
                };
                let arrow_value = self.profession_attack_opportunity(previous, 20) + sustain;
                let bow_value = self.profession_attack_opportunity(previous, 60);
                (arrow * f64::from(arrow_value) + bow * f64::from((bow_value - arrow_value).max(0)))
                    .round() as i32
            }
            hero::SAINT_ID => {
                let pool = self.profession_draw_pool(owner, draws);
                let light = filling_chance(
                    level_count(2) + level_count(4),
                    1,
                    draws,
                    0.4,
                    pool.as_deref(),
                    |(_, rank)| matches!(rank, 2 | 4),
                );
                let light_value = if rival_ahead {
                    self.profession_attack_opportunity(previous, 10) + 12
                } else {
                    0
                };
                let wind = filling_chance(
                    level_count(4),
                    3,
                    draws,
                    0.2,
                    pool.as_deref(),
                    |(_, rank)| rank == 4,
                );
                let wind_value = if rival_behind {
                    self.health_loss(self.team_of(next), 20) / 2 + 3 * self.hand_size(next).min(4)
                } else {
                    0
                };
                (light * f64::from(light_value))
                    .max(wind * f64::from(wind_value))
                    .round() as i32
            }
            jianghu::POISONER_ID | jianghu::POISON_SAINT_ID if rival_behind => {
                let ongoing = self.poison_turns(next);
                let pool = self.profession_draw_pool(owner, draws);
                let dart = filling_chance(
                    element_count(Element::Metal),
                    1,
                    draws,
                    0.2,
                    pool.as_deref(),
                    |(element, _)| element == Element::Metal,
                );
                let extra_poison =
                    self.poison_pressure_from(next, ongoing.saturating_add(1), Some(id))
                        - self.poison_pressure_from(next, ongoing, Some(id));
                // 毒能繞過防護罩，已足以致勝的中毒則不用再加一層。
                let pressure =
                    f64::from(extra_poison + self.shield(next).min(40) * extra_poison / 50) * dart;
                let decree = if role == jianghu::POISON_SAINT_ID
                    && self.hp(self.team_of(next)) <= 40
                    && extra_poison > 0
                {
                    filling_chance(
                        level_count(1),
                        1,
                        draws,
                        0.22,
                        pool.as_deref(),
                        |(_, rank)| rank == 1,
                    ) * 60.0
                } else {
                    0.0
                };
                pressure.max(decree).round() as i32
            }
            _ => 0,
        };
        let readiness = 50 + reserve.clamp(0, 50);
        defence + protection + opportunity * readiness / 100
    }

    fn profession_draw_pool(&self, owner: &PlayerId, draws: usize) -> Option<Vec<(Element, i32)>> {
        let remaining = self.state?.deck_for(owner)?.len();
        // 牌堆縮小時，公開棄牌對補牌機會的影響較大。
        (draws > 0 && (draws..=24).contains(&remaining))
            .then(|| self.visible_belief()?.deck_pool(owner))
            .flatten()
    }

    fn profession_attack_opportunity(&self, target: &PlayerId, points: i32) -> i32 {
        let shield = self.shield(target);
        if shield > 0 {
            self.shield_value(target, shield) - self.shield_value(target, (shield - points).max(0))
        } else {
            self.health_loss(self.team_of(target), points) / 2
        }
    }

    fn profession_defence(&self, owner: &PlayerId, role: &str) -> i32 {
        let halves_weapon = matches!(role, hero::WARRIOR_ID | hero::WAR_GOD_ID | hero::HERO_ID);
        let resisted = match role {
            hero::WARRIOR_ID | hero::WAR_GOD_ID => None,
            hero::HERO_ID => Some(Element::Metal),
            hero::BENEVOLENT_ID => Some(Element::Wood),
            hero::HERMIT_ID => Some(Element::Water),
            hero::SAGE_ID => Some(Element::Fire),
            hero::MARTIAL_ARTIST_ID => Some(Element::Earth),
            _ => return 0,
        };
        let next = self.next_after(owner);
        if self.team_of(next) == self.team_of(owner)
            || self.shield(owner) > 0
            || self.attack_prevented(next)
            || self.status_on(next, "CannotAct")
        {
            return 0;
        }
        let (known, _) = self.visible_hand(next);
        let hand = HandComposition::new(known.iter().copied().map(&self.card_def));
        let previous = self.elemental_attack_before_reply(owner);
        let (before, after) = hand
            .attacks()
            .fold((0, 0), |(before, after), (element, points)| {
                let points = self.estimated_attack_points(element, points, previous);
                let reduced = if element.is_none() && halves_weapon {
                    (points + 1) / 2
                } else if resisted.is_some() && element == resisted {
                    0
                } else {
                    points
                };
                (before.max(points), after.max(reduced))
            });
        (self.health_loss(self.team_of(owner), before)
            - self.health_loss(self.team_of(owner), after))
            / 3
    }
}

fn filling_chance(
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

    #[test]
    fn profession_hand_uses_registered_patterns_after_payment() {
        use crate::application::computer_player::Decision;
        use crate::domain::{GameSetup, GameState, RuleVersion};
        use crate::public_view::{Viewer, state_for};
        use crate::rules::{OfficialRules, confluence};
        use Element::*;

        let actor = PlayerId::new("p1");
        for version in [RuleVersion::V5_16, RuleVersion::V5_17, RuleVersion::Test] {
            let mut setup = GameSetup::two_player(actor.clone(), PlayerId::new("p2"), 200);
            setup.rule_version = version;
            setup.enabled_rule_modules = OfficialRules::new()
                .resolve_version_modules(version, None)
                .unwrap();
            for (id, faces, keep, split) in [
                // 暗黑光芒的四張牌合計恰為十級。付掉火２便無法成陣。
                (
                    dark::DARK_WALKER_ID,
                    vec![(Metal, 3), (Metal, 3), (Water, 2), (Fire, 2), (Wood, 1)],
                    vec![5],
                    vec![4],
                ),
                // 晴風士兩種付牌都連號，但只有付３４會留下另一組連號。
                (
                    confluence::CLEAR_WIND_ADEPT_ID,
                    vec![(Wood, 1), (Metal, 2), (Wood, 3), (Fire, 4)],
                    vec![3, 4],
                    vec![2, 3],
                ),
            ] {
                let mut game = GameState::from_setup(&setup);
                let job = ProfessionId::new(id);
                let cards = (1..=faces.len() as u64)
                    .map(CardInstanceId::new)
                    .collect::<Vec<_>>();
                *game.hand_mut(&actor).unwrap() = cards.clone();
                let decision = Decision {
                    player: actor.clone(),
                    view: state_for(&game, Viewer::Player(actor.clone())),
                    candidates: vec![],
                };
                let scoring = Scoring::new(&decision, |card| faces[card.as_u64() as usize - 1]);
                let evaluate = |cost: Vec<u64>| {
                    let paid = cost
                        .into_iter()
                        .map(CardInstanceId::new)
                        .collect::<Vec<_>>();
                    let kept = cards
                        .iter()
                        .copied()
                        .filter(|c| !paid.contains(c))
                        .collect::<Vec<_>>();
                    (
                        scoring.profession_change_value(&job, &paid),
                        scoring.profession_hand_value(&actor, Some(&job), &kept),
                    )
                };
                let (better, ready) = evaluate(keep);
                let (worse, broken) = evaluate(split);
                assert!(
                    better > worse && ready > 0 && broken == 0,
                    "{version:?} {id} {better} {worse} {ready} {broken}"
                );
            }
        }
    }

    #[test]
    fn profession_draw_forecast_does_not_draw_the_same_card_twice() {
        let pool = [(Element::Wood, 5); 3]
            .into_iter()
            .chain([(Element::Fire, 1); 2])
            .collect::<Vec<_>>();
        let probability = filling_chance(1, 3, 2, 0.16, Some(&pool), |(_, level)| level == 5);
        assert!((probability - 0.3).abs() < 1e-9);
        assert_eq!(
            filling_chance(2, 3, 1, 0.16, Some(&pool[..3]), |(_, level)| level == 5),
            1.0
        );
    }
}
