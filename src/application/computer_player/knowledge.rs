use crate::domain::{
    CardInstanceId, CardMoveDelta, CardZone, FormationAreaState, GameEvent, PlayerId,
};
use crate::public_view::PublicCardRefs;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default, serde::Serialize)]
pub(super) struct HandKnowledge(BTreeMap<PlayerId, BTreeSet<CardInstanceId>>);

impl HandKnowledge {
    pub(super) fn observe(&mut self, seat: &PlayerId, events: &[GameEvent]) {
        for event in events {
            self.observe_event(Some(seat), event);
        }
    }

    pub(super) fn observe_public(&mut self, events: &[GameEvent]) {
        for event in events {
            self.observe_event(None, event);
        }
    }

    fn observe_event(&mut self, seat: Option<&PlayerId>, event: &GameEvent) {
        match event {
            GameEvent::HandInspected {
                viewer,
                target,
                cards,
            } if Some(viewer) == seat => {
                self.0.entry(target.clone()).or_default().extend(cards);
            }
            GameEvent::HandRevealed { player, cards } => {
                self.0.entry(player.clone()).or_default().extend(cards);
            }
            GameEvent::FormationCommitted {
                player,
                cards,
                state: FormationAreaState::FaceUpResolving,
                ..
            } => {
                self.remove_known(player, cards);
            }
            GameEvent::TurnDiscardChosen {
                player, discard, ..
            } => {
                self.remove_known(player, std::slice::from_ref(discard));
            }
            // 暗置或其他隱藏移動可能移走已檢視的牌。發生時忘記該手牌的快照，
            // 不用目前正規手牌的牌面來判斷哪些觀察仍有效。單純補牌仍可保留舊觀察。
            GameEvent::FormationCommitted { player, .. }
            | GameEvent::FormationPerformed { player, .. }
            | GameEvent::PassiveCovered { player, .. } => {
                self.0.remove(player);
            }
            GameEvent::ProfessionChanged { card_moves, .. }
            | GameEvent::CardsMoved { card_moves }
            | GameEvent::VoidReversionResolved { card_moves, .. }
            | GameEvent::VoidSpiritShatteringResolved { card_moves, .. } => {
                self.track_hand_removals(card_moves);
            }
            GameEvent::AttackResolved {
                card_moves,
                elemental_context_update,
                ..
            } => {
                self.track_hand_removals(card_moves);
                if let Some(effects) = elemental_context_update {
                    self.track_hand_removals(&effects.card_moves);
                }
            }
            GameEvent::DiscardRetrieved { card_move, .. }
            | GameEvent::EchoCostPaid { card_move, .. } => {
                self.track_hand_removals(std::slice::from_ref(card_move));
            }
            _ => {}
        }
    }

    fn track_hand_removals(&mut self, moves: &[CardMoveDelta]) {
        for movement in moves {
            if let CardZone::Hand(player) = &movement.from {
                if matches!(movement.to, CardZone::Discard | CardZone::PlayerDiscard(_)) {
                    self.remove_known(player, std::slice::from_ref(&movement.card));
                } else {
                    self.0.remove(player);
                }
            }
        }
    }

    fn remove_known(&mut self, player: &PlayerId, cards: &[CardInstanceId]) {
        if let Some(known) = self.0.get_mut(player) {
            for card in cards {
                known.remove(card);
            }
        }
    }

    pub(super) fn additional_cards(
        &self,
        player: &PlayerId,
        visible: &PublicCardRefs,
    ) -> Vec<CardInstanceId> {
        let Some(remembered) = self.0.get(player) else {
            return Vec::new();
        };
        match visible {
            PublicCardRefs::Known(_) => Vec::new(),
            PublicCardRefs::Hidden { count } => remembered.iter().copied().take(*count).collect(),
            PublicCardRefs::PartiallyKnown { cards } => remembered
                .iter()
                .copied()
                .filter(|card| !cards.contains(&Some(*card)))
                .take(cards.iter().filter(|card| card.is_none()).count())
                .collect(),
        }
    }
}
