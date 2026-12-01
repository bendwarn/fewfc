use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fmt::Debug;
use std::time::{Duration, Instant};

use fewfc::application::GameRecord;
use fewfc::application::computer_player::{Decision, decision_for, score};
use fewfc::domain::{
    CardInstanceId, ChoiceAnswer, Command, Element, GameEvent, GameOutcome, GamePreparationStage,
    GameState, GameStatus, Phase, Player, PlayerId, RuleModuleId, RuleVersion, TeamId,
    TrustedRandomnessAnswer,
};
use fewfc::infrastructure::{PersistedGameRecord, PersistenceMetadata, SeededDeckPreparation};
use fewfc::public_view::{PublicPendingChoice, PublicPendingChoicePresentation};
use fewfc::rules::OfficialRules;
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};

const DECISION_LIMIT: usize = 1_000;
type Check<T> = Result<T, String>;

#[path = "solo_duel/commands.rs"]
mod commands;
use commands::{trusted_command, validate_offer_set};

#[derive(Default)]
struct Metrics {
    candidates: usize,
    max_candidates: usize,
    choices: usize,
    ordered_choices: usize,
    out_of_turn_choices: usize,
    shuffles: usize,
    hidden_hand_samples: usize,
    initial_pouches: usize,
    resumed: usize,
    choice_reasons: BTreeSet<String>,
    durations: Vec<Duration>,
}

fn check<T>(result: Result<T, impl Debug>) -> Check<T> {
    result.map_err(|error| format!("{error:?}"))
}

pub(super) fn assert_complete_command(state: &GameState, expected: Command) {
    let player = decision_player(state).unwrap();
    let decision = decision_for(state, player).unwrap();
    assert!(
        decision
            .candidates
            .iter()
            .any(|candidate| candidate.command == expected),
        "{player:?} 缺少完整命令 {expected:?}"
    );
    validate_offer_set(state, &decision).unwrap();
}

pub(super) fn assert_choice_answer(state: &GameState, player: &PlayerId, answer: ChoiceAnswer) {
    let choice_id = state.pending_choice.as_ref().unwrap().choice_id;
    assert_complete_command(
        state,
        Command::AnswerChoice {
            player: player.clone(),
            choice_id,
            answer,
        },
    );
}

fn decision_player(state: &GameState) -> Check<&PlayerId> {
    if state.status
        == (GameStatus::Preparing {
            stage: GamePreparationStage::InitialPouchSelection,
        })
    {
        return state
            .turn_order
            .iter()
            .find(|player| state.pouch_for(player).is_none())
            .ok_or("缺少尚未選擇錦囊的玩家".into());
    }
    if let Some(choice) = &state.pending_choice {
        return Ok(&choice.player);
    }
    if state.status == GameStatus::InProgress && state.phase == Phase::ActiveEffects {
        return state.current_player().ok_or("缺少回合玩家".into());
    }
    Err(format!(
        "缺少可處理的玩家決策：{:?} {:?}",
        state.status, state.phase
    ))
}

fn choose(
    decision: &Decision,
    player: &PlayerId,
    heuristic: &PlayerId,
    catalog: &HashMap<CardInstanceId, (Element, i32)>,
    seed: u64,
) -> usize {
    if player != heuristic {
        return StdRng::seed_from_u64(seed).random_range(0..decision.candidates.len());
    }
    decision
        .candidates
        .iter()
        .enumerate()
        .max_by_key(|(_, candidate)| score(decision, candidate, |card| catalog[&card]))
        .unwrap()
        .0
}

fn run_duel(
    seed: u64,
    heuristic_first: bool,
    version: RuleVersion,
    modules: &[RuleModuleId],
    metrics: &mut Metrics,
) -> Check<(GameOutcome, TeamId, u64)> {
    let mut seeds = StdRng::seed_from_u64(seed);
    let mut shuffle = StdRng::seed_from_u64(seeds.random());
    let policy_seed: u64 = seeds.random();
    let heuristic = PlayerId::new("heuristic");
    let random = PlayerId::new("random");
    let heuristic_team = TeamId::new("heuristic");
    let seats = vec![
        Player {
            id: heuristic.clone(),
            team: heuristic_team.clone(),
        },
        Player {
            id: random.clone(),
            team: TeamId::new("random"),
        },
    ];
    let turn_order = if heuristic_first {
        vec![heuristic.clone(), random]
    } else {
        vec![random, heuristic.clone()]
    };
    let setup = check(OfficialRules::new().configure_versioned_game_with_decks(
        version,
        seats,
        turn_order,
        modules.to_vec(),
        Vec::new(),
    ))?;
    let catalog = setup
        .card_instances
        .iter()
        .map(|card| {
            let definition = setup
                .card_defs
                .iter()
                .find(|definition| definition.id == card.definition)
                .expect("官方牌表的牌面資料必須存在");
            (
                card.instance,
                (definition.element, definition.level.value() as i32),
            )
        })
        .collect();
    let mut record = check(GameRecord::start_with_deck_preparation(
        setup,
        &mut SeededDeckPreparation::new(seeds.random()),
    ))?;
    check(record.advance_until_decision())?;

    let mut checked_opening = false;
    let mut restored = BTreeSet::new();
    for step in 0..=DECISION_LIMIT {
        if let GameStatus::Finished { conclusion } = &record.state().status {
            if !checked_opening
                || !restored.contains("choice")
                || record
                    .events()
                    .iter()
                    .filter(|event| matches!(event, GameEvent::GameEnded { .. }))
                    .count()
                    != 1
            {
                return Err("終局缺少待選擇存檔驗證或唯一的終局事件".into());
            }
            if check(record.verify_replay())? != *record.state() {
                return Err("終局回放與原局面不同".into());
            }
            return Ok((
                conclusion.outcome.clone(),
                heuristic_team,
                record.state().turn_number,
            ));
        }
        if step == DECISION_LIMIT {
            break;
        }
        if let Some(request) = &record.state().pending_randomness {
            let mut shuffled_order = request.current_order.clone();
            shuffled_order.shuffle(&mut shuffle);
            check(record.resolve_randomness(TrustedRandomnessAnswer {
                request_id: request.request_id.clone(),
                shuffled_order,
            }))?;
            metrics.shuffles += 1;
            check(record.advance_until_decision())?;
            continue;
        }
        let started = Instant::now();
        let player = decision_player(record.state())?.clone();
        let decision = decision_for(record.state(), &player)?;
        validate_offer_set(record.state(), &decision).map_err(|error| {
            format!("第 {step} 步，回合 {}：{error}", record.state().turn_number)
        })?;
        metrics.durations.push(started.elapsed());
        if !checked_opening && record.state().phase == Phase::ActiveEffects {
            check_opening_privacy(record.state(), &player, &decision)?;
            checked_opening = true;
        }
        metrics.candidates += decision.candidates.len();
        metrics.max_candidates = metrics.max_candidates.max(decision.candidates.len());
        let decision_seed = policy_seed.wrapping_add(record.recorded_event_count() as u64);
        let index = choose(&decision, &player, &heuristic, &catalog, decision_seed);
        let selected = &decision.candidates[index];
        let command = trusted_command(record.state(), selected, &mut shuffle)?;
        metrics.hidden_hand_samples += usize::from(selected.needs_random_hand());
        let is_pouch = matches!(command, Command::ChooseInitialPouch { .. });
        metrics.initial_pouches += usize::from(is_pouch);
        let is_choice = matches!(command, Command::AnswerChoice { .. });
        let out_of_turn = is_choice && record.state().current_player() != Some(&player);
        let checkpoint = if is_pouch {
            Some("preparation")
        } else if out_of_turn {
            Some("out_of_turn_choice")
        } else if is_choice {
            Some("choice")
        } else {
            None
        };
        if is_choice {
            metrics.choices += 1;
            metrics.out_of_turn_choices += usize::from(out_of_turn);
            if let Some(PublicPendingChoice::Visible { reason, .. }) = &decision.view.pending_choice
            {
                metrics.choice_reasons.insert(format!("{reason:?}"));
            }
            metrics.ordered_choices += usize::from(matches!(
                &decision.view.pending_choice,
                Some(PublicPendingChoice::Visible {
                    reason: PublicPendingChoicePresentation::Chaos,
                    ..
                })
            ));
        }
        if checkpoint.is_some_and(|reason| restored.insert(reason)) {
            let restored = restore_record(&record)?;
            let resumed = decision_for(restored.state(), &player)?;
            if record.state() != restored.state()
                || decision != resumed
                || index != choose(&resumed, &player, &heuristic, &catalog, decision_seed)
            {
                return Err("存檔重載後，待選擇或策略決策不同".into());
            }
            record = restored;
            check(record.apply(command.clone()))?;
            let after = record.recorded_event_count();
            if record.apply(command).is_ok() || record.recorded_event_count() != after {
                return Err("重送同一個待選擇答案後，紀錄又被推進".into());
            }
            metrics.resumed += 1;
        } else {
            check(record.apply(command))?;
        }
        check(record.advance_until_decision())?;
    }
    Err(format!(
        "超過 {DECISION_LIMIT} 步仍未終局（回合 {}）",
        record.state().turn_number
    ))
}

fn restore_record(record: &GameRecord) -> Check<GameRecord> {
    let saved = PersistedGameRecord::from_record(
        PersistenceMetadata {
            ruleset_id: record.setup().ruleset.as_str().into(),
            engine_version: env!("CARGO_PKG_VERSION").into(),
        },
        record,
    );
    check(check(PersistedGameRecord::from_json(&check(saved.to_json())?))?.to_record())
}

#[test]
fn out_of_turn_earth_rending_answers_resume_from_the_game_record() {
    use fewfc::domain::{
        FIVE_DIRECTIONS_LEGEND_MODULE_ID, HERO_SCHOOLS_MODULE_ID, STAR_MODULE_ID,
        TRIBULATION_MODULE_ID,
    };
    let attacker = PlayerId::new("attacker");
    let defender = PlayerId::new("defender");
    let shape = fewfc::domain::GameSetup::two_player(attacker.clone(), defender.clone(), 200);
    let rules = OfficialRules::new();
    let setup = rules
        .configure_game(
            shape.players,
            shape.turn_order,
            [
                STAR_MODULE_ID,
                FIVE_DIRECTIONS_LEGEND_MODULE_ID,
                HERO_SCHOOLS_MODULE_ID,
                TRIBULATION_MODULE_ID,
            ]
            .into_iter()
            .map(RuleModuleId::new)
            .collect(),
        )
        .unwrap();
    // 這個情境刻意配置起手以命中回合外選擇，整局對打仍各自洗牌。
    let mut deck = [31, 34, 85, 88, 67, 1, 2, 3, 4]
        .map(CardInstanceId::new)
        .to_vec();
    let remaining = rules
        .official_deck_order(&setup)
        .unwrap()
        .into_iter()
        .filter(|card| !deck.contains(card))
        .collect::<Vec<_>>();
    deck.extend(remaining);
    let mut record = GameRecord::start(setup, deck).unwrap();
    record.advance_until_decision().unwrap();
    let command = Command::PerformFormation {
        player: attacker.clone(),
        formation_id: "tribulation:earth-rending".into(),
        cards: [31, 34, 85, 88].map(CardInstanceId::new).to_vec(),
        declared_targets: Vec::new(),
    };
    assert_complete_command(record.state(), command.clone());
    record.apply(command).unwrap();
    let choice_id = record.state().pending_choice.as_ref().unwrap().choice_id;
    record
        .apply(Command::AnswerChoice {
            player: attacker.clone(),
            choice_id,
            answer: ChoiceAnswer::Environment {
                environment: Element::Fire,
            },
        })
        .unwrap();
    assert_eq!(record.state().current_player(), Some(&attacker));
    assert_eq!(decision_player(record.state()).unwrap(), &defender);
    assert!(decision_for(record.state(), &attacker).is_err());
    let before = decision_for(record.state(), &defender).unwrap();
    let mut restored = restore_record(&record).unwrap();
    assert_eq!(before, decision_for(restored.state(), &defender).unwrap());
    validate_offer_set(restored.state(), &before).unwrap();
    let command = before.candidates[0].command.clone();
    restored.apply(command.clone()).unwrap();
    let accepted_events = restored.recorded_event_count();
    assert!(restored.apply(command).is_err());
    assert_eq!(restored.recorded_event_count(), accepted_events);
    assert_eq!(&restored.verify_replay().unwrap(), restored.state());
}

fn check_opening_privacy(state: &GameState, player: &PlayerId, original: &Decision) -> Check<()> {
    let mut altered = state.clone();
    let opponent = altered
        .hands
        .iter()
        .find(|hand| &hand.player != player)
        .ok_or("缺少對手")?
        .player
        .clone();
    let hidden_card = altered
        .hand(&opponent)
        .and_then(|cards| cards.first())
        .copied()
        .ok_or("對手沒有可交換的開局手牌")?;
    let deck = altered.deck_for_mut(&opponent).ok_or("缺少開局牌堆")?;
    let deck_card = deck.first_mut().ok_or("牌堆沒有可交換的開局牌")?;
    let replacement = std::mem::replace(deck_card, hidden_card);
    deck.rotate_left(1);
    altered
        .hands
        .iter_mut()
        .find(|hand| hand.player == opponent)
        .unwrap()
        .cards[0] = replacement;
    if *original != decision_for(&altered, player)? {
        return Err("變更開局隱藏手牌與牌序後，策略輸入有差異".into());
    }
    Ok(())
}

#[test]
fn shuffled_heuristic_vs_random_reaches_a_replayable_conclusion() {
    duel_batch(RuleVersion::V5_17, &[], 8);
}

#[test]
fn full_5_16_shuffled_duels() {
    full_duel_batch(RuleVersion::V5_16);
}

#[test]
fn full_5_17_shuffled_duels() {
    full_duel_batch(RuleVersion::V5_17);
}

fn full_duel_batch(version: RuleVersion) {
    let rules = OfficialRules::new();
    let modules = rules
        .rule_module_catalog()
        .into_iter()
        .map(|module| module.id)
        .filter(|module| version.allows_module(module))
        .collect::<Vec<_>>();
    duel_batch(version, &modules, 2);
}

fn duel_batch(version: RuleVersion, modules: &[RuleModuleId], default_games: u64) {
    let number =
        |name, default| env::var(name).map_or(default, |value| value.parse::<u64>().unwrap());
    let master_seed = number("FEWFC_DUEL_SEED", 7_095_183_046_177);
    let games = number("FEWFC_DUEL_GAMES", default_games);
    assert!(games > 0, "請指定大於零的局數");
    let mut seeds = StdRng::seed_from_u64(master_seed);
    let mut metrics = Metrics::default();
    let (mut heuristic_wins, mut random_wins, mut draws, mut turns) = (0, 0, 0, Vec::new());
    let mut failures = Vec::new();
    for game in 0..games {
        let seed = seeds.random();
        let heuristic_first = game.is_multiple_of(2);
        match run_duel(seed, heuristic_first, version, modules, &mut metrics) {
            Ok((outcome, team, turn)) => {
                turns.push(turn);
                match outcome {
                    GameOutcome::Winner(winner) if winner == team => heuristic_wins += 1,
                    GameOutcome::Winner(_) => random_wins += 1,
                    GameOutcome::Draw => draws += 1,
                }
            }
            Err(error) => failures.push(format!(
                "局 {game} 種子 {seed}，啟發式先手 {heuristic_first}：{error}"
            )),
        }
    }
    turns.sort_unstable();
    metrics.durations.sort_unstable();
    let decisions = metrics.durations.len();
    let p95 = decisions
        .checked_mul(95)
        .map(|value| value.div_ceil(100))
        .and_then(|rank| rank.checked_sub(1))
        .map(|index| metrics.durations[index]);
    println!(
        "version={version:?} modules={} seed={master_seed} games={games} finished={} heuristic_wins={heuristic_wins} random_wins={random_wins} draws={draws} turns_min={:?} turns_max={:?} decisions={decisions} candidates={} max_candidates={} choices={} ordered_choices={} out_of_turn_choices={} trusted_shuffles={} hidden_hand_samples={} initial_pouches={} reloaded={} candidates_p95={p95:?}\nchoice_reasons={:?}",
        modules.len(),
        turns.len(),
        turns.first(),
        turns.last(),
        metrics.candidates,
        metrics.max_candidates,
        metrics.choices,
        metrics.ordered_choices,
        metrics.out_of_turn_choices,
        metrics.shuffles,
        metrics.hidden_hand_samples,
        metrics.initial_pouches,
        metrics.resumed,
        metrics.choice_reasons,
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
