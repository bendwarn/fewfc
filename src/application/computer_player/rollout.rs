use super::{
    Candidate, Decision, HandCountCurve,
    knowledge::HandKnowledge,
    scoring::{DamageProgress, Scoring, WIN_VALUE},
    search::{Plan, quick_command},
};
use crate::application::{apply_event, resolve_trusted_randomness};
use crate::domain::{
    CardInstanceId, Command, GameEvent, GameOutcome, GameState, GameStatus, Phase, PlayerId,
    TrustedRandomnessAnswer,
};
use crate::public_view::{PublicCardRefs, PublicGameState, PublicPlayerHand, Viewer, state_for};
use crate::rules::{FormationEffect, ImmediateEffect, OfficialRules, RuleConsequence};
use std::collections::BTreeSet;

const ROOT_WIDTH: usize = 3;
const SAMPLES: usize = 7;
const SCORE_WINDOW: i32 = 36;
const MAX_AUTOMATIC_STEPS: usize = 12;

pub(super) struct DrawForecast {
    deck: Vec<CardInstanceId>,
    hand: Vec<CardInstanceId>,
    draw_count: usize,
    included_bonus: i32,
}

impl DrawForecast {
    pub(super) fn new(
        state: &GameState,
        scoring: &Scoring<'_, impl Fn(CardInstanceId) -> (crate::domain::Element, i32)>,
        decision: &Decision,
        candidate: &Candidate,
    ) -> Option<Self> {
        let player = &decision.player;
        let hand = state.hand(player)?;
        // 個人牌組只用該席可見的牌堆成員預測抽牌。先限制在可從命令算出行動後張數的陣形。
        let mut deck = match &decision
            .view
            .player_decks
            .iter()
            .find(|pile| &pile.player == player)?
            .cards
        {
            PublicCardRefs::Known(cards) => cards.clone(),
            _ => return None,
        };
        let spent = match &candidate.command {
            Command::PerformFormation { cards, .. }
                if candidate.consequences.iter().any(|consequence| {
                    matches!(
                        consequence,
                        RuleConsequence::ImmediateEffect {
                            effect: ImmediateEffect::Attack { .. }
                                | ImmediateEffect::ResolveFormationEffect {
                                    effect: FormationEffect::RecoverHp
                                        | FormationEffect::ReturnTeamHp
                                        | FormationEffect::CreateShield
                                        | FormationEffect::ReduceShield,
                                },
                            ..
                        }
                    )
                }) =>
            {
                cards.as_slice()
            }
            Command::ChangeProfession { cards, .. } => cards.as_slice(),
            Command::PassAction { .. } => &[],
            _ => return None,
        };
        let remaining = hand
            .iter()
            .copied()
            .filter(|card| !spent.contains(card))
            .collect::<Vec<_>>();
        let draw_count = crate::rules::base::turn_draw_count(state, player, remaining.len());
        if draw_count > deck.len() {
            return None;
        }
        // 排序後每條路線都用相同種子抽樣，牌堆的實際順序不會影響決策。
        deck.sort_unstable();
        Some(Self {
            deck,
            hand: remaining,
            draw_count,
            included_bonus: scoring.draw_bonus_value(hand.len()),
        })
    }

    fn sample(
        &self,
        rng: &mut SimulationRng,
        player: &PlayerId,
        scoring: &Scoring<'_, impl Fn(CardInstanceId) -> (crate::domain::Element, i32)>,
    ) -> i32 {
        let mut cards = self.deck.clone();
        rng.shuffle_prefix(&mut cards, self.draw_count);
        let drawn = &cards[..self.draw_count];
        let before = scoring.hand_value(player, &self.hand);
        let after = drawn
            .iter()
            .map(|&discard| scoring.retained_draw_value(&self.hand, drawn, discard))
            .max()
            .unwrap_or(before);
        after - before - self.included_bonus
    }
}

struct Arm {
    index: usize,
    visits: usize,
    total: i32,
}

impl Arm {
    fn mean(&self) -> f64 {
        f64::from(self.total) / self.visits as f64
    }
}

pub(super) fn choose(
    rules: &OfficialRules,
    state: &GameState,
    decision: &Decision,
    knowledge: &HandKnowledge,
    curve: HandCountCurve,
    plans: &[Plan],
) -> Option<usize> {
    let position = position_value(state, &decision.player, knowledge, curve)?;
    let best = plans.first()?;
    if !best.complete || (best.estimate - position).abs() >= WIN_VALUE / 2 {
        return None;
    }

    let shared = !state.uses_personal_decks();
    let eligible = plans
        .iter()
        .enumerate()
        .take_while(|(_, plan)| best.estimate - plan.estimate <= SCORE_WINDOW)
        .filter(|(_, plan)| plan.complete && (shared || plan.draw.is_some()));
    let mut branches = eligible.clone().take(ROOT_WIDTH).collect::<Vec<_>>();
    // 至少比較一條直接出牌和一條先用資源的路線，才不會被同類陣形擠出預算。
    if let Some(alternative) = eligible
        .clone()
        .find(|(_, plan)| (plan.commands.len() > 1) != (best.commands.len() > 1))
        && branches.len() == ROOT_WIDTH
        && branches.iter().all(|(index, _)| *index != alternative.0)
    {
        branches[ROOT_WIDTH - 1] = alternative;
    }
    if branches.len() < 2 || branches[0].0 != 0 {
        return None;
    }
    let mut arms = branches
        .into_iter()
        .skip(1)
        .map(|(index, plan)| Arm {
            index,
            visits: 1,
            total: plan.estimate - best.estimate,
        })
        .collect::<Vec<_>>();
    let shared_world = if shared {
        Some(SharedWorld::new(state, &decision.view, knowledge)?)
    } else {
        None
    };
    let seed = public_seed(decision);
    let scoring = Scoring::new(decision, |card| {
        let definition = state.card_def(card).expect("抽牌樣本只使用可見牌面");
        (definition.element, definition.level.value() as i32)
    })
    .with_state(state)
    .with_knowledge(knowledge)
    .with_hand_curve(curve);
    let damage_progress = scoring.damage_progress();
    let sample = |index, sample_number| {
        let mut rng = SimulationRng(seed.wrapping_add(sample_number as u64));
        let plan: &Plan = &plans[index];
        match &shared_world {
            Some(world) => simulate(
                rules,
                world.sample(&mut rng)?,
                &decision.player,
                plan,
                &mut rng,
                position,
                &damage_progress,
                knowledge.clone(),
                curve,
            ),
            None => Some(
                plan.estimate
                    + plan
                        .draw
                        .as_ref()?
                        .sample(&mut rng, &decision.player, &scoring),
            ),
        }
    };
    // 每次估值都扣掉相同樣本中基準路線的結果，避免不同樣本的運氣左右選招。
    let mut baselines = vec![sample(0, 0)?];
    let mut spent = baselines.len() + arms.len();
    for arm in &mut arms {
        arm.total += sample(arm.index, 0)? - baselines[0];
        arm.visits += 1;
    }
    while spent < SAMPLES {
        let exploration = 16.0 * ((spent + 2) as f64).ln().sqrt();
        let priority = |arm: &Arm| arm.mean() + exploration / (arm.visits as f64).sqrt();
        let Some(arm) = arms
            .iter_mut()
            .filter(|arm| arm.visits <= baselines.len() || spent + 1 < SAMPLES)
            .max_by(|a, b| priority(a).total_cmp(&priority(b)))
        else {
            break;
        };
        let sample_number = arm.visits - 1;
        if sample_number == baselines.len() {
            let Some(value) = sample(0, sample_number) else {
                break;
            };
            baselines.push(value);
            spent += 1;
        }
        let Some(value) = sample(arm.index, sample_number) else {
            break;
        };
        arm.total += value - baselines[sample_number];
        arm.visits += 1;
        spent += 1;
    }
    arms.into_iter()
        .filter(|arm| arm.mean() > 2.0)
        .max_by(|a, b| a.mean().total_cmp(&b.mean()))
        .map(|arm| arm.index)
}

struct SharedWorld<'a> {
    state: &'a GameState,
    hands: Vec<PublicPlayerHand>,
    unknown: Vec<CardInstanceId>,
}

impl<'a> SharedWorld<'a> {
    fn new(
        state: &'a GameState,
        view: &PublicGameState,
        knowledge: &HandKnowledge,
    ) -> Option<Self> {
        // 暗置陣形有合法組合限制。還無法重建時留在短搜尋，避免把真實暗牌帶入樣本。
        if view
            .covered_passives
            .iter()
            .any(|passive| passive.formation_id.is_none())
            || !view.pouches.is_empty()
            || view.card_interpretations.iter().any(|entry| match entry {
                crate::public_view::PublicCardInterpretation::ProfessionAbility {
                    card, ..
                }
                | crate::public_view::PublicCardInterpretation::SpiritSkill { card, .. } => {
                    card.is_none()
                }
            })
            || view
                .confluence_card_obligations
                .iter()
                .any(|entry| entry.card.is_none())
        {
            return None;
        }
        let mut hands = view.hands.clone();
        for hand in &mut hands {
            let additional = knowledge.additional_cards(&hand.player, &hand.cards);
            if additional.is_empty() {
                continue;
            }
            let mut slots = match &hand.cards {
                PublicCardRefs::Hidden { count } => vec![None; *count],
                PublicCardRefs::PartiallyKnown { cards } => cards.clone(),
                PublicCardRefs::Known(_) => continue,
            };
            for (slot, card) in slots
                .iter_mut()
                .filter(|slot| slot.is_none())
                .zip(additional)
            {
                *slot = Some(card);
            }
            hand.cards = PublicCardRefs::PartiallyKnown { cards: slots };
        }
        let mut seen = view.discard.iter().copied().collect::<BTreeSet<_>>();
        let mut slots = view.deck_count;
        for cards in hands
            .iter()
            .map(|hand| &hand.cards)
            .chain(view.covered_passives.iter().map(|passive| &passive.cards))
        {
            match cards {
                PublicCardRefs::Known(cards) => seen.extend(cards.iter().copied()),
                PublicCardRefs::PartiallyKnown { cards } => {
                    seen.extend(cards.iter().flatten().copied());
                    slots += cards.iter().filter(|card| card.is_none()).count();
                }
                PublicCardRefs::Hidden { count } => slots += count,
            }
        }
        // 共用牌組成員屬於規則設定。未知手牌和牌堆只用成員扣除已知區域後的集合重抽。
        let mut unknown = state
            .card_instances
            .iter()
            .map(|entry| entry.instance)
            .filter(|card| !seen.contains(card))
            .collect::<Vec<_>>();
        unknown.sort_unstable();
        (slots == unknown.len()).then_some(Self {
            state,
            hands,
            unknown,
        })
    }

    fn sample(&self, rng: &mut SimulationRng) -> Option<GameState> {
        let mut cards = self.unknown.clone();
        let count = cards.len();
        rng.shuffle_prefix(&mut cards, count);
        let mut available = cards.into_iter();
        let mut state = self.state.clone();
        for hand in &self.hands {
            *state.hand_mut(&hand.player)? = match &hand.cards {
                PublicCardRefs::Known(cards) => cards.clone(),
                PublicCardRefs::PartiallyKnown { cards } => cards
                    .iter()
                    .map(|card| card.or_else(|| available.next()))
                    .collect::<Option<Vec<_>>>()?,
                PublicCardRefs::Hidden { count } => available.by_ref().take(*count).collect(),
            };
        }
        state.deck = available.collect();
        Some(state)
    }
}

fn simulate(
    rules: &OfficialRules,
    mut state: GameState,
    player: &PlayerId,
    plan: &Plan,
    rng: &mut SimulationRng,
    initial_value: i32,
    damage_progress: &DamageProgress<'_>,
    mut knowledge: HandKnowledge,
    curve: HandCountCurve,
) -> Option<i32> {
    for command in &plan.commands {
        let events = rules.decide_command(&state, command.clone()).ok()?;
        knowledge.observe(player, &events);
        apply_events(&mut state, events);
    }
    settle(rules, &mut state, rng, player, &mut knowledge, curve)?;
    if state.status == GameStatus::InProgress {
        let reply = quick_command(
            rules,
            &state,
            state.current_player()?,
            &HandKnowledge::default(),
            curve,
        )?;
        let events = rules.decide_command(&state, reply).ok()?;
        knowledge.observe(player, &events);
        apply_events(&mut state, events);
        settle(rules, &mut state, rng, player, &mut knowledge, curve)?;
    }
    match &state.status {
        GameStatus::Finished { conclusion } => {
            let team = &state.players.iter().find(|seat| &seat.id == player)?.team;
            Some(match &conclusion.outcome {
                GameOutcome::Winner(winner) if winner == team => initial_value + 700,
                GameOutcome::Winner(_) => initial_value - 700,
                GameOutcome::Draw => 0,
            })
        }
        _ => position_value(&state, player, &knowledge, curve)
            .map(|value| value + damage_progress.score(&state)),
    }
}

fn settle(
    rules: &OfficialRules,
    state: &mut GameState,
    rng: &mut SimulationRng,
    player: &PlayerId,
    knowledge: &mut HandKnowledge,
    curve: HandCountCurve,
) -> Option<()> {
    for _ in 0..MAX_AUTOMATIC_STEPS {
        let events = if let Some(request) = &state.pending_randomness {
            let mut shuffled_order = request.current_order.clone();
            shuffled_order.sort_unstable();
            let count = shuffled_order.len();
            rng.shuffle_prefix(&mut shuffled_order, count);
            resolve_trusted_randomness(
                state,
                &TrustedRandomnessAnswer {
                    request_id: request.request_id.clone(),
                    shuffled_order,
                },
            )
            .ok()?
        } else if let Some(choice) = &state.pending_choice {
            let empty = HandKnowledge::default();
            let available = if &choice.player == player {
                &*knowledge
            } else {
                &empty
            };
            let command = quick_command(rules, state, &choice.player, available, curve)?;
            rules.decide_command(state, command).ok()?
        } else if matches!(state.status, GameStatus::Finished { .. })
            || state.phase == Phase::ActiveEffects
        {
            return Some(());
        } else {
            rules.advance_automatic(state).ok()?
        };
        if events.is_empty() {
            return None;
        }
        knowledge.observe(player, &events);
        apply_events(state, events);
    }
    None
}

fn apply_events(state: &mut GameState, events: Vec<GameEvent>) {
    for event in events {
        apply_event(state, &event);
    }
}

fn position_value(
    state: &GameState,
    player: &PlayerId,
    knowledge: &HandKnowledge,
    curve: HandCountCurve,
) -> Option<i32> {
    let decision = Decision {
        player: player.clone(),
        view: state_for(state, Viewer::Player(player.clone())),
        candidates: Vec::new(),
    };
    Some(
        Scoring::new(&decision, |card| {
            let definition = state.card_def(card).expect("局面估分只使用可見牌面");
            (definition.element, definition.level.value() as i32)
        })
        .with_state(state)
        .with_knowledge(knowledge)
        .with_hand_curve(curve)
        .position_value(),
    )
}

pub(super) fn public_seed(decision: &Decision) -> u64 {
    let mut seed = decision.view.turn_number;
    for byte in decision.player.as_str().bytes() {
        seed = seed.rotate_left(7) ^ u64::from(byte);
    }
    seed
}

#[derive(Clone, Copy)]
pub(super) struct SimulationRng(pub(super) u64);

impl SimulationRng {
    pub(super) fn shuffle_prefix<T>(&mut self, items: &mut [T], count: usize) {
        for index in 0..count.min(items.len().saturating_sub(1)) {
            // SplitMix64 讓 WASM 與原生測試使用相同的公開種子序列。
            self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
            let mut random = self.0;
            random = (random ^ (random >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            random = (random ^ (random >> 27)).wrapping_mul(0x94d049bb133111eb);
            random ^= random >> 31;
            let offset = (random % (items.len() - index) as u64) as usize;
            items.swap(index, index + offset);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::GameRecord;
    use crate::domain::{Element, GameSetup};
    use crate::rules::MainPhaseCommandRole;

    #[test]
    fn fewer_cards_after_the_action_make_room_for_an_extra_kept_draw() {
        let player = PlayerId::new("a");
        let state = GameState::from_setup(&GameSetup::two_player(
            player.clone(),
            PlayerId::new("b"),
            100,
        ));
        let decision = Decision {
            player: player.clone(),
            view: state_for(&state, Viewer::Player(player.clone())),
            candidates: Vec::new(),
        };
        let scoring = Scoring::new(&decision, |_| (Element::Fire, 3));
        let material_gained = |hand_size: usize| {
            let draw_count = crate::rules::base::turn_draw_count(&state, &player, hand_size);
            let forecast = DrawForecast {
                deck: (1..=5).map(CardInstanceId::new).collect(),
                hand: (6..6 + hand_size as u64).map(CardInstanceId::new).collect(),
                draw_count,
                included_bonus: 0,
            };
            (
                draw_count,
                forecast.sample(&mut SimulationRng(9), &player, &scoring),
            )
        };
        assert_eq!(material_gained(4), (2, 3));
        assert_eq!(material_gained(3), (3, 6));
    }

    #[test]
    fn shared_rollout_reconstructs_unknown_hands_and_draws_from_the_view() {
        let player = PlayerId::new("a");
        let opponent = PlayerId::new("b");
        let seats = GameSetup::two_player(player.clone(), opponent.clone(), 100);
        let setup = OfficialRules::new()
            .configure_game(seats.players, seats.turn_order, Vec::new())
            .unwrap();
        let order = setup
            .card_instances
            .iter()
            .map(|card| card.instance)
            .collect();
        let mut record = GameRecord::start(setup, order).unwrap();
        record.advance_until_decision().unwrap();
        let state = record.state();
        let mut altered = state.clone();
        std::mem::swap(
            &mut altered.deck[0],
            &mut altered
                .hands
                .iter_mut()
                .find(|hand| hand.player == opponent)
                .unwrap()
                .cards[0],
        );
        altered.deck.reverse();

        let decision = super::super::commands::decision_for_policy(state, &player, false).unwrap();
        let visible_altered = state_for(&altered, Viewer::Player(player.clone()));
        assert_eq!(decision.view, visible_altered);
        let sample = |state, view| {
            SharedWorld::new(state, view, &HandKnowledge::default())
                .unwrap()
                .sample(&mut SimulationRng(9))
                .unwrap()
        };
        let sampled = sample(state, &decision.view);
        let sampled_altered = sample(&altered, &visible_altered);
        assert_eq!(sampled.hands, sampled_altered.hands);
        assert_eq!(sampled.deck, sampled_altered.deck);
        assert_ne!(sampled.deck, state.deck);

        let inspected = state.hand(&opponent).unwrap()[0];
        let mut knowledge = HandKnowledge::default();
        knowledge.observe(
            &player,
            &[GameEvent::HandInspected {
                viewer: player.clone(),
                target: opponent.clone(),
                cards: vec![inspected],
            }],
        );
        let world = SharedWorld::new(&altered, &visible_altered, &knowledge).unwrap();
        for seed in 0..5 {
            let sample = world.sample(&mut SimulationRng(seed)).unwrap();
            assert!(sample.hand(&opponent).unwrap().contains(&inspected));
            assert!(!sample.deck.contains(&inspected));
        }

        let plan = Plan {
            estimate: 0,
            commands: vec![
                decision
                    .candidates
                    .iter()
                    .find(|candidate| {
                        candidate.role == Some(MainPhaseCommandRole::Action)
                            && matches!(candidate.command, Command::PerformFormation { .. })
                    })
                    .unwrap()
                    .command
                    .clone(),
            ],
            draw: None,
            complete: true,
        };
        let scoring = Scoring::new(&decision, |card| {
            let definition = state.card_def(card).unwrap();
            (definition.element, definition.level.value() as i32)
        });
        let damage_progress = scoring.damage_progress();
        let run = |world| {
            simulate(
                &OfficialRules::new(),
                world,
                &player,
                &plan,
                &mut SimulationRng(12),
                0,
                &damage_progress,
                HandKnowledge::default(),
                HandCountCurve::default(),
            )
            .unwrap()
        };
        assert_eq!(run(sampled), run(sampled_altered));
    }
}
