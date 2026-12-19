use fewfc::application::{advance_automatic, apply_event, handle_command};
use fewfc::domain::{Element::*, *};
use fewfc::rules::{OfficialRules, PlayableAction};
mod support;
use support::record as play;
fn setup() -> GameSetup {
    let players = vec![
        Player {
            id: PlayerId::new("p1"),
            team: TeamId::new("team:a"),
        },
        Player {
            id: PlayerId::new("p2"),
            team: TeamId::new("team:b"),
        },
    ];
    OfficialRules::new()
        .configure_versioned_game_with_decks(
            RuleVersion::Test,
            players,
            vec![PlayerId::new("p1"), PlayerId::new("p2")],
            vec![
                RuleModuleId::new(STAR_MODULE_ID),
                RuleModuleId::new(FIVE_DIRECTIONS_LEGEND_MODULE_ID),
                RuleModuleId::new(HERO_SCHOOLS_MODULE_ID),
                RuleModuleId::new(SUPER_DUAL_SCHOOLS_MODULE_ID),
                RuleModuleId::new(CONFLUENCE_GENERATION_MODULE_ID),
            ],
            vec![],
        )
        .unwrap()
}
fn state(profession: &str) -> GameState {
    let setup = setup();
    let mut state = GameState::from_setup(&setup);
    state.phase = Phase::ActiveEffects;
    set_profession(&mut state, "p1", profession);
    state.deck = OfficialRules::new().official_deck_order(&setup).unwrap();
    state
}

fn cards(state: &GameState, requested: &[(Element, u32)]) -> Vec<CardInstanceId> {
    let mut used = Vec::new();
    requested
        .iter()
        .map(|(element, level)| {
            let card = state
                .card_instances
                .iter()
                .map(|instance| instance.instance)
                .find(|instance| {
                    !used.contains(instance)
                        && state.card_def(*instance).is_some_and(|definition| {
                            definition.element == *element && definition.level.value() == *level
                        })
                })
                .unwrap();
            used.push(card);
            card
        })
        .collect()
}

fn set_hand(state: &mut GameState, player: &str, cards: Vec<CardInstanceId>) {
    state.deck.retain(|c| !cards.contains(c));
    state
        .hands
        .iter_mut()
        .find(|hand| hand.player == PlayerId::new(player))
        .unwrap()
        .cards = cards;
}

fn set_profession(state: &mut GameState, player: &str, profession: &str) {
    state
        .professions
        .retain(|owned| owned.player != PlayerId::new(player));
    state.professions.push(PlayerProfession {
        player: PlayerId::new(player),
        profession: ProfessionId::new(profession),
    });
}

fn p1() -> PlayerId {
    PlayerId::new("p1")
}
fn p2() -> PlayerId {
    PlayerId::new("p2")
}
fn apply(game: &mut GameState, cmd: Command) -> Vec<GameEvent> {
    let events = handle_command(game, cmd).unwrap();
    for event in &events {
        apply_event(game, event);
    }
    events
}
fn deal(game: &mut GameState, spec: &[(Element, u32)]) -> Vec<CardInstanceId> {
    let selected = cards(game, spec);
    set_hand(game, "p1", selected.clone());
    selected
}
fn preview(game: &GameState, selected: &[CardInstanceId], id: &str) -> u32 {
    use fewfc::rules::{EffectAmount, ImmediateEffect, RuleConsequence};
    OfficialRules::new()
        .playable_actions(game, &p1(), selected)
        .unwrap()
        .into_iter()
        .find_map(|action| {
            let PlayableAction::PerformFormation(c) = action else {
                return None;
            };
            if c.formation_id != id {
                return None;
            }
            c.detail.consequences.iter().find_map(|item| match item {
                RuleConsequence::ImmediateEffect {
                    effect:
                        ImmediateEffect::Attack {
                            points: EffectAmount::Fixed { value },
                            ..
                        },
                    ..
                } => Some(*value),
                _ => None,
            })
        })
        .unwrap()
}
fn perform(game: &mut GameState, formation: &str, spec: &[(Element, u32)]) -> Vec<GameEvent> {
    let cards = deal(game, spec);
    apply(
        game,
        Command::PerformFormation {
            player: p1(),
            formation_id: formation.to_string(),
            cards,
            declared_targets: vec![],
        },
    )
}
fn activate(ability: &str, cards: Vec<CardInstanceId>) -> Command {
    Command::ActivateProfessionAbility {
        player: p1(),
        ability_id: ability.to_string(),
        cards,
        target_card: None,
        declared_element: (ability == "illusion").then_some(Fire),
        declared_level: (ability == "illusion").then_some(3),
    }
}
fn status(game: &GameState, player: PlayerId, kind: &str) -> bool {
    game.statuses
        .iter()
        .any(|s| s.owner == StatusOwner::Player(player.clone()) && s.kind == kind)
}
fn protect(game: &mut GameState, player: PlayerId) {
    game.statuses.push(StatusEffect {
        id: "sword".into(),
        owner: StatusOwner::Player(player.clone()),
        kind: "PhantomSword".into(),
        duration: StatusDuration::UntilTurnStart { player },
        value: None,
    });
}

#[test]
fn all_ten_routes_use_the_exact_current_profession_and_level_sum() {
    for (parent, element, target) in [
        ("warrior", Fire, "dual:battle-mage"),
        ("mage", Metal, "dual:battle-mage"),
        ("seeker", Metal, "dual:war-seeker"),
        ("warrior", Wood, "dual:war-seeker"),
        ("windwalker", Wood, "dual:shadow-seeker"),
        ("seeker", Earth, "dual:shadow-seeker"),
        ("mesmer", Earth, "dual:illusion-walker"),
        ("windwalker", Water, "dual:illusion-walker"),
        ("mage", Water, "dual:mage-mesmer"),
        ("mesmer", Fire, "dual:mage-mesmer"),
    ] {
        let mut game = state(parent);
        let change = |cards| Command::ChangeProfession {
            player: p1(),
            profession: ProfessionId::new(target),
            cards,
        };
        let low = deal(&mut game, &[(element, 5)]);
        assert!(handle_command(&game, change(low)).is_err());
        let valid = deal(&mut game, &[(element, 2), (element, 4)]);
        assert!(OfficialRules::new().playable_actions(&game,&p1(),&valid).unwrap().iter().any(|a|matches!(a,PlayableAction::ChangeProfession(c) if c.profession_id.as_str()==target)));
        apply(&mut game, change(valid));
        assert_eq!(game.profession_for(&p1()).unwrap().as_str(), target);
        let retry = deal(&mut game, &[(element, 3), (element, 4)]);
        assert!(handle_command(&game, change(retry)).is_err());
    }
}

#[test]
fn backlight_threshold_and_both_halberd_modes() {
    for id in ["dual:divine-halberd", "dual:divine-halberd-special"] {
        for health in [60, 61] {
            let mut game = state("dual:battle-mage");
            game.hp[0].hp = health;
            let light = activate("dual:backlight", vec![]);
            if health == 60 {
                apply(&mut game, light.clone());
            }
            assert!(handle_command(&game, light).is_err());
            let spec = [(Metal, 2), (Wood, 2), (Water, 2), (Fire, 2)];
            let selected = deal(&mut game, &spec);
            assert_eq!(
                preview(&game, &selected, id),
                if health == 60 { 75 } else { 60 }
            );
            perform(&mut game, id, &spec);
            assert_eq!(game.hp[1].hp, if health == 60 { 125 } else { 140 });
        }
    }
}

#[test]
fn war_seeker_can_defend_with_wood_and_skyfall_ignores_counter_then_draws_one_less() {
    let mut game = state("dual:war-seeker");
    perform(&mut game, "defense", &[(Wood, 3)]);
    let mut game = state("dual:war-seeker");
    game.counter_effects.push(CounterEffect {
        owner: p2(),
        effect_id: "dao-defense".into(),
        established_on_turn: 0,
    });
    perform(
        &mut game,
        "dual:skyfall",
        &[(Wood, 1), (Water, 2), (Earth, 3), (Metal, 5)],
    );
    assert_eq!(game.hp[1].hp, 140);
    let events = advance_automatic(&game).unwrap();
    assert!(events.iter().any(|e|matches!(e,GameEvent::CardsDrawnForTurnDiscardChoice{drawn_cards,..} if drawn_cards.len()==2)));
}

#[test]
fn reverse_generation_uses_rounded_points_for_two_and_three_card_patterns() {
    for (used, points) in [
        (vec![(Water, 1), (Wood, 2)], 5),
        (vec![(Water, 2), (Wood, 3), (Fire, 2)], 11),
    ] {
        let mut game = state("dual:shadow-seeker");
        game.hp[0].hp = 100;
        perform(&mut game, "generating-formation", &used);
        assert_eq!((game.hp[0].hp, game.hp[1].hp), (100 + points, 200 - points));
    }
}

#[test]
fn shadow_bind_requires_ten_and_does_not_apply_through_a_sword() {
    for guarded in [false, true] {
        let mut game = state("dual:shadow-seeker");
        if guarded {
            protect(&mut game, p2());
        }
        let low = deal(&mut game, &[(Metal, 3), (Wood, 3), (Earth, 3)]);
        assert!(!OfficialRules::new().playable_actions(&game,&p1(),&low).unwrap().iter().any(|a|matches!(a,PlayableAction::PerformFormation(c) if c.formation_id=="dual:shadow-bind")));
        perform(
            &mut game,
            "dual:shadow-bind",
            &[(Metal, 4), (Wood, 3), (Earth, 3)],
        );
        assert_eq!(game.hp[1].hp, if guarded { 200 } else { 185 });
        for kind in ["CannotAct", "CannotDraw"] {
            assert_eq!(status(&game, p2(), kind), !guarded);
        }
    }
}

#[test]
fn sword_protects_even_if_countered_and_prevents_attack_damage() {
    let mut game = state("dual:illusion-walker");
    game.counter_effects.push(CounterEffect {
        owner: p2(),
        effect_id: "dao-defense".into(),
        established_on_turn: 0,
    });
    perform(&mut game, "dual:phantom-sword", &[(Wood, 2), (Wood, 2)]);
    assert_eq!(game.hp[1].hp, 200);
    assert!(status(&game, p1(), "PhantomSword"));
    let mut game = state("dual:mage-mesmer");
    protect(&mut game, p2());
    perform(&mut game, "dual:vortex", &[(Metal, 1)]);
    assert_eq!(game.hp[1].hp, 200);
}

#[test]
fn mage_mesmer_research_changes_only_illusion_strikes() {
    let mut game = state("dual:mage-mesmer");
    let selected = deal(&mut game, &[(Metal, 1), (Wood, 1)]);
    apply(&mut game, activate("illusion", selected));
    assert_eq!(preview(&game, &[], "fire-strike"), 12);
    perform(&mut game, "fire-strike", &[]);
    assert_eq!(game.hp[1].hp, 188);
    let mut ordinary = state("dual:mage-mesmer");
    perform(&mut ordinary, "fire-strike", &[(Fire, 3)]);
    assert_eq!(ordinary.hp[1].hp, 193);
    let mut vortex = state("dual:mage-mesmer");
    perform(&mut vortex, "dual:vortex", &[(Fire, 1)]);
    assert_eq!(vortex.hp[1].hp, 190);
}

#[test]
fn confluence_ink_progression_replays_without_dual_schools() {
    let mut config = setup();
    config
        .enabled_rule_modules
        .retain(|m| m.as_str() != SUPER_DUAL_SCHOOLS_MODULE_ID);
    let mut record = play::start_with_reserves(
        config,
        &[&[1, 9, 10], &[19, 20, 21, 22, 23]],
        &[&[17, 18], &[]],
    );
    play::change(&mut record, &p1(), "first-wanderer", &[1]);
    play::finish(&mut record, &p1());
    play::perform(&mut record, &p2(), "wood-strike", &[19]);
    play::finish(&mut record, &p2());
    play::change(&mut record, &p1(), "jianghu:ink-seeker", &[9, 10]);
    play::finish(&mut record, &p1());
    play::perform(&mut record, &p2(), "wood-strike", &[20]);
    play::finish(&mut record, &p2());
    play::change(&mut record, &p1(), "jianghu:book-immortal", &[17, 18]);
    play::assert_replay(&record);
}

#[test]
fn azure_cloud_step_returns_one_discards_one_and_boosts_wind_riding_fan() {
    for profession in ["jianghu:ink-seeker", "jianghu:book-immortal"] {
        let mut game = state(profession);
        let hand = deal(&mut game, &[(Wood, 1), (Fire, 3)]);
        assert!(handle_command(&game, activate("jianghu:meteor-step", vec![hand[1]])).is_err());
        let (discard, top) = (game.deck[0], game.deck[1]);
        apply(
            &mut game,
            activate("jianghu:azure-cloud-step", vec![hand[0]]),
        );
        let choice_id = game.pending_choice.as_ref().unwrap().choice_id;
        apply(
            &mut game,
            Command::AnswerChoice {
                player: p1(),
                choice_id,
                answer: ChoiceAnswer::Cards { cards: vec![top] },
            },
        );
        assert_eq!(game.deck[0], top);
        assert!(game.discard.contains(&discard) && game.discard.contains(&hand[0]));
        assert_eq!(game.hand(&p1()).unwrap(), &hand[1..]);
        perform(&mut game, "jianghu:wind-riding-fan", &[(Fire, 3)]);
        assert_eq!(game.hp[1].hp, 190);
        assert_eq!(game.turn_draw_bonus_by_player.get(&p1()), Some(&1));
    }
}

#[test]
fn water_dotting_fan_checks_original_pattern_length_only_on_the_previous_turn() {
    for (book, formation, used, turn, expected) in [
        (false, "radiance", 3, 1, true),
        (false, "radiance", 4, 0, false),
        (false, "generating-formation", 3, 1, false),
        (true, "generating-formation", 2, 1, true),
        (true, "metamorphosis", 2, 1, false),
        (true, "instant-shadow-death", 5, 1, false),
    ] {
        let mut game = state(if book {
            "jianghu:book-immortal"
        } else {
            "jianghu:ink-seeker"
        });
        game.turn_number = 2;
        game.last_formation_by_player.insert(
            p2(),
            LastFormationUse {
                formation_id: formation.into(),
                resolved_effect_id: "radiance".into(),
                used_cards: game.deck[10..10 + used].to_vec(),
                resolved_turn: turn,
            },
        );
        perform(&mut game, "jianghu:water-dotting-fan", &[(Wood, 1)]);
        assert_eq!(game.hp[1].hp, 195);
        for kind in ["CannotAct", "CannotDraw"] {
            assert_eq!(status(&game, p2(), kind), expected, "{formation}");
        }
    }
}
fn watch_fire(game: &mut GameState, player: PlayerId) {
    game.statuses.push(StatusEffect {
        id: "watch".into(),
        owner: StatusOwner::Player(player.clone()),
        kind: "PouchWatchFire".into(),
        duration: StatusDuration::UntilTurnEnd { player },
        value: None,
    });
}

#[test]
fn heaven_fan_checks_caster_then_applies_before_draw_even_on_skipped_turns() {
    let id = "jianghu:fan-beyond-heaven";
    for caster_suppressed in [true, false] {
        let mut game = state("jianghu:book-immortal");
        if caster_suppressed {
            watch_fire(&mut game, p1());
        } else {
            protect(&mut game, p2());
        }
        perform(&mut game, id, &[(Water, 5)]);
        assert!(!status(&game, p2(), "JianghuFanBeyondHeaven"));
    }
    for (guarded, skip) in [(true, false), (false, false), (false, true)] {
        let mut game = state("jianghu:book-immortal");
        perform(&mut game, id, &[(Fire, 5)]);
        assert_eq!(game.hp[1].hp, 200);
        assert!(status(&game, p2(), "JianghuFanBeyondHeaven"));
        game.turn_number = 2;
        game.current_turn_index = 1;
        if skip {
            game.phase = Phase::ActiveEffects;
            for kind in ["CannotAct", "CannotDraw"] {
                game.statuses.push(StatusEffect {
                    id: kind.to_owned(),
                    kind: kind.to_owned(),
                    owner: StatusOwner::Player(p2()),
                    value: None,
                    duration: StatusDuration::UntilTurnEnd { player: p2() },
                });
            }
            apply(
                &mut game,
                Command::PassAction {
                    player: p2(),
                    reason: PassActionReason::CannotActByStatus,
                },
            );
        }
        assert_eq!(game.phase, Phase::TurnDraw);
        watch_fire(&mut game, p2());
        if guarded {
            protect(&mut game, p2());
        }
        let events = advance_automatic(&game).unwrap();
        assert!(matches!(
            events.first(),
            Some(GameEvent::JianghuDelayedDamageResolved { .. })
        ));
        if skip {
            assert!(matches!(
                events.get(1),
                Some(GameEvent::TurnDrawSkipped { .. })
            ));
        } else {
            assert!(matches!(
                events.get(1),
                Some(GameEvent::CardsDrawnForTurnDiscardChoice { .. })
            ));
        }
        for e in &events {
            apply_event(&mut game, e);
        }
        assert_eq!(game.hp[1].hp, if guarded { 200 } else { 180 });
        assert!(!status(&game, p2(), "JianghuFanBeyondHeaven"));
    }
}

#[test]
fn righteous_spirit_shortens_radiance_and_sword_blocks_hand_inspection() {
    for guarded in [true, false] {
        let mut game = state("warrior");
        set_profession(&mut game, "p2", "jianghu:book-immortal");
        if guarded {
            protect(&mut game, p2());
        }
        let events = perform(
            &mut game,
            "radiance",
            &[(Metal, 1), (Metal, 2), (Fire, 1), (Water, 1)],
        );
        assert_eq!(
            events
                .iter()
                .any(|e| matches!(e, GameEvent::HandInspected { .. })),
            !guarded
        );
        for kind in ["CannotAct", "CannotDraw"] {
            assert_eq!(status(&game, p2(), kind), !guarded);
            if !guarded {
                let effect = game.statuses.iter().find(|s| s.kind == kind).unwrap();
                assert!(matches!(
                    effect.duration,
                    StatusDuration::UntilTurnEndNumber { turn_number: 2, .. }
                ));
            }
        }
    }
}

fn fan_state(version: RuleVersion, profession: &str) -> GameState {
    let mut game = state(profession);
    game.rule_version = version;
    if version != RuleVersion::Test {
        game.enabled_rule_modules
            .retain(|m| m.as_str() != SUPER_DUAL_SCHOOLS_MODULE_ID);
        game.enabled_rule_modules
            .push(RuleModuleId::new(JIANGHU_MODULE_ID));
    }
    game
}

#[test]
fn sacred_art_three_physical_cards_count_as_four_in_every_version() {
    for version in [RuleVersion::V5_16, RuleVersion::V5_17, RuleVersion::Test] {
        let mut game = fan_state(version, "jianghu:ink-seeker");
        // 聖術以一張木４充當兩張木，三張實體牌施展四張的氣壁。
        game.current_turn_index = 1;
        set_profession(&mut game, "p2", "saint");
        let selected = cards(&game, &[(Wood, 4), (Metal, 1), (Fire, 2)]);
        set_hand(&mut game, "p2", selected.clone());
        apply(
            &mut game,
            Command::PerformFormation {
                player: p2(),
                formation_id: "barrier".into(),
                declared_targets: vec![TargetDecl::CardMultiplicity {
                    card: selected[0],
                    slots: 2,
                }],
                cards: selected,
            },
        );
        assert_eq!(game.last_formation_by_player[&p2()].used_cards.len(), 3);
        game.turn_number += 1;
        game.current_turn_index = 0;
        game.phase = Phase::ActiveEffects;
        perform(&mut game, "jianghu:water-dotting-fan", &[(Earth, 1)]);
        for kind in ["CannotAct", "CannotDraw"] {
            assert!(status(&game, p2(), kind), "{version:?} {kind}");
        }
    }
}

#[test]
fn illusion_walk_ignores_counter_for_two_card_active_and_passive_spells_only() {
    for (formation, selected, counter, immune) in [
        (
            "wood-spirit-summoning",
            vec![(Wood, 2), (Wood, 3)],
            "magic-seal",
            true,
        ),
        (
            "defense",
            vec![(Wood, 2), (Wood, 3)],
            "holy-light-break",
            true,
        ),
        (
            "generating-formation",
            vec![(Wood, 2), (Fire, 3), (Earth, 2)],
            "magic-seal",
            false,
        ),
    ] {
        let mut game = state("dual:illusion-walker");
        game.enabled_rule_modules
            .push(RuleModuleId::new(SPIRIT_MODULE_ID));
        game.counter_effects.push(CounterEffect {
            owner: p2(),
            effect_id: counter.to_string(),
            established_on_turn: 0,
        });
        let events = perform(&mut game, formation, &selected);
        assert_eq!(events.iter().any(|e|matches!(e,GameEvent::CounterEffectResolved{outcome:PassiveFlipOutcome::NoEffect{grounds},..}
           if grounds.contains(&PassiveNoEffectGround::IgnoredByProfessionAbility))),immune,"{formation}");
        if formation == "wood-spirit-summoning" {
            assert_eq!(game.spirits.len(), 1);
        }
        if !immune {
            assert!(events.iter().any(|e| matches!(
                e,
                GameEvent::CounterEffectResolved {
                    outcome: PassiveFlipOutcome::Applied { .. },
                    ..
                }
            )));
        }
    }
}

#[test]
fn phantom_sword_follows_reflection_then_expires_at_turn_start() {
    let mut game = state("dual:illusion-walker");
    game.counter_effects.push(CounterEffect {
        owner: p2(),
        effect_id: "magic-shock".into(),
        established_on_turn: 0,
    });
    perform(&mut game, "dual:phantom-sword", &[(Earth, 2), (Earth, 2)]);
    assert_eq!((game.hp[0].hp, game.hp[1].hp), (190, 190));
    assert!(status(&game, p1(), "PhantomSword"));
    game.phase = Phase::TurnStart;
    game.turn_number += 2;
    for event in advance_automatic(&game).unwrap() {
        apply_event(&mut game, &event);
    }
    assert!(!status(&game, p1(), "PhantomSword"));
}

#[test]
fn sword_keeps_shield_damage_and_sacred_beast_bypass() {
    let mut game = state("dual:mage-mesmer");
    protect(&mut game, p2());
    game.shields
        .iter_mut()
        .find(|s| s.player == p2())
        .unwrap()
        .value = 30;
    perform(&mut game, "dual:vortex", &[(Metal, 1)]);
    assert_eq!(game.shield(&p2()), Some(20));
    let mut game = state("warrior");
    protect(&mut game, p2());
    perform(
        &mut game,
        "east-azure-dragon",
        &[(Wood, 1), (Wood, 2), (Wood, 3), (Wood, 4), (Wood, 5)],
    );
    assert_eq!(game.hp[1].hp, 119);
}

#[test]
fn sword_protects_team_exchange_but_not_attacks_against_a_teammate() {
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
    game.hp[0].hp = 90;
    protect(&mut game, p2());
    let mut swap = game.clone();
    perform(
        &mut swap,
        "five-elements-cycle",
        &[(Metal, 1), (Water, 3), (Wood, 3), (Fire, 4), (Earth, 5)],
    );
    assert_eq!((swap.hp[0].hp, swap.hp[1].hp), (90, 250));
    // p1 攻擊上家 p4，受保護的是同隊的 p2。
    perform(&mut game, "metal-strike", &[(Metal, 1)]);
    assert_eq!(game.hp[1].hp, 245);
}

#[test]
fn confluence_rotation_keeps_unrelated_void_spells_and_rejects_legacy_commands() {
    let mut game = state("first-wanderer");
    let names = OfficialRules::new().formation_names(&setup()).unwrap();
    for id in [
        "void-reversion",
        "void-star-breaking",
        "void-meridian-severing",
        "jianghu:water-dotting-fan",
        "dual:skyfall",
    ] {
        assert!(names.contains_key(id), "{id}");
    }
    for id in [
        "confluence:void-barrier",
        "confluence:void-return-to-nothing",
        "jianghu:poison-dart",
    ] {
        assert!(!names.contains_key(id), "{id}");
    }
    let selected = deal(&mut game, &[(Wood, 3), (Wood, 3)]);
    for id in [
        "confluence:void-seeker",
        "confluence:void-destroyer",
        "jianghu:lone-wanderer",
        "dual:war-seeker",
    ] {
        assert!(
            handle_command(
                &game,
                Command::ChangeProfession {
                    player: p1(),
                    profession: ProfessionId::new(id),
                    cards: selected.clone()
                }
            )
            .is_err()
        );
    }
}

#[test]
fn web_test_catalog_lists_both_parents_and_only_the_revised_fans() {
    let request = serde_json::json!({
        "action":{"type":"start"},
        "viewer":"alice",
        "setup":{
            "ruleVersion":"測試",
            "players":[{"id":"alice","team":"a"},{"id":"bob","team":"b"}],
            "turnOrder":["alice","bob"],
            "enabledRuleModules":["star","hero-schools","five-directions-legend","super-dual-schools","confluence-generation"]
        }
    });
    let response = fewfc::web_api::handle_request_json(&request.to_string()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&response).unwrap();
    assert_eq!(json["state"]["ruleVersion"], "測試");
    let catalog = json["state"]["professionCatalog"].as_array().unwrap();
    let entry = |name: &str| catalog.iter().find(|p| p["name"] == name).unwrap();
    assert_eq!(entry("戰法師")["parentName"], "戰士、法師");
    assert_eq!(entry("書仙")["parentName"], "尋墨客");
    assert_eq!(entry("書仙")["formations"].as_array().unwrap().len(), 3);
    let book = entry("書仙").to_string();
    for ability in ["青雲步", "浩然正氣", "流星點水"] {
        assert!(book.contains(ability));
    }
    assert!(!book.contains("流星步"));
    assert!(
        !catalog
            .iter()
            .any(|p| p["id"] == "confluence:void-seeker" || p["id"] == "jianghu:poisoner")
    );
}

#[test]
fn test_defaults_and_theme_dependencies_are_versioned() {
    let rules = OfficialRules::new();
    let modules = rules
        .resolve_version_modules(RuleVersion::Test, None)
        .unwrap();
    for id in [
        SUPER_DUAL_SCHOOLS_MODULE_ID,
        CONFLUENCE_GENERATION_MODULE_ID,
        TOTEM_FORMATION_MODULE_ID,
    ] {
        assert!(modules.contains(&RuleModuleId::new(id)));
    }
    for id in [JIANGHU_MODULE_ID, ECHO_MODULE_ID, TRIBULATION_MODULE_ID] {
        let mut selected = modules.clone();
        selected.push(RuleModuleId::new(id));
        assert!(
            rules
                .resolve_version_modules(RuleVersion::Test, Some(selected))
                .is_err()
        );
    }
    for old in [RuleVersion::V5_16, RuleVersion::V5_17] {
        let mut selected = rules.resolve_version_modules(old, None).unwrap();
        selected.push(RuleModuleId::new(SUPER_DUAL_SCHOOLS_MODULE_ID));
        assert!(rules.resolve_version_modules(old, Some(selected)).is_err());
    }
    assert!(
        rules
            .resolve_version_modules(
                RuleVersion::Test,
                Some(vec![RuleModuleId::new(SUPER_DUAL_SCHOOLS_MODULE_ID)])
            )
            .is_err()
    );
}

#[test]
fn variable_length_tribulation_attacks_do_not_trigger_water_dotting_fan() {
    for formation_id in [
        "tribulation:thunder-fire",
        "tribulation:gale-rain",
        "tribulation:mudslide-torrent",
        "tribulation:earth-rending",
        "tribulation:rusted-forest",
    ] {
        let mut game = fan_state(RuleVersion::V5_16, "jianghu:ink-seeker");
        game.enabled_rule_modules
            .push(RuleModuleId::new(TRIBULATION_MODULE_ID));
        game.turn_number = 2;
        game.last_formation_by_player.insert(
            p2(),
            LastFormationUse {
                formation_id: formation_id.into(),
                resolved_effect_id: formation_id.into(),
                used_cards: game.deck[10..15].to_vec(),
                resolved_turn: 1,
            },
        );
        perform(&mut game, "jianghu:water-dotting-fan", &[(Wood, 1)]);
        assert_eq!(game.hp[1].hp, 195);
        for kind in ["CannotAct", "CannotDraw"] {
            assert!(!status(&game, p2(), kind), "{formation_id} {kind}");
        }
    }
}

#[test]
fn legacy_meteor_step_lowers_the_threshold_but_counts_the_original_pattern() {
    for version in [RuleVersion::V5_16, RuleVersion::V5_17] {
        for (id, used, meteor, expected) in [
            ("generating-formation", 2, false, false),
            ("generating-formation", 2, true, true),
            ("instant-shadow-death", 5, true, false),
            ("metamorphosis", 2, true, false),
        ] {
            let mut game = fan_state(version, "jianghu:book-immortal");
            game.turn_number = 2;
            game.last_formation_by_player.insert(
                p2(),
                LastFormationUse {
                    formation_id: id.into(),
                    resolved_effect_id: if id == "metamorphosis" {
                        "radiance"
                    } else {
                        id
                    }
                    .into(),
                    used_cards: game.deck[10..10 + used].to_vec(),
                    resolved_turn: 1,
                },
            );
            let hand = deal(&mut game, &[(Fire, 3), (Wood, 1)]);
            if meteor {
                apply(&mut game, activate("jianghu:meteor-step", vec![hand[0]]));
            }
            apply(
                &mut game,
                Command::PerformFormation {
                    player: p1(),
                    formation_id: "jianghu:water-dotting-fan".into(),
                    declared_targets: vec![],
                    cards: vec![hand[1]],
                },
            );
            for kind in ["CannotAct", "CannotDraw"] {
                assert_eq!(
                    status(&game, p2(), kind),
                    expected,
                    "{version:?} {id} 流星步={meteor} {kind}"
                );
            }
        }
    }
}

#[path = "test_version_computer.rs"]
mod computer;
