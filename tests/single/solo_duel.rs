use std::fmt::Debug;

use fewfc::application::GameRecord;
use fewfc::application::computer_player::{choose_command, decision_for};
use fewfc::domain::{
    CardInstanceId, ChoiceAnswer, Command, Element, GamePreparationStage, GameState, GameStatus,
    Phase, PlayerId, RuleModuleId,
};
use fewfc::infrastructure::{PersistedGameRecord, PersistenceMetadata};
use fewfc::rules::OfficialRules;

type Check<T> = Result<T, String>;

#[path = "solo_duel/commands.rs"]
mod commands;
#[path = "../../examples/hand_curve_experiment/trusted_command.rs"]
mod trusted_command;
use commands::validate_offer_set;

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
fn computer_conserves_cards_against_a_small_shield_and_respects_environment_healing() {
    use fewfc::domain::FIVE_DIRECTIONS_LEGEND_MODULE_ID;

    let attacker = PlayerId::new("attacker");
    let defender = PlayerId::new("defender");
    let shape = fewfc::domain::GameSetup::two_player(attacker.clone(), defender.clone(), 100);
    let rules = OfficialRules::new();
    let setup = rules
        .configure_game(
            shape.players,
            shape.turn_order,
            vec![RuleModuleId::new(FIVE_DIRECTIONS_LEGEND_MODULE_ID)],
        )
        .unwrap();
    let get_card = |element, level| {
        setup
            .card_instances
            .iter()
            .find(|card| {
                setup.card_defs.iter().any(|definition| {
                    definition.id == card.definition
                        && definition.element == element
                        && definition.level.value() == level
                })
            })
            .unwrap()
            .instance
    };
    let small_attack = get_card(Element::Metal, 1);
    let start = |fourth| {
        let mut deck = vec![
            small_attack,
            get_card(Element::Metal, 4),
            get_card(Element::Metal, 5),
            fourth,
        ];
        let rest = rules
            .official_deck_order(&setup)
            .unwrap()
            .into_iter()
            .filter(|card| !deck.contains(card))
            .collect::<Vec<_>>();
        deck.extend(rest);
        let mut record = GameRecord::start(setup.clone(), deck).unwrap();
        record.advance_until_decision().unwrap();
        record.state().clone()
    };
    let mut water_environment = start(get_card(Element::Wood, 2));
    assert!(
        matches!(choose_command(&water_environment, &attacker).unwrap(),
        Command::PerformFormation { formation_id, .. } if formation_id == "triple-metal")
    );
    water_environment.environment = Some(Element::Water);
    assert!(
        matches!(choose_command(&water_environment, &attacker).unwrap(),
        Command::PerformFormation { formation_id, .. } if formation_id == "wood-strike" || formation_id == "weapon")
    );

    let mut shielded = start(get_card(Element::Metal, 2));
    shielded
        .shields
        .iter_mut()
        .find(|shield| shield.player == defender)
        .unwrap()
        .value = 3;
    let normal_hp_command = choose_command(&shielded, &attacker).unwrap();
    shielded.hp[1].hp = 5;
    let command = choose_command(&shielded, &attacker).unwrap();
    assert_eq!(command, normal_hp_command);
    assert!(
        matches!(&command, Command::PerformFormation { formation_id, cards, .. }
        if formation_id == "metal-strike" && cards == &[small_attack]),
        "{command:?}"
    );
    for event in rules.decide_command(&shielded, command).unwrap() {
        fewfc::application::apply_event(&mut shielded, &event);
    }
    loop {
        let events = rules.advance_automatic(&shielded).unwrap();
        if events.is_empty() {
            break;
        }
        for event in events {
            fewfc::application::apply_event(&mut shielded, &event);
        }
    }
    assert_eq!(shielded.hp[1].hp, 5);
    assert!(shielded.shields.iter().all(|shield| shield.value == 0));
}

#[test]
fn computer_uses_the_two_card_formation_when_single_cards_cannot_finish() {
    let [player, opponent] = ["p1", "p2"].map(PlayerId::new);
    let setup = fewfc::domain::GameSetup::two_player(player.clone(), opponent, 100);
    let rules = OfficialRules::new();
    let setup = rules
        .configure_game(setup.players, setup.turn_order, Vec::new())
        .unwrap();
    let card = |element, level| {
        setup
            .card_instances
            .iter()
            .find(|instance| {
                setup.card_defs.iter().any(|definition| {
                    definition.id == instance.definition
                        && definition.element == element
                        && definition.level.value() == level
                })
            })
            .unwrap()
            .instance
    };
    let hand = [
        card(Element::Metal, 2),
        card(Element::Metal, 3),
        card(Element::Wood, 5),
        card(Element::Fire, 2),
    ];
    let mut deck = hand.to_vec();
    deck.extend(
        rules
            .official_deck_order(&setup)
            .unwrap()
            .into_iter()
            .filter(|card| !hand.contains(card)),
    );
    let mut record = GameRecord::start(setup, deck).unwrap();
    record.advance_until_decision().unwrap();
    let mut state = record.state().clone();
    state.hp[0].hp = 8;
    state.hp[1].hp = 10;
    let selected = choose_command(&state, &player).unwrap();
    assert!(
        matches!(&selected, Command::PerformFormation { formation_id, cards, .. }
        if formation_id == "weapon" && cards == &hand[..2]),
        "{selected:?}"
    );
    assert!(matches!(
        rules.decide_command(&state, selected).unwrap().last(),
        Some(fewfc::domain::GameEvent::GameEnded { .. })
    ));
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
