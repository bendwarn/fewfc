use super::{knowledge::HandKnowledge, rollout::SimulationRng};
use crate::domain::{
    CardDefId, CardInstanceDef, CardInstanceId, CardOrigin, EffectiveCardLevel, Element,
    FormationAreaState, FormationInArea, GameState, PassiveTriggerTiming, PendingChoiceKind,
    PendingResolution, PlayerId,
};
use crate::public_view::{
    PublicCardInterpretation, PublicCardRefs, PublicGameState, PublicPendingChoice,
};
use crate::rules::{
    EffectPlan, FormationMatcher, OfficialRules, SubmittedCardFacts, base_formation_matcher,
    official_formation_registry,
};
use std::collections::{BTreeMap, BTreeSet};

type Pool = Option<PlayerId>;

enum Zone {
    SharedDeck,
    Deck(PlayerId),
    Hand(PlayerId),
    Pouch(PlayerId),
    Cover(PlayerId),
}

struct Slots {
    zone: Zone,
    pool: Pool,
    cards: Vec<Option<CardInstanceId>>,
    shuffle: bool,
}

pub(super) struct Belief {
    base: GameState,
    slots: Vec<Slots>,
    pools: BTreeMap<Pool, Vec<CardInstanceId>>,
    viewer: PlayerId,
    passives: Vec<(String, crate::rules::FormationPattern)>,
    matcher: FormationMatcher<'static>,
}

impl Belief {
    pub(super) fn new(
        state: &GameState,
        view: &PublicGameState,
        viewer: &PlayerId,
        knowledge: &HandKnowledge,
        rules: &OfficialRules,
    ) -> Option<Self> {
        // 只重建座位看得到選項，且延續時無需引用其他暫存暗牌的流程。
        let inspected_hand = match (
            view.pending_choice.as_ref(),
            state.pending_resolution.as_ref(),
        ) {
            (None, None) => None,
            (
                Some(PublicPendingChoice::Visible { .. }),
                Some(
                    PendingResolution::SouthSpiritArrayElement { .. }
                    | PendingResolution::MelodyPureFireTarget { .. }
                    | PendingResolution::MelodySplitEarthFormation { .. }
                    | PendingResolution::MelodyPlantEarthMelody { .. }
                    | PendingResolution::MelodyCost { .. },
                ),
            ) => None,
            (
                Some(PublicPendingChoice::Visible {
                    choice: PendingChoiceKind::Card { cards, .. },
                    ..
                }),
                Some(PendingResolution::CentralSpiritArrayCard),
            ) => {
                let seat = view.turn_order.iter().position(|seat| seat == viewer)?;
                let next = &view.turn_order[(seat + 1) % view.turn_order.len()];
                Some((next, cards))
            }
            _ => return None,
        };
        if view.pending_randomness.is_some()
            || !state.turn_draw_pool.is_empty()
            || state.dragon_search_card.is_some()
            || view.card_interpretations.iter().any(|entry| match entry {
                PublicCardInterpretation::ProfessionAbility { card, .. }
                | PublicCardInterpretation::SpiritSkill { card, .. } => card.is_none(),
            })
            || view
                .confluence_card_obligations
                .iter()
                .any(|entry| entry.card.is_none())
        {
            return None;
        }

        let personal = state.uses_personal_decks();
        let pool_for = |player: &PlayerId| personal.then(|| player.clone());
        let mut slots = Vec::new();
        for cover in &view.covered_passives {
            if cover.formation_id.is_none() {
                slots.push(Slots {
                    zone: Zone::Cover(cover.owner.clone()),
                    pool: pool_for(&cover.owner),
                    cards: refs(&cover.cards),
                    shuffle: false,
                });
            }
        }
        for pouch in &view.pouches {
            slots.push(Slots {
                zone: Zone::Pouch(pouch.owner.clone()),
                pool: pool_for(&pouch.owner),
                cards: vec![pouch.card],
                shuffle: false,
            });
        }
        for hand in &view.hands {
            let mut cards = if let Some((_, cards)) =
                inspected_hand.filter(|(target, _)| *target == &hand.player)
            {
                cards.iter().copied().map(Some).collect()
            } else {
                refs(&hand.cards)
            };
            for (slot, card) in cards
                .iter_mut()
                .filter(|card| card.is_none())
                .zip(knowledge.additional_cards(&hand.player, &hand.cards))
            {
                *slot = Some(card);
            }
            slots.push(Slots {
                zone: Zone::Hand(hand.player.clone()),
                pool: pool_for(&hand.player),
                cards,
                shuffle: false,
            });
        }
        for deck in &view.player_decks {
            slots.push(Slots {
                zone: Zone::Deck(deck.player.clone()),
                pool: pool_for(&deck.player),
                cards: refs(&deck.cards),
                shuffle: matches!(deck.cards, PublicCardRefs::Known(_)),
            });
        }
        if !personal {
            slots.push(Slots {
                zone: Zone::SharedDeck,
                pool: None,
                cards: vec![None; view.deck_count],
                shuffle: false,
            });
        }
        let fixed = slots
            .iter()
            .flat_map(|slot| slot.cards.iter().flatten().copied())
            .chain(view.discard.iter().copied())
            // 正在結算的明置陣法已透過公開出牌事件展示，這些牌不在手牌或牌堆中。
            .chain(
                state
                    .formation_areas
                    .iter()
                    .filter_map(|area| {
                        let formation = area.formation.as_ref()?;
                        matches!(formation.state, FormationAreaState::FaceUpResolving)
                            .then_some(formation)
                    })
                    .flat_map(|formation| formation.cards.iter().copied()),
            )
            .chain(
                view.player_discards
                    .iter()
                    .flat_map(|pile| pile.cards.iter().copied()),
            )
            .chain(
                view.covered_passives
                    .iter()
                    .filter(|cover| cover.formation_id.is_some())
                    .flat_map(|cover| refs(&cover.cards).into_iter().flatten()),
            )
            .collect::<BTreeSet<_>>();
        if state.pouch_level_bonuses.iter().any(|bonus| {
            bonus.player != *viewer && bonus.cards.iter().any(|card| !fixed.contains(card))
        }) {
            return None;
        }
        let historical = state
            .last_formation_by_player
            .iter()
            .filter(|(player, last)| {
                !view.covered_passives.iter().any(|cover| {
                    &cover.owner == *player
                        && cover.formation_id.is_none()
                        && state.covered_passive(player).is_some_and(|area| {
                            area.formation_id == last.formation_id && area.cards == last.used_cards
                        })
                })
            })
            .flat_map(|(_, last)| last.used_cards.iter().copied());
        let known = fixed
            .iter()
            .copied()
            .chain(historical)
            .collect::<BTreeSet<_>>();

        let mut base = state.clone();
        // 其他席位的牌組組成是私有的。只保留看過的定義，其餘依合法牌組的先驗補齊。
        base.card_instances.retain(|card| {
            !personal
                || known.contains(&card.instance)
                || card.origin == CardOrigin::Player(viewer.clone())
        });
        let mut open = BTreeMap::<Pool, usize>::new();
        for slot in &slots {
            *open.entry(slot.pool.clone()).or_default() +=
                slot.cards.iter().filter(|card| card.is_none()).count();
        }
        let catalog = personal.then(|| rules.deck_composition_catalog());
        let mut pools = BTreeMap::new();
        for (pool, count) in open {
            let origin = pool.clone().map_or(CardOrigin::Shared, CardOrigin::Player);
            let mut cards = base
                .card_instances
                .iter()
                .filter(|card| card.origin == origin && !fixed.contains(&card.instance))
                .map(|card| card.instance)
                .collect::<Vec<_>>();
            if let (Some(catalog), Some(owner)) = (&catalog, &pool)
                && owner != viewer
            {
                let definitions = base
                    .card_instances
                    .iter()
                    .filter(|card| card.origin == origin)
                    .map(|card| &card.definition)
                    .collect::<Vec<_>>();
                let missing = count.checked_sub(cards.len())?;
                let completion = complete_deck(catalog, &definitions, missing)?;
                let seat = view.turn_order.iter().position(|player| player == owner)? as u64;
                for (definition, copy) in completion {
                    let id = CardInstanceId::new(
                        (1 << 48) + seat * 1024 + definition as u64 * 8 + copy as u64,
                    );
                    if known.contains(&id) {
                        return None;
                    }
                    base.card_instances.push(CardInstanceDef {
                        instance: id,
                        definition: catalog.card_definitions[definition].id.clone(),
                        origin: origin.clone(),
                    });
                    cards.push(id);
                }
            }
            if cards.len() != count {
                return None;
            }
            cards.sort_unstable();
            pools.insert(pool, cards);
        }

        let registry = official_formation_registry(view.rule_version, &view.enabled_rule_modules);
        let mut passives = registry
            .formations()
            .into_iter()
            .filter(|formation| {
                registry
                    .effect_for(formation)
                    .is_some_and(|effect| matches!(effect.plan, EffectPlan::PassiveSpell(_)))
            })
            .map(|formation| (formation.id.clone(), formation.pattern.clone()))
            .collect::<Vec<_>>();
        passives.sort_unstable_by(|left, right| left.0.cmp(&right.0));
        Some(Self {
            base,
            slots,
            pools,
            viewer: viewer.clone(),
            passives,
            matcher: base_formation_matcher(),
        })
    }

    pub(super) fn sample(&self, rng: &mut SimulationRng) -> Option<GameState> {
        let mut world = self.base.clone();
        let mut pools = self.pools.clone();
        for pool in pools.values_mut() {
            let count = pool.len();
            rng.shuffle_prefix(pool, count);
        }
        for slot in &self.slots {
            let pool = pools.get_mut(&slot.pool)?;
            if let Zone::Cover(owner) = &slot.zone {
                self.sample_cover(&mut world, owner, pool, slot.cards.len(), rng)?;
                continue;
            }
            let mut cards = slot
                .cards
                .iter()
                .map(|card| card.or_else(|| pool.pop()))
                .collect::<Option<Vec<_>>>()?;
            if slot.shuffle {
                rng.shuffle_prefix(&mut cards, slot.cards.len());
            }
            match &slot.zone {
                Zone::SharedDeck => world.deck = cards,
                Zone::Deck(owner) => {
                    world
                        .player_decks
                        .iter_mut()
                        .find(|deck| &deck.player == owner)?
                        .cards = cards
                }
                Zone::Hand(owner) => *world.hand_mut(owner)? = cards,
                Zone::Pouch(owner) => {
                    let pouch = world
                        .pouches
                        .iter_mut()
                        .find(|pouch| &pouch.owner == owner)?;
                    pouch.card = *cards.first()?;
                    pouch.known_by = vec![owner.clone()];
                    if slot.cards[0].is_some() && owner != &self.viewer {
                        pouch.known_by.push(self.viewer.clone());
                    }
                }
                Zone::Cover(_) => unreachable!(),
            }
        }
        Some(world)
    }

    pub(super) fn hand_samples(
        &self,
        player: &PlayerId,
        rng: &mut SimulationRng,
        count: usize,
    ) -> Option<Vec<Vec<(Element, i32)>>> {
        let hand = self
            .slots
            .iter()
            .find(|slot| matches!(&slot.zone, Zone::Hand(owner) if owner == player))?;
        let faces = |cards: &[CardInstanceId]| {
            cards
                .iter()
                .map(|&card| {
                    let definition = self.base.card_def(card)?;
                    Some((definition.element, definition.level.value() as i32))
                })
                .collect::<Option<Vec<_>>>()
        };
        if self
            .slots
            .iter()
            .any(|slot| slot.pool == hand.pool && matches!(slot.zone, Zone::Cover(_)))
        {
            // 暗陣的合法牌型會限制同牌池中的手牌，沿用完整的世界取樣。
            return Some(
                (0..count)
                    .filter_map(|_| {
                        let world = self.sample(rng)?;
                        faces(world.hand(player)?)
                    })
                    .collect(),
            );
        }
        let mut pool = self.pools.get(&hand.pool)?.clone();
        let known = hand.cards.iter().copied().flatten().collect::<Vec<_>>();
        let unknown = hand.cards.len() - known.len();
        if unknown <= 1 {
            // 只剩一張未知牌時，可直接考慮牌池中所有同樣可能的牌。
            return if unknown == 0 {
                Some(vec![faces(&known)?])
            } else {
                pool.into_iter()
                    .map(|card| {
                        let mut cards = known.clone();
                        cards.push(card);
                        faces(&cards)
                    })
                    .collect()
            };
        }
        (0..count)
            .map(|_| {
                // 其餘未開牌位可交換，直接從剩餘牌池取樣，不需要重建整個對局。
                rng.shuffle_prefix(&mut pool, unknown);
                let mut cards = known.clone();
                cards.extend_from_slice(pool.get(..unknown)?);
                faces(&cards)
            })
            .collect()
    }

    pub(super) fn deck_pool(&self, player: &PlayerId) -> Option<Vec<(Element, i32)>> {
        let deck = self.slots.iter().find(|slot| match &slot.zone {
            Zone::SharedDeck => true,
            Zone::Deck(owner) => owner == player,
            _ => false,
        })?;
        let unknown = deck.cards.iter().any(Option::is_none);
        if unknown
            && (deck.cards.iter().any(Option::is_some)
                || self
                    .slots
                    .iter()
                    .any(|slot| slot.pool == deck.pool && matches!(slot.zone, Zone::Cover(_))))
        {
            return None;
        }
        let remaining = self.pools.get(&deck.pool)?;
        deck.cards
            .iter()
            .copied()
            .flatten()
            .chain(remaining.iter().copied().filter(|_| unknown))
            .map(|card| {
                let definition = self.base.card_def(card)?;
                Some((definition.element, definition.level.value() as i32))
            })
            .collect()
    }

    fn sample_cover(
        &self,
        world: &mut GameState,
        owner: &PlayerId,
        pool: &mut Vec<CardInstanceId>,
        count: usize,
        rng: &mut SimulationRng,
    ) -> Option<()> {
        if pool.len() < count {
            return None;
        }
        // 只在能組成合法蓋牌的樣本中取值，空城也由相同陣形比對處理。
        for _ in 0..32 {
            rng.shuffle_prefix(pool, count);
            let facts = pool[..count]
                .iter()
                .map(|&card| {
                    world.card_def(card).map(|definition| SubmittedCardFacts {
                        element: definition.element,
                        level: EffectiveCardLevel::new(definition.level.value()),
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let mut choices = self
                .passives
                .iter()
                .filter(|(_, pattern)| self.matcher.matches(pattern, &facts))
                .map(|(id, _)| id)
                .collect::<Vec<_>>();
            rng.shuffle_prefix(&mut choices, 1);
            let Some(id) = choices.first() else { continue };
            let cards = pool.drain(..count).collect::<Vec<_>>();
            let area = world.formation_area_mut(owner)?;
            let original = area.formation.replace(FormationInArea {
                formation_id: (*id).clone(),
                cards: cards.clone(),
                star_substitution: None,
                state: FormationAreaState::FaceDownWaiting {
                    sealed: false,
                    ineffective_environment: None,
                    revealed: false,
                    neutralized: false,
                    trigger_timing: PassiveTriggerTiming::NextPlayerActionStart,
                },
            })?;
            if let Some(last) = world.last_formation_by_player.get_mut(owner)
                && last.formation_id == original.formation_id
                && last.used_cards == original.cards
            {
                last.formation_id = (*id).clone();
                last.resolved_effect_id = (*id).clone();
                last.used_cards = cards;
            }
            return Some(());
        }
        None
    }
}

fn refs(cards: &PublicCardRefs) -> Vec<Option<CardInstanceId>> {
    match cards {
        PublicCardRefs::Known(cards) => cards.iter().copied().map(Some).collect(),
        PublicCardRefs::Hidden { count } => vec![None; *count],
        PublicCardRefs::PartiallyKnown { cards } => cards.clone(),
    }
}

fn complete_deck(
    catalog: &crate::rules::base::deck_composition::DeckCompositionCatalog,
    known: &[&CardDefId],
    missing: usize,
) -> Option<Vec<(usize, usize)>> {
    let mut available = Vec::new();
    let mut levels = 0;
    for (index, definition) in catalog.card_definitions.iter().enumerate() {
        let count = known.iter().filter(|id| ***id == definition.id).count();
        levels += count as u32 * definition.level;
        available.extend((count..definition.personal_deck_copy_limit).map(|copy| {
            (
                index,
                copy,
                definition.level,
                copy >= definition.preconstructed_copies,
            )
        }));
    }
    available.sort_by_key(|&(index, copy, level, extra)| (extra, level, copy, index));
    let mut cards = available[..missing.min(available.len())].to_vec();
    levels += cards.iter().map(|card| card.2).sum::<u32>();
    let limit = catalog.personal_deck.maximum_level_total;
    let mut alternatives = available[cards.len()..].to_vec();
    alternatives.sort_by_key(|card| card.2);
    for alternative in alternatives {
        if levels <= limit {
            break;
        }
        let Some(largest) = cards.iter_mut().max_by_key(|card| card.2) else {
            break;
        };
        if largest.2 <= alternative.2 {
            break;
        }
        levels -= largest.2 - alternative.2;
        *largest = alternative;
    }
    (cards.len() == missing && levels <= limit).then(|| {
        cards
            .into_iter()
            .map(|(index, copy, _, _)| (index, copy))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{GameSetup, GameStatus, Phase, PlayerPouch};
    use crate::public_view::{Viewer, state_for};

    #[test]
    fn personal_samples_preserve_public_facts_and_ignore_actual_private_cards() {
        let own = PlayerId::new("own");
        let rival = PlayerId::new("rival");
        let duel = GameSetup::two_player(own.clone(), rival.clone(), 200);
        let rules = OfficialRules::new();
        let setup = rules
            .configure_game(duel.players, duel.turn_order, rules.default_rule_modules())
            .unwrap();
        let mut state = GameState::from_setup(&setup);
        state.status = GameStatus::InProgress;
        state.phase = Phase::ActiveEffects;
        for owner in [&own, &rival] {
            let mut deck = state
                .card_instances
                .iter()
                .filter(|card| card.origin == CardOrigin::Player(owner.clone()))
                .map(|card| card.instance)
                .collect::<Vec<_>>();
            let pouch = deck.pop().unwrap();
            state.pouches.push(PlayerPouch {
                owner: owner.clone(),
                card: pouch,
                known_by: vec![owner.clone()],
            });
            *state.hand_mut(owner).unwrap() = deck.split_off(deck.len() - 4);
            state
                .player_decks
                .iter_mut()
                .find(|pile| &pile.player == owner)
                .unwrap()
                .cards = deck;
        }
        let seen = state.hand(&rival).unwrap()[0];
        let mut knowledge = HandKnowledge::default();
        knowledge.observe(
            &own,
            &[crate::domain::GameEvent::HandInspected {
                viewer: own.clone(),
                target: rival.clone(),
                cards: vec![seen],
            }],
        );
        let view = state_for(&state, Viewer::Player(own.clone()));
        let sampled = Belief::new(&state, &view, &own, &knowledge, &rules)
            .unwrap()
            .sample(&mut SimulationRng(41))
            .unwrap();

        let mut opaque = state.clone();
        let rival_deck = opaque
            .player_decks
            .iter_mut()
            .find(|pile| pile.player == rival)
            .unwrap();
        rival_deck.cards.swap(0, 1);
        let private_id = rival_deck.cards[0];
        let definition = opaque.card_defs.last().unwrap().id.clone();
        opaque
            .card_instances
            .iter_mut()
            .find(|card| card.instance == private_id)
            .unwrap()
            .definition = definition;
        assert_eq!(view, state_for(&opaque, Viewer::Player(own.clone())));

        let altered = Belief::new(&opaque, &view, &own, &knowledge, &rules)
            .unwrap()
            .sample(&mut SimulationRng(41))
            .unwrap();
        assert_eq!(sampled, altered);
        assert!(sampled.hand(&rival).unwrap().contains(&seen));
        assert_eq!(sampled.hand(&own), state.hand(&own));
        assert_eq!(sampled.pouch_for(&own), state.pouch_for(&own));
        assert_eq!(sampled.card_def(seen), state.card_def(seen));
    }
}
