use super::{DamageProgress, Scoring, WIN_VALUE, position_scorer};
use crate::application::computer_player::{
    Candidate, Decision, belief::Belief, commands, knowledge::HandKnowledge,
    rollout::SimulationRng, tree,
};
use crate::application::{apply_event, resolve_trusted_randomness};
use crate::domain::{
    CardInstanceId, CardZone, Element, GameEvent, GameOutcome, GameState, GameStatus, PlayerId,
    TrustedRandomnessAnswer,
};
use crate::public_view::{Viewer, state_for};
use crate::rules::OfficialRules;
use std::cmp::Reverse;

const MAX_CONTINUATIONS: usize = 12;
const RESPONSE_WIDTH: usize = 6;

pub(in crate::application::computer_player) struct Strategy<'a> {
    rules: &'a OfficialRules,
    player: &'a PlayerId,
    knowledge: &'a HandKnowledge,
    tactical: bool,
    initial_value: i32,
    damage: DamageProgress<'a>,
    samples: Vec<(GameState, SimulationRng)>,
}

impl<'a, F: Fn(CardInstanceId) -> (Element, i32)> Scoring<'a, F> {
    pub(in crate::application::computer_player) fn strategy(
        &self,
        rules: &'a OfficialRules,
        state: &GameState,
        seed: u64,
    ) -> Option<Strategy<'a>> {
        let knowledge = self.knowledge?;
        let belief = Belief::new(state, self.view, self.player, knowledge, rules)?;
        let samples = (0..2)
            .filter_map(|sample| {
                let mut rng = SimulationRng(seed.wrapping_add(sample));
                belief.sample(&mut rng).map(|world| (world, rng))
            })
            .collect::<Vec<_>>();
        if samples.is_empty() {
            return None;
        }
        Some(Strategy {
            rules,
            player: self.player,
            knowledge,
            tactical: self.tactical,
            initial_value: self.position_value(),
            damage: self.damage_progress(),
            samples,
        })
    }
}

impl Strategy<'_> {
    pub(in crate::application::computer_player) fn evaluate(
        &self,
        candidate: &Candidate,
    ) -> Option<i32> {
        let mut scores = self
            .samples
            .iter()
            .filter_map(|(state, rng)| self.evaluate_in(state.clone(), candidate, *rng));
        let (first_score, first_result) = scores.next()?;
        let Some((other_score, other_result)) = scores.next() else {
            return Some(first_score);
        };
        if let Some(result) =
            first_result.filter(|&result| result != 0 && Some(result) == other_result)
        {
            return Some(result);
        }
        // 樣本勝負不一致時，比較各局的實際生命與資源變化。
        Some((first_score + other_score) / 2)
    }

    fn evaluate_in(
        &self,
        mut state: GameState,
        candidate: &Candidate,
        mut rng: SimulationRng,
    ) -> Option<(i32, Option<i32>)> {
        let mut knowledge = self.knowledge.clone();
        let mut follow_cloud = candidate.is_cloud_step(&state);
        let events = tree::execute(self.rules, &state, candidate, &mut rng)?;
        let mut prepared = prepared_card(&state, &events, self.player);
        apply(&mut state, self.player, &mut knowledge, events);
        for _ in 0..MAX_CONTINUATIONS {
            let events = if let Some(request) = &state.pending_randomness {
                let mut order = request.current_order.clone();
                order.sort_unstable();
                let count = order.len();
                rng.shuffle_prefix(&mut order, count);
                resolve_trusted_randomness(
                    &state,
                    &TrustedRandomnessAnswer {
                        request_id: request.request_id.clone(),
                        shuffled_order: order,
                    },
                )
                .ok()?
            } else if let Some(choice) = &state.pending_choice {
                let actor = &choice.player;
                let empty = HandKnowledge::default();
                let known = if actor == self.player {
                    &knowledge
                } else {
                    &empty
                };
                self.choose_response(&state, actor, known)?
            } else if follow_cloud && !matches!(state.status, GameStatus::Finished { .. }) {
                // 抽到的牌只存在於抽樣對局。放回一張並棄掉另一張後，才知道剩下的手牌能否接凌風扇。
                follow_cloud = false;
                let command = super::super::search::quick_command(
                    self.rules,
                    &state,
                    self.player,
                    &knowledge,
                )?;
                self.rules.decide_command(&state, command).ok()?
            } else {
                let top = state
                    .deck_for(self.player)
                    .and_then(|deck| deck.first())
                    .copied();
                return Some(self.score(
                    &state,
                    &knowledge,
                    prepared.filter(|&card| Some(card) == top),
                ));
            };
            prepared = prepared_card(&state, &events, self.player).or(prepared);
            apply(&mut state, self.player, &mut knowledge, events);
        }
        // 尚有選擇時，使用既有的可見效果估值，避免把尚未支付的結果當成完成。
        None
    }

    fn choose_response(
        &self,
        state: &GameState,
        actor: &PlayerId,
        known: &HandKnowledge,
    ) -> Option<Vec<GameEvent>> {
        let decision = commands::decision_for_policy(state, actor, false).ok()?;
        let scorer = position_scorer(state, &decision, known, self.tactical);
        let damage = scorer.damage_progress();
        let mut choices = decision
            .candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| (scorer.candidate(candidate), index, candidate))
            .collect::<Vec<_>>();
        choices.sort_unstable_by_key(|(score, index, _)| Reverse((*score, *index)));
        choices
            .into_iter()
            .take(RESPONSE_WIDTH)
            .filter_map(|(prior, index, candidate)| {
                let events = self
                    .rules
                    .decide_command(state, candidate.command.clone())
                    .ok()?;
                let mut projected = state.clone();
                let mut knowledge = known.clone();
                let prepared = prepared_card(state, &events, actor);
                apply(&mut projected, actor, &mut knowledge, events.clone());
                let score = match result_for(&projected, actor) {
                    Some(terminal) => terminal,
                    None => {
                        position(&projected, actor, &knowledge, self.tactical, prepared)
                            + damage.score(&projected)
                    }
                };
                Some(((score, prior, index), events))
            })
            .max_by_key(|(key, _)| *key)
            .map(|(_, events)| events)
    }

    fn score(
        &self,
        state: &GameState,
        knowledge: &HandKnowledge,
        prepared: Option<CardInstanceId>,
    ) -> (i32, Option<i32>) {
        let result = result_for(state, self.player);
        let value = if result == Some(0) {
            -self.initial_value
        } else {
            position(state, self.player, knowledge, self.tactical, prepared) - self.initial_value
                + self.damage.score(state)
        };
        (value, result)
    }
}

fn prepared_card(
    state: &GameState,
    events: &[GameEvent],
    player: &PlayerId,
) -> Option<CardInstanceId> {
    events.iter().rev().find_map(|event| match event {
        GameEvent::DragonSearchRevealed {
            player: owner,
            card,
        }
        | GameEvent::DiscardRetrieved {
            player: owner,
            card,
            ..
        } if owner == player => Some(*card),
        GameEvent::RingingMetalCardRevealed { selection } if &selection.player == player => {
            Some(selection.card)
        }
        GameEvent::CardsMoved { card_moves }
            if state.rule_version == crate::domain::RuleVersion::Test
                && matches!(
                    state.pending_resolution,
                    Some(crate::domain::PendingResolution::JianghuAzureCloudStepReturnOne)
                ) =>
        {
            card_moves.iter().find_map(|change| {
                (matches!(&change.from, CardZone::Hand(owner) if owner == player)
                    && matches!(&change.to, CardZone::DeckTop | CardZone::PlayerDeckTop(_)))
                .then_some(change.card)
            })
        }
        _ => None,
    })
}

fn result_for(state: &GameState, player: &PlayerId) -> Option<i32> {
    let GameStatus::Finished { conclusion } = &state.status else {
        return None;
    };
    let team = &state.players.iter().find(|seat| &seat.id == player)?.team;
    Some(match &conclusion.outcome {
        GameOutcome::Winner(winner) if winner == team => WIN_VALUE,
        GameOutcome::Winner(_) => -WIN_VALUE,
        GameOutcome::Draw => 0,
    })
}

fn apply(
    state: &mut GameState,
    player: &PlayerId,
    knowledge: &mut HandKnowledge,
    events: Vec<GameEvent>,
) {
    knowledge.observe(player, &events);
    for event in events {
        apply_event(state, &event);
    }
}

fn position(
    state: &GameState,
    player: &PlayerId,
    knowledge: &HandKnowledge,
    tactical: bool,
    prepared: Option<CardInstanceId>,
) -> i32 {
    let decision = Decision {
        player: player.clone(),
        view: state_for(state, Viewer::Player(player.clone())),
        candidates: Vec::new(),
    };
    let scoring = position_scorer(state, &decision, knowledge, tactical);
    scoring.board_value() + prepared.map_or(0, |card| scoring.prepared_draw_value(card))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::computer_player::choose_command;
    use crate::domain::{
        Command, FIVE_DIRECTIONS_LEGEND_MODULE_ID, GameSetup, HERO_SCHOOLS_MODULE_ID, Phase,
        RuleModuleId, RuleVersion, STAR_MODULE_ID, StatusDuration, StatusEffect, StatusOwner,
        TOTEM_FORMATION_MODULE_ID,
    };
    use crate::rules::totem::{CENTRAL, EAST, NORTH, SOUTH, WEST};

    fn array_position(element: Element) -> (GameState, PlayerId, Vec<CardInstanceId>) {
        let rules = OfficialRules::new();
        let player = PlayerId::new("p1");
        let opponent = PlayerId::new("p2");
        let seats = GameSetup::two_player(player.clone(), opponent.clone(), 200);
        let setup = rules
            .configure_versioned_game_with_decks(
                RuleVersion::V5_17,
                seats.players,
                seats.turn_order,
                [
                    STAR_MODULE_ID,
                    FIVE_DIRECTIONS_LEGEND_MODULE_ID,
                    HERO_SCHOOLS_MODULE_ID,
                    TOTEM_FORMATION_MODULE_ID,
                ]
                .map(RuleModuleId::new)
                .to_vec(),
                Vec::new(),
            )
            .unwrap();
        let mut state = GameState::from_setup(&setup);
        let mut deck = rules.official_deck_order(&setup).unwrap();
        let mut take = |element, level| {
            let index = deck
                .iter()
                .position(|&card| {
                    let facts = state.card_def(card).unwrap();
                    facts.element == element && facts.level.value() == level
                })
                .unwrap();
            deck.remove(index)
        };
        let array = [1, 3, 5].map(|level| take(element, level)).to_vec();
        let extra = if element == Element::Metal {
            Element::Wood
        } else {
            Element::Metal
        };
        let hand = array
            .iter()
            .copied()
            .chain([take(extra, 2), take(extra, 4)])
            .collect();
        let other = [
            (Element::Metal, 1),
            (Element::Wood, 2),
            (Element::Water, 3),
            (Element::Fire, 4),
            (Element::Earth, 1),
        ]
        .map(|(element, level)| take(element, level))
        .to_vec();
        *state.hand_mut(&player).unwrap() = hand;
        *state.hand_mut(&opponent).unwrap() = other;
        state.deck = deck;
        state.phase = Phase::ActiveEffects;
        state.turn_number = 3;
        (state, player, array)
    }

    fn array_score(state: &GameState, player: &PlayerId, id: &str) -> i32 {
        let rules = OfficialRules::new();
        let decision = commands::decision_for_policy(state, player, false).unwrap();
        let candidate = decision.candidates.iter().find(|candidate| {
            matches!(&candidate.command, Command::PerformFormation { formation_id, .. } if formation_id == id)
        }).unwrap();
        let memory = HandKnowledge::default();
        position_scorer(state, &decision, &memory, true)
            .strategy(&rules, state, 0)
            .unwrap()
            .evaluate(candidate)
            .unwrap()
    }

    #[test]
    fn five_card_west_formation_ends_the_game_through_a_shield() {
        let (mut state, player, _) = array_position(Element::Metal);
        state.hp[1].hp = 25;
        state.shields[1].value = 12;
        assert_eq!(array_score(&state, &player, WEST), WIN_VALUE);
        let command = choose_command(&state, &player).unwrap();
        assert!(
            matches!(&command, Command::PerformFormation { formation_id, .. } if formation_id == WEST)
        );
        let events = OfficialRules::new()
            .decide_command(&state, command)
            .unwrap();
        assert!(
            events
                .iter()
                .any(|event| matches!(event, GameEvent::GameEnded { .. }))
        );
    }

    #[test]
    fn east_formation_uses_missing_hp_and_can_lower_an_existing_shield() {
        let (mut state, player, _) = array_position(Element::Wood);
        let full_health = array_score(&state, &player, EAST);
        state.hp[0].hp = 12;
        let low_health = array_score(&state, &player, EAST);
        assert!(low_health > full_health);
        state.shields[0].value = 40;
        assert!(array_score(&state, &player, EAST) < low_health);

        let before = array_score(&state, &player, EAST);
        let hand = &mut state.hands[1].cards;
        std::mem::swap(&mut hand[0], &mut state.deck[0]);
        assert_eq!(array_score(&state, &player, EAST), before);
    }

    #[test]
    fn south_choice_uses_the_element_that_wins_before_switching_environment() {
        let (mut state, player, cards) = array_position(Element::Fire);
        state.environment = Some(Element::Fire);
        state.hp[1].hp = 35;
        assert_eq!(array_score(&state, &player, SOUTH), WIN_VALUE);

        let rules = OfficialRules::new();
        let mut memory = HandKnowledge::default();
        let events = rules
            .decide_command(
                &state,
                Command::PerformFormation {
                    player: player.clone(),
                    formation_id: SOUTH.into(),
                    cards,
                    declared_targets: Vec::new(),
                },
            )
            .unwrap();
        apply(&mut state, &player, &mut memory, events);
        let answer = choose_command(&state, &player).unwrap();
        assert!(matches!(
            answer,
            Command::AnswerChoice {
                answer: crate::domain::ChoiceAnswer::Environment {
                    environment: Element::Fire
                },
                ..
            }
        ));
        assert!(
            rules
                .decide_command(&state, answer)
                .unwrap()
                .iter()
                .any(|event| matches!(event, GameEvent::GameEnded { .. }))
        );
    }

    #[test]
    fn north_and_central_value_the_resources_that_can_change() {
        let (mut state, player, _) = array_position(Element::Water);
        let fresh_denial = array_score(&state, &player, NORTH);
        let next = state.turn_order[1].clone();
        for kind in ["CannotAct", "CannotDraw"] {
            state.statuses.push(StatusEffect {
                id: format!("existing-{kind}"),
                owner: StatusOwner::Player(next.clone()),
                kind: kind.into(),
                value: None,
                duration: StatusDuration::UntilTurnEndNumber {
                    player: next.clone(),
                    turn_number: 4,
                },
            });
        }
        assert!(array_score(&state, &player, NORTH) < fresh_denial);

        let (mut state, player, _) = array_position(Element::Earth);
        let full = array_score(&state, &player, CENTRAL);
        std::mem::swap(&mut state.hands[1].cards[0], &mut state.deck[0]);
        assert_eq!(array_score(&state, &player, CENTRAL), full);
        state.deck.append(&mut state.hands[1].cards);
        assert!(array_score(&state, &player, CENTRAL) < full);
    }
}
