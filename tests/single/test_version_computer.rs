use super::*;
use fewfc::application::computer_player::{choose_command, decision_for, score};

fn play_computer(game: &mut GameState) -> Command {
    let choice = choose_command(game, &p1()).unwrap();
    apply(game, choice.clone());
    choice
}

fn formation_score(game: &GameState, id: &str) -> i32 {
    let decision = decision_for(game, &p1()).unwrap();
    let action = decision.candidates.iter().find(|action| matches!(
        &action.command, Command::PerformFormation { formation_id, .. } if formation_id == id
    )).unwrap();
    score(&decision, action, |card| {
        let def = game.card_def(card).unwrap();
        (def.element, def.level.value() as i32)
    })
}

#[test]
fn illusion_uses_the_element_that_finishes_the_game() {
    let mut game = state("dual:mage-mesmer");
    game.environment = Some(Fire);
    game.hp[1].hp = 22;
    deal(&mut game, &[(Metal, 2), (Earth, 2)]);
    let choice = play_computer(&mut game);
    assert!(
        matches!(&choice, Command::ActivateProfessionAbility { ability_id, declared_element: Some(Fire), .. } if ability_id=="illusion"),
        "{choice:?}"
    );
    play_computer(&mut game);
    assert_eq!(game.hp[1].hp, 0);
}

#[test]
fn backlight_followed_by_special_halberd_beats_warrior_resistance() {
    let mut game = state("dual:battle-mage");
    game.hp[0].hp = 60;
    game.hp[1].hp = 70;
    set_profession(&mut game, "p2", "warrior");
    deal(&mut game, &[(Wood, 2), (Earth, 2), (Water, 2), (Metal, 2)]);
    assert!(
        matches!(play_computer(&mut game), Command::ActivateProfessionAbility {ability_id,..} if ability_id=="dual:backlight")
    );
    assert!(
        matches!(play_computer(&mut game), Command::PerformFormation {formation_id,..} if formation_id=="dual:divine-halberd-special")
    );
    assert_eq!(game.hp[1].hp, 0);
}

#[test]
fn azure_cloud_and_wind_riding_fan_keep_the_three_and_do_not_peek() {
    // 書仙的水３也可作為青雲步代價，應留下它接凌風扇。
    for (role, element) in [
        ("jianghu:ink-seeker", Fire),
        ("jianghu:book-immortal", Water),
    ] {
        let mut game = state(role);
        let hand = deal(&mut game, &[(Wood, 2), (element, 3)]);
        let choice = choose_command(&game, &p1()).unwrap();
        assert_eq!(choice, activate("jianghu:azure-cloud-step", vec![hand[0]]));
        game.deck.reverse();
        assert_eq!(choose_command(&game, &p1()).unwrap(), choice);
        apply(&mut game, choice);
        play_computer(&mut game);
        assert!(
            matches!(play_computer(&mut game),Command::PerformFormation{formation_id,..} if formation_id=="jianghu:wind-riding-fan")
        );
        assert_eq!(game.turn_draw_bonus_by_player.get(&p1()), Some(&1));
    }
}

#[test]
fn azure_cloud_returns_the_five_that_completes_the_book_immortal_pair() {
    let mut game = state("jianghu:ink-seeker");
    let selected = deal(&mut game, &[(Wood, 1), (Fire, 5), (Metal, 3)]);
    let option = cards(&game, &[(Fire, 5), (Fire, 5), (Earth, 5)]);
    for &card in option[1..].iter().rev() {
        game.deck.retain(|&other| other != card);
        game.deck.insert(0, card);
    }
    apply(
        &mut game,
        activate("jianghu:azure-cloud-step", vec![selected[0]]),
    );
    play_computer(&mut game);
    assert_eq!(game.deck[0], option[1]);
}

#[test]
fn guarded_targets_deny_the_value_of_bind_and_the_delayed_fan() {
    for (role, id, cards) in [
        (
            "dual:shadow-seeker",
            "dual:shadow-bind",
            vec![(Metal, 4), (Wood, 3), (Earth, 3)],
        ),
        (
            "jianghu:book-immortal",
            "jianghu:fan-beyond-heaven",
            vec![(Metal, 5)],
        ),
    ] {
        let mut game = state(role);
        deal(&mut game, &cards);
        assert!(formation_score(&game, id) > 0, "{id}");
        protect(&mut game, p2());
        assert!(formation_score(&game, id) <= 0, "{id}");
    }
}

#[test]
fn void_meridian_prices_protection_once_per_team_in_two_vs_two() {
    let mut config = play::setup(
        4,
        &[
            STAR_MODULE_ID,
            FIVE_DIRECTIONS_LEGEND_MODULE_ID,
            HERO_SCHOOLS_MODULE_ID,
        ],
    );
    config.rule_version = RuleVersion::Test;
    config
        .enabled_rule_modules
        .push(RuleModuleId::new(SUPER_DUAL_SCHOOLS_MODULE_ID));
    let mut game = GameState::from_setup(&config);
    game.phase = Phase::ActiveEffects;
    game.environment = Some(Fire);
    game.hp[0].hp = 15;
    game.hp[1].hp = 15;
    deal(&mut game, &[(Metal, 3), (Wood, 3), (Water, 3)]);
    let id = "void-meridian-severing";
    let mut enemy = game.clone();
    protect(&mut enemy, p2());
    assert!(formation_score(&enemy, id) < -5000);
    protect(&mut game, PlayerId::new("p3"));
    assert!(formation_score(&game, id) > 5000);
    play_computer(&mut game);
    assert_eq!((game.hp[0].hp, game.hp[1].hp), (15, 0));
    assert_eq!(game.environment, None);
}

#[test]
fn advances_to_each_test_profession_when_the_remaining_hand_supports_it() {
    for (from, to, hand) in [
        (
            "warrior",
            "dual:battle-mage",
            vec![(Fire, 3), (Fire, 4), (Metal, 2), (Water, 2), (Wood, 2)],
        ),
        (
            "warrior",
            "dual:war-seeker",
            vec![(Wood, 3), (Wood, 4), (Metal, 1), (Water, 2), (Earth, 4)],
        ),
        (
            "windwalker",
            "dual:shadow-seeker",
            vec![(Wood, 3), (Wood, 4), (Metal, 5), (Fire, 2), (Earth, 4)],
        ),
        (
            "windwalker",
            "dual:illusion-walker",
            vec![(Water, 3), (Water, 4), (Wood, 2), (Wood, 2)],
        ),
        (
            "mesmer",
            "dual:mage-mesmer",
            vec![(Fire, 3), (Fire, 4), (Earth, 1), (Wood, 2)],
        ),
        (
            "jianghu:ink-seeker",
            "jianghu:book-immortal",
            vec![(Fire, 5), (Fire, 5), (Earth, 5), (Metal, 1)],
        ),
    ] {
        let mut game = state(from);
        deal(&mut game, &hand);
        let choice = play_computer(&mut game);
        assert_eq!(
            game.profession_for(&p1()).unwrap().as_str(),
            to,
            "{from}: {choice:?}"
        );
    }
}

#[test]
fn ink_seeker_keeps_the_pair_for_book_immortal_when_other_routes_are_available() {
    let mut game = state("first-wanderer");
    let hand = deal(
        &mut game,
        &[(Earth, 3), (Earth, 3), (Wood, 5), (Wood, 5), (Metal, 3)],
    );
    for turn in (1..=31).step_by(2) {
        game.turn_number = turn;
        let choice = choose_command(&game, &p1()).unwrap();
        if let Command::ChangeProfession {
            profession, cards, ..
        } = &choice
            && profession.as_str() == "jianghu:ink-seeker"
        {
            // 付兩張土３，才能留兩張木５升書仙並以金３接凌風扇。
            assert_eq!(cards, &hand[..2]);
            apply(&mut game, choice);
            assert_eq!(
                game.profession_for(&p1()).unwrap().as_str(),
                "jianghu:ink-seeker"
            );
            return;
        }
    }
    panic!("尋墨客未入選");
}

#[test]
fn prefers_immediate_win_over_advancing_or_preparing_a_fan() {
    let mut game = state("jianghu:ink-seeker");
    game.hp[1].hp = 10;
    deal(&mut game, &[(Wood, 2), (Water, 3), (Earth, 5), (Earth, 5)]);
    play_computer(&mut game);
    assert_eq!(game.hp[1].hp, 0);
}

#[test]
fn skyfall_attacks_through_a_counter_and_sword_protects_against_a_reply() {
    let mut game = state("dual:war-seeker");
    game.hp[1].hp = 58;
    game.counter_effects.push(CounterEffect {
        owner: p2(),
        effect_id: "dao-defense".into(),
        established_on_turn: 0,
    });
    deal(&mut game, &[(Fire, 1), (Metal, 2), (Water, 3), (Earth, 5)]);
    assert!(
        matches!(play_computer(&mut game),Command::PerformFormation{formation_id,..} if formation_id=="dual:skyfall")
    );
    assert_eq!(game.hp[1].hp, 0);

    let mut game = state("dual:illusion-walker");
    let enemy = cards(&game, &[(Fire, 3), (Fire, 5), (Water, 4), (Earth, 2)]);
    set_hand(&mut game, "p2", enemy);
    game.hp[0].hp = 7;
    deal(&mut game, &[(Wood, 2), (Wood, 2), (Fire, 4)]);
    play_computer(&mut game);
    assert!(status(&game, p1(), "PhantomSword"));
}

#[test]
fn water_fan_uses_the_visible_pattern_and_the_book_immortal_threshold() {
    for (profession, expected) in [
        ("jianghu:ink-seeker", false),
        ("jianghu:book-immortal", true),
    ] {
        let mut game = state(profession);
        deal(&mut game, &[(Metal, 1), (Fire, 3)]);
        game.turn_number = 2;
        let before = formation_score(&game, "jianghu:water-dotting-fan");
        game.last_formation_by_player.insert(
            p2(),
            LastFormationUse {
                formation_id: "generating-formation".into(),
                resolved_effect_id: "generating-formation".into(),
                used_cards: game.deck[10..12].to_vec(),
                resolved_turn: 1,
            },
        );
        assert_eq!(
            formation_score(&game, "jianghu:water-dotting-fan") > before,
            expected
        );
        protect(&mut game, p2());
        assert!(formation_score(&game, "jianghu:water-dotting-fan") <= 0);
    }
}

#[test]
fn shadow_seeker_can_win_by_reversing_generation_through_a_shield() {
    let mut game = state("dual:shadow-seeker");
    game.hp[0].hp = 80;
    game.hp[1].hp = 11;
    game.shields
        .iter_mut()
        .find(|shield| shield.player == p2())
        .unwrap()
        .value = 80;
    deal(&mut game, &[(Water, 3), (Wood, 4)]);
    let choice = play_computer(&mut game);
    assert!(
        matches!(&choice, Command::PerformFormation { formation_id, .. } if formation_id=="generating-formation"),
        "{choice:?}"
    );
    assert_eq!((game.hp[0].hp, game.hp[1].hp), (91, 0));
}

#[test]
fn book_immortal_uses_heaven_fan_but_recognizes_that_damage_is_delayed() {
    let mut game = state("jianghu:book-immortal");
    game.hp[1].hp = 18;
    deal(&mut game, &[(Metal, 5), (Earth, 3)]);
    assert!(formation_score(&game, "jianghu:fan-beyond-heaven") < 5000);
    let choice = play_computer(&mut game);
    assert!(
        matches!(&choice, Command::PerformFormation { formation_id, .. } if formation_id=="jianghu:fan-beyond-heaven"),
        "{choice:?}"
    );
    assert_eq!(game.hp[1].hp, 18);
    assert!(status(&game, p2(), "JianghuFanBeyondHeaven"));
}
