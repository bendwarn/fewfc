use crate::application::{GameRecord, RecordedDecision, RecordedDecisionSource, replay_frame};
use crate::domain::targeting::{RulePlayerTarget, TurnOrderTargets};
use crate::domain::{
    CardDefId, CardInstanceId, CardOrigin, CardZone, ChoiceAnswer, ChoiceId, Command, Element,
    GameError, GameEvent, GamePreparationStage, GameSetup, GameState, GameStatus, PassActionReason,
    PendingChoiceKind, PendingRandomness, Phase, Player, PlayerDeckList, PlayerId, ProfessionId,
    RuleModuleId, SecretStrategy, SecretStrategyDecision, SpiritKind, SpiritSkill, StatusDuration,
    StatusOwner, TargetDecl, TeamHp, TeamId, TrustedRandomnessAnswer, TurnDrawSkipReason,
};
use crate::public_view::{
    PublicCardInterpretation, PublicCardRefs, PublicGameEvent, PublicGameState,
    PublicPendingChoicePresentation, Viewer,
};
use crate::rules::{
    DeckCompositionCatalog, FormationCategory, OfficialRuleModuleSpec, OfficialRules,
    PlayableAction, PlayerFacingActionDetail,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// 競賽核心的伺服器專用 JSON 入口；一般玩家 API 不會自動取得此授權邊界。
pub fn handle_competition_request_json(input: &str) -> Result<String, String> {
    crate::competition_web_api::handle_request_json(input)
}

pub fn handle_request_json(input: &str) -> Result<String, String> {
    let request = decode_api_request(input)?;
    let response = handle(request).map_err(|error| serde_json::to_string(&error).unwrap())?;
    serde_json::to_string(&response).map_err(|error| error.to_string())
}

fn decode_api_request(input: &str) -> Result<ApiRequest, String> {
    let mut value: serde_json::Value =
        serde_json::from_str(input).map_err(|error| error.to_string())?;
    if value
        .get("record")
        .is_some_and(crate::infrastructure::has_legacy_passive_events)
    {
        let requested_setup = value
            .get("setup")
            .filter(|setup| !setup.is_null())
            .map(|setup| serde_json::from_value::<WebGameSetup>(setup.clone()))
            .transpose()
            .map_err(|error| error.to_string())?;
        let setup = setup_for_request(
            &OfficialRules::new(),
            requested_setup,
            value.get("firstPlayer").and_then(serde_json::Value::as_str),
        )
        .map_err(|error| {
            serde_json::to_string(&error).unwrap_or_else(|_| "invalid legacy setup".to_string())
        })?;
        crate::infrastructure::migrate_passive_events(
            &setup,
            value.get_mut("record").expect("record checked above"),
        )
        .map_err(|error| error.to_string())?;
    }
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn rules_catalog_json() -> Result<String, String> {
    let rules = OfficialRules::new();
    serde_json::to_string(&WebRulesCatalog {
        version: 1,
        rule_modules: rules.rule_module_catalog(),
        deck_composition: rules.deck_composition_catalog(),
    })
    .map_err(|error| error.to_string())
}

pub fn resolve_personal_deck_json(input: &str) -> Result<String, String> {
    let request: WebPersonalDeckRequest =
        serde_json::from_str(input).map_err(|error| error.to_string())?;
    let candidate = request.candidate.map(|candidate| PlayerDeckList {
        player: PlayerId::new(&request.player),
        name: candidate.name,
        cards: candidate.cards.into_iter().map(CardDefId::new).collect(),
    });
    let resolved =
        OfficialRules::new().resolve_personal_deck(PlayerId::new(request.player), candidate);

    serde_json::to_string(&resolved).map_err(|error| error.to_string())
}

pub fn resolve_rule_modules_json(input: &str) -> Result<String, String> {
    let request: WebRuleModulesRequest =
        serde_json::from_str(input).map_err(|error| error.to_string())?;
    let candidate = request.candidate.map(|modules| {
        modules
            .into_iter()
            .map(RuleModuleId::new)
            .collect::<Vec<_>>()
    });
    let modules = OfficialRules::new()
        .resolve_version_modules(request.rule_version, candidate)
        .map_err(|error| format!("{error:?}"))?;
    serde_json::to_string(&WebResolvedRuleModules { modules }).map_err(|error| error.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WebRuleModulesRequest {
    #[serde(default = "latest_rule_version")]
    rule_version: crate::domain::RuleVersion,
    candidate: Option<Vec<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebResolvedRuleModules {
    modules: Vec<RuleModuleId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WebPersonalDeckRequest {
    player: String,
    candidate: Option<WebPersonalDeckCandidate>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WebPersonalDeckCandidate {
    name: String,
    cards: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebRulesCatalog {
    version: u32,
    rule_modules: Vec<OfficialRuleModuleSpec>,
    deck_composition: DeckCompositionCatalog,
}

#[derive(Clone)]
struct WebCardFact {
    element: Element,
    level: u32,
    secret_strategies: Vec<WebSecretStrategyCardOption>,
}

fn card_facts_for_setup(setup: &GameSetup) -> HashMap<CardInstanceId, WebCardFact> {
    let definitions = setup
        .card_defs
        .iter()
        .map(|definition| (definition.id.clone(), definition))
        .collect::<HashMap<_, _>>();

    setup
        .card_instances
        .iter()
        .filter_map(|instance| {
            definitions.get(&instance.definition).map(|definition| {
                (
                    instance.instance,
                    WebCardFact {
                        element: definition.element,
                        level: definition.level.value(),
                        secret_strategies: crate::rules::pouch::strategy_options_for_card(
                            definition.element,
                            definition.level.value(),
                        )
                        .into_iter()
                        .map(WebSecretStrategyCardOption::from)
                        .collect(),
                    },
                )
            })
        })
        .collect()
}

fn handle(request: ApiRequest) -> Result<ApiResult, ApiError> {
    let rules = OfficialRules::new();
    let setup = setup_for_request(&rules, request.setup, request.first_player.as_deref())?;
    let card_labels = rules.card_labels(&setup).map_err(ApiError::Game)?;
    let card_facts = card_facts_for_setup(&setup);
    let formation_names = rules.formation_names(&setup).map_err(ApiError::Game)?;
    let viewer = viewer_from_request(request.viewer.as_deref());
    let deck_seed = request.deck_seed.clone();
    if let ApiAction::ReplayFrame { step, perspective } = &request.action {
        let recorded_decisions = request.record.unwrap_or_default();
        let frame = replay_frame(&setup, &recorded_decisions, *step).map_err(ApiError::Game)?;
        return replay_response_for(
            frame,
            &setup,
            &recorded_decisions,
            perspective.clone().map(PlayerId::new),
            Viewer::Replay,
            &card_labels,
            &card_facts,
            &formation_names,
        );
    }
    if let ApiAction::PublicReplayFrame { step, perspective } = &request.action {
        let recorded_decisions = request.record.unwrap_or_default();
        let frame = replay_frame(&setup, &recorded_decisions, *step).map_err(ApiError::Game)?;
        return replay_response_for(
            frame,
            &setup,
            &recorded_decisions,
            perspective.clone().map(PlayerId::new),
            Viewer::Observer,
            &card_labels,
            &card_facts,
            &formation_names,
        );
    }
    let mut record = record_from_request(&rules, &setup, request.record, deck_seed.as_deref())?;

    match request.action {
        ApiAction::ReplayFrame { .. } | ApiAction::PublicReplayFrame { .. } => {
            unreachable!("replay frames return before record loading")
        }
        ApiAction::ComputerDecision { player } => {
            let player = PlayerId::new(player);
            if viewer != Viewer::Player(player.clone()) {
                return Err(ApiError::Message("電腦決策需要自己的玩家視角".into()));
            }
            let command =
                crate::application::computer_player::choose_record_command(&record, &player)
                    .map_err(ApiError::Message)?;
            return Ok(ApiResult::ComputerDecision {
                action: computer_action(command)?,
            });
        }
        ApiAction::Start => {
            record = GameRecord::start(
                setup.clone(),
                deck_order_for_start(&rules, &setup, deck_seed.as_deref())?,
            )
            .map_err(ApiError::Game)?;
            advance_to_interactive_decision(&mut record)?;
        }
        ApiAction::StartDevelopmentScenario { player, scenario } => {
            let player = PlayerId::new(player);
            record = GameRecord::start(
                setup.clone(),
                development_scenario_deck_order(&rules, &setup, &player, &scenario)?,
            )
            .map_err(ApiError::Game)?;
            if scenario == "pouch-chain-sheep" {
                complete_pouch_chain_development_preparation(&mut record, &player)?;
            } else {
                advance_to_interactive_decision(&mut record)?;
            }
        }
        ApiAction::StartDevelopmentWithHands { hands } => {
            record = GameRecord::start(
                setup.clone(),
                development_hands_deck_order(&rules, &setup, &hands)?,
            )
            .map_err(ApiError::Game)?;
            advance_to_interactive_decision(&mut record)?;
        }
        ApiAction::ChooseInitialPouch { player, card } => {
            let _ = record
                .handle(Command::ChooseInitialPouch {
                    player: PlayerId::new(player),
                    card,
                })
                .map_err(ApiError::Game)?;
        }
        ApiAction::TriggerSecretStrategy { player, decision } => {
            let _ = record
                .handle(Command::TriggerSecretStrategy {
                    player: PlayerId::new(player),
                    decision,
                })
                .map_err(ApiError::Game)?;
            advance_after_command(&mut record)?;
        }
        ApiAction::Refresh => {}
        ApiAction::ExpireRoomTime { players } => record
            .expire_room_time(players.into_iter().map(PlayerId::new).collect())
            .map_err(ApiError::Game)?,
        ApiAction::AdvanceAutomatic => {
            advance_to_interactive_decision(&mut record)?;
        }
        ApiAction::PassAction { reason } => {
            let current_player = record
                .state()
                .current_player()
                .cloned()
                .ok_or_else(|| ApiError::Message("action pass is not legal".to_string()))?;
            let _ = record
                .handle(Command::PassAction {
                    player: current_player,
                    reason,
                })
                .map_err(ApiError::Game)?;
            advance_after_command(&mut record)?;
        }
        ApiAction::PlayableActions { player, cards } => {
            let player = PlayerId::new(player);
            // 行動詳細資料可能提及查詢玩家的卡牌實例與合法限制。它們是只有
            // 擁有者可見的快照，絕不是觀察者或其他玩家的公開投影。
            let candidates = if matches!(&viewer, Viewer::Player(viewer_player) if viewer_player == &player)
            {
                record
                    .playable_actions(&player, &cards)
                    .map_err(ApiError::Game)?
            } else {
                Vec::new()
            };
            return response_for(
                &record,
                viewer,
                &card_labels,
                &card_facts,
                &formation_names,
                Some(candidates.into_iter().map(web_playable_action).collect()),
            )
            .map(|response| ApiResult::Ready { response });
        }
        ApiAction::DevelopmentScenarioAction { player, scenario } => {
            let player = PlayerId::new(player);
            let candidate = development_scenario_action(&record, &player, &scenario)?;
            let playable_actions = candidate.into_iter().map(web_playable_action).collect();
            return response_for(
                &record,
                viewer,
                &card_labels,
                &card_facts,
                &formation_names,
                Some(playable_actions),
            )
            .map(|response| ApiResult::Ready { response });
        }
        ApiAction::PrepareDevelopmentScenario { player, scenario } => {
            prepare_development_scenario(&mut record, &PlayerId::new(player), &scenario)?;
        }
        ApiAction::TrustedRandomHandCandidates {
            player,
            candidate_action,
        } => {
            let Some(selection_count) = trusted_random_hand_selection_count(&candidate_action)
            else {
                return response_for(
                    &record,
                    viewer,
                    &card_labels,
                    &card_facts,
                    &formation_names,
                    None,
                )
                .map(|response| ApiResult::Ready { response });
            };
            let player = PlayerId::new(player);
            if record.state().current_player() != Some(&player) {
                return Err(ApiError::Game(GameError::Validation(
                    crate::domain::ValidationError::WrongPlayer {
                        expected: record
                            .state()
                            .current_player()
                            .cloned()
                            .unwrap_or_else(|| player.clone()),
                        actual: player,
                    },
                )));
            }
            let target = TurnOrderTargets::new(record.state())
                .player_target(&player, RulePlayerTarget::NextPlayer)
                .map_err(ApiError::Game)?;
            let candidates = record
                .state()
                .hand(&target)
                .ok_or_else(|| {
                    ApiError::Game(GameError::Validation(
                        crate::domain::ValidationError::UnknownPlayer(target.clone()),
                    ))
                })?
                .to_vec();
            let mut response = response_for(
                &record,
                viewer,
                &card_labels,
                &card_facts,
                &formation_names,
                None,
            )?;
            response.trusted_random_candidates = Some(candidates);
            response.trusted_random_candidate_count = Some(selection_count);
            return Ok(ApiResult::Ready { response });
        }
        ApiAction::PerformFormation {
            player,
            formation_id,
            cards,
            star_substitution_card,
            match_option_role,
            match_option_card,
            match_option_slots,
            trusted_random_cards,
        } => {
            let mut declared_targets = star_substitution_card
                .map(TargetDecl::Card)
                .into_iter()
                .collect::<Vec<_>>();
            if let (Some(role), Some(card)) = (match_option_role, match_option_card) {
                if role == "card-multiplicity" {
                    declared_targets.push(TargetDecl::CardMultiplicity {
                        card,
                        slots: match_option_slots.unwrap_or(2),
                    });
                } else {
                    declared_targets.push(TargetDecl::FormationRole { role, card });
                }
            }
            let command = if let Some(random_cards) = trusted_random_cards {
                Command::PerformFormationWithTrustedRandomness {
                    player: PlayerId::new(player),
                    formation_id,
                    cards,
                    declared_targets,
                    random_cards,
                }
            } else {
                Command::PerformFormation {
                    player: PlayerId::new(player),
                    formation_id,
                    cards,
                    declared_targets,
                }
            };
            let _ = record.handle(command).map_err(ApiError::Game)?;
            advance_after_command(&mut record)?;
        }
        ApiAction::ChangeProfession {
            player,
            profession_id,
            cards,
        } => {
            let _ = record
                .handle(Command::ChangeProfession {
                    player: PlayerId::new(player),
                    profession: ProfessionId::new(profession_id),
                    cards,
                })
                .map_err(ApiError::Game)?;
            advance_after_command(&mut record)?;
        }
        ApiAction::ActivateProfessionAbility {
            player,
            ability_id,
            cards,
            target_card,
            declared_element,
            declared_level,
        } => {
            let _ = record
                .handle(Command::ActivateProfessionAbility {
                    player: PlayerId::new(player),
                    ability_id,
                    cards,
                    target_card,
                    declared_element,
                    declared_level,
                })
                .map_err(ApiError::Game)?;
            advance_after_command(&mut record)?;
        }
        ApiAction::UseSpiritSkill {
            player,
            skill,
            selected_card,
            declared_level,
            trusted_random_cards,
        } => {
            let command = if let Some(random_cards) = trusted_random_cards {
                Command::UseSpiritSkillWithTrustedRandomness {
                    player: PlayerId::new(player),
                    skill,
                    selected_card,
                    declared_level,
                    random_cards,
                }
            } else {
                Command::UseSpiritSkill {
                    player: PlayerId::new(player),
                    skill,
                    selected_card,
                    declared_level,
                }
            };
            let _ = record.handle(command).map_err(ApiError::Game)?;
            advance_after_command(&mut record)?;
        }
        ApiAction::AnswerChoice {
            player,
            choice_id,
            answer,
        } => {
            let _ = record
                .handle(Command::AnswerChoice {
                    player: PlayerId::new(player),
                    choice_id,
                    answer,
                })
                .map_err(ApiError::Game)?;
            advance_after_command(&mut record)?;
        }
        ApiAction::ResolveRandomness {
            request_id,
            shuffled_order,
        } => {
            let _ = record
                .resolve_randomness(TrustedRandomnessAnswer {
                    request_id,
                    shuffled_order,
                })
                .map_err(ApiError::Game)?;
            advance_after_command(&mut record)?;
        }
        ApiAction::RetrievePreviousTurnDiscard { player } => {
            let _ = record
                .handle(Command::RetrievePreviousTurnDiscard {
                    player: PlayerId::new(player),
                })
                .map_err(ApiError::Game)?;
            advance_after_command(&mut record)?;
        }
    }

    if let Some(request) = record.state().pending_randomness.clone() {
        return Ok(ApiResult::NeedsRandomness {
            record: record.recorded_decisions(),
            request,
        });
    }

    response_for(
        &record,
        viewer,
        &card_labels,
        &card_facts,
        &formation_names,
        None,
    )
    .map(|response| ApiResult::Ready { response })
}

fn advance_after_command(record: &mut GameRecord) -> Result<(), ApiError> {
    advance_to_interactive_decision(record)?;
    Ok(())
}

fn advance_to_interactive_decision(record: &mut GameRecord) -> Result<(), ApiError> {
    let _ = record.advance_until_decision().map_err(ApiError::Game)?;
    Ok(())
}

fn record_from_request(
    rules: &OfficialRules,
    setup: &GameSetup,
    record: Option<Vec<RecordedDecision>>,
    deck_seed: Option<&str>,
) -> Result<GameRecord, ApiError> {
    match record {
        Some(recorded_decisions) if !recorded_decisions.is_empty() => {
            GameRecord::from_recorded_decisions(setup.clone(), recorded_decisions)
                .map_err(|error| ApiError::Message(format!("{error:?}")))
        }
        _ => GameRecord::start(
            setup.clone(),
            deck_order_for_start(rules, setup, deck_seed)?,
        )
        .map_err(ApiError::Game),
    }
}

fn response_for(
    record: &GameRecord,
    viewer: Viewer,
    card_labels: &HashMap<CardInstanceId, String>,
    card_facts: &HashMap<CardInstanceId, WebCardFact>,
    formation_names: &HashMap<String, String>,
    playable_actions: Option<Vec<WebPlayableAction>>,
) -> Result<ApiResponse, ApiError> {
    let vocabulary = PlayerVocabulary::for_version(
        &record.state().enabled_rule_modules,
        record.state().rule_version,
    );
    let viewer_player = match &viewer {
        Viewer::Player(player) => Some(player.clone()),
        Viewer::Observer | Viewer::Replay => None,
    };
    let playable_actions = match playable_actions {
        Some(actions) => actions,
        None if viewer_player.as_ref().is_some_and(|player| {
            !matches!(
                record.state().status,
                crate::domain::GameStatus::Finished { .. }
            ) && record.state().current_player() == Some(player)
                && record.state().phase == Phase::ActiveEffects
                && record.state().pending_choice.is_none()
                && record.state().pending_randomness.is_none()
        }) =>
        {
            record
                .playable_actions(viewer_player.as_ref().expect("guarded Player viewer"), &[])
                .map_err(ApiError::Game)?
                .into_iter()
                .map(web_playable_action)
                .collect()
        }
        None => Vec::new(),
    };
    let chain_strategy_options = viewer_player
        .as_ref()
        .map(|player| OfficialRules::new().pending_chain_strategy_options(record.state(), player))
        .unwrap_or_default();
    let mut state = WebPublicGameState::from_public(
        record.public_view(viewer.clone()).map_err(ApiError::Game)?,
        card_labels,
        card_facts,
        formation_names,
    );
    state.set_chain_strategy_options(chain_strategy_options);
    state.set_exposed_hand_card_ids(record.state(), record.events());
    state.set_terminal_resolution(terminal_resolution_for(
        &record.recorded_decisions(),
        viewer.clone(),
        card_labels,
        card_facts,
        formation_names,
    ));
    Ok(ApiResponse {
        record: record.recorded_decisions(),
        state,
        battle_record: battle_record_for(
            public_decision_feed(&record.recorded_decisions(), viewer.clone()),
            record.state(),
            viewer_player.clone(),
            card_labels,
            formation_names,
            &vocabulary,
        ),
        playable_actions,
        interaction: WebInteraction {
            can_choose_initial_pouch: viewer_player.as_ref().is_some_and(|player| {
                matches!(
                    &record.state().status,
                    crate::domain::GameStatus::Preparing {
                        stage: crate::domain::GamePreparationStage::InitialPouchSelection,
                    } if record.state().pouch_for(player).is_none()
                )
            }),
        },
        trusted_random_candidates: None,
        trusted_random_candidate_count: None,
    })
}

fn replay_response_for(
    frame: crate::application::ReplayFrame,
    setup: &GameSetup,
    recorded_decisions: &[RecordedDecision],
    perspective: Option<PlayerId>,
    viewer: Viewer,
    card_labels: &HashMap<CardInstanceId, String>,
    card_facts: &HashMap<CardInstanceId, WebCardFact>,
    formation_names: &HashMap<String, String>,
) -> Result<ApiResult, ApiError> {
    let vocabulary =
        PlayerVocabulary::for_version(&frame.state.enabled_rule_modules, frame.state.rule_version);
    let recorded_prefix = recorded_decision_prefix(recorded_decisions, frame.events.len());
    let mut state = WebPublicGameState::from_public(
        crate::public_view::state_for(&frame.state, viewer.clone()),
        card_labels,
        card_facts,
        formation_names,
    );
    state.set_exposed_hand_card_ids(&frame.state, &frame.events);
    state.set_terminal_resolution(terminal_resolution_for(
        &recorded_prefix,
        viewer.clone(),
        card_labels,
        card_facts,
        formation_names,
    ));
    Ok(ApiResult::ReplayFrame {
        current_step: frame.step,
        total_steps: frame.total_steps,
        state,
        battle_record: battle_record_for(
            public_decision_feed(&recorded_prefix, viewer.clone()),
            &frame.state,
            if matches!(viewer, Viewer::Replay) {
                perspective.or_else(|| setup.turn_order.first().cloned())
            } else {
                None
            },
            card_labels,
            formation_names,
            &vocabulary,
        ),
        interaction: WebInteraction::disabled(),
    })
}

fn recorded_decision_prefix(
    recorded_decisions: &[RecordedDecision],
    event_count: usize,
) -> Vec<RecordedDecision> {
    let mut remaining = event_count;
    let mut prefix = Vec::new();
    for decision in recorded_decisions {
        if remaining == 0 {
            break;
        }
        let count = decision.events.len().min(remaining);
        prefix.push(RecordedDecision {
            source: decision.source.clone(),
            events: decision.events[..count].to_vec(),
        });
        remaining -= count;
    }
    prefix
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiRequest {
    action: ApiAction,
    viewer: Option<String>,
    record: Option<Vec<RecordedDecision>>,
    #[serde(default)]
    setup: Option<WebGameSetup>,
    #[serde(default)]
    first_player: Option<String>,
    #[serde(default)]
    deck_seed: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WebGameSetup {
    #[serde(default)]
    rule_version: crate::domain::RuleVersion,
    players: Vec<WebSetupPlayer>,
    turn_order: Vec<String>,
    #[serde(default)]
    enabled_rule_modules: Vec<String>,
    #[serde(default)]
    deck_lists: Vec<WebSetupDeckList>,
    #[serde(default)]
    initial_hp: Vec<WebSetupTeamHp>,
}

#[derive(Serialize, Deserialize)]
struct WebSetupPlayer {
    id: String,
    team: String,
}

#[derive(Serialize, Deserialize)]
struct WebSetupTeamHp {
    team: String,
    hp: i32,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WebSetupDeckList {
    player: String,
    name: String,
    cards: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[serde(deny_unknown_fields)]
enum ApiAction {
    ComputerDecision {
        player: String,
    },
    ReplayFrame {
        step: usize,
        #[serde(default)]
        perspective: Option<String>,
    },
    PublicReplayFrame {
        step: usize,
        #[serde(default)]
        perspective: Option<String>,
    },
    Start,
    StartDevelopmentScenario {
        player: String,
        scenario: String,
    },
    StartDevelopmentWithHands {
        hands: Vec<Vec<String>>,
    },
    Refresh,
    ExpireRoomTime {
        players: Vec<String>,
    },
    AdvanceAutomatic,
    ChooseInitialPouch {
        player: String,
        card: CardInstanceId,
    },
    TriggerSecretStrategy {
        player: String,
        decision: SecretStrategyDecision,
    },
    PassAction {
        reason: PassActionReason,
    },
    PlayableActions {
        player: String,
        cards: Vec<CardInstanceId>,
    },
    DevelopmentScenarioAction {
        player: String,
        scenario: String,
    },
    PrepareDevelopmentScenario {
        player: String,
        scenario: String,
    },
    TrustedRandomHandCandidates {
        player: String,
        candidate_action: Box<ApiAction>,
    },
    PerformFormation {
        player: String,
        formation_id: String,
        cards: Vec<CardInstanceId>,
        #[serde(default)]
        star_substitution_card: Option<CardInstanceId>,
        #[serde(default)]
        match_option_role: Option<String>,
        #[serde(default)]
        match_option_card: Option<CardInstanceId>,
        #[serde(default)]
        match_option_slots: Option<usize>,
        #[serde(default)]
        trusted_random_cards: Option<Vec<CardInstanceId>>,
    },
    ChangeProfession {
        player: String,
        profession_id: String,
        cards: Vec<CardInstanceId>,
    },
    ActivateProfessionAbility {
        player: String,
        ability_id: String,
        cards: Vec<CardInstanceId>,
        #[serde(default)]
        target_card: Option<CardInstanceId>,
        #[serde(default)]
        declared_element: Option<crate::domain::Element>,
        #[serde(default)]
        declared_level: Option<u32>,
    },
    UseSpiritSkill {
        player: String,
        skill: crate::domain::SpiritSkill,
        #[serde(default)]
        selected_card: Option<CardInstanceId>,
        #[serde(default)]
        declared_level: Option<u32>,
        #[serde(default)]
        trusted_random_cards: Option<Vec<CardInstanceId>>,
    },
    AnswerChoice {
        player: String,
        choice_id: ChoiceId,
        answer: ChoiceAnswer,
    },
    ResolveRandomness {
        request_id: String,
        shuffled_order: Vec<CardInstanceId>,
    },
    RetrievePreviousTurnDiscard {
        player: String,
    },
}

fn computer_action(command: Command) -> Result<ApiAction, ApiError> {
    let action = match command {
        Command::ChooseInitialPouch { player, card } => ApiAction::ChooseInitialPouch {
            player: player.as_str().into(),
            card,
        },
        Command::TriggerSecretStrategy { player, decision } => ApiAction::TriggerSecretStrategy {
            player: player.as_str().into(),
            decision,
        },
        Command::PassAction { reason, .. } => ApiAction::PassAction { reason },
        Command::PerformFormation {
            player,
            formation_id,
            cards,
            declared_targets,
        } => {
            let (
                mut star_substitution_card,
                mut match_option_role,
                mut match_option_card,
                mut match_option_slots,
            ) = (None, None, None, None);
            for target in declared_targets {
                match target {
                    TargetDecl::Card(card) if star_substitution_card.is_none() => {
                        star_substitution_card = Some(card);
                    }
                    TargetDecl::FormationRole { role, card } if match_option_role.is_none() => {
                        match_option_role = Some(role);
                        match_option_card = Some(card);
                    }
                    TargetDecl::CardMultiplicity { card, slots } if match_option_role.is_none() => {
                        match_option_role = Some("card-multiplicity".into());
                        match_option_card = Some(card);
                        match_option_slots = Some(slots);
                    }
                    _ => return Err(ApiError::Message("電腦陣法目標不符合線上命令協定".into())),
                }
            }
            ApiAction::PerformFormation {
                player: player.as_str().into(),
                formation_id,
                cards,
                star_substitution_card,
                match_option_role,
                match_option_card,
                match_option_slots,
                trusted_random_cards: None,
            }
        }
        Command::ChangeProfession {
            player,
            profession,
            cards,
        } => ApiAction::ChangeProfession {
            player: player.as_str().into(),
            profession_id: profession.as_str().into(),
            cards,
        },
        Command::ActivateProfessionAbility {
            player,
            ability_id,
            cards,
            target_card,
            declared_element,
            declared_level,
        } => ApiAction::ActivateProfessionAbility {
            player: player.as_str().into(),
            ability_id,
            cards,
            target_card,
            declared_element,
            declared_level,
        },
        Command::UseSpiritSkill {
            player,
            skill,
            selected_card,
            declared_level,
        } => ApiAction::UseSpiritSkill {
            player: player.as_str().into(),
            skill,
            selected_card,
            declared_level,
            trusted_random_cards: None,
        },
        Command::AnswerChoice {
            player,
            choice_id,
            answer,
        } => ApiAction::AnswerChoice {
            player: player.as_str().into(),
            choice_id,
            answer,
        },
        Command::RetrievePreviousTurnDiscard { player } => ApiAction::RetrievePreviousTurnDiscard {
            player: player.as_str().into(),
        },
        _ => return Err(ApiError::Message("電腦選擇不可夾帶可信隨機結果".into())),
    };
    Ok(action)
}

fn development_scenario_action(
    record: &GameRecord,
    player: &PlayerId,
    scenario: &str,
) -> Result<Option<PlayableAction>, ApiError> {
    let hand = record
        .state()
        .hand(player)
        .ok_or_else(|| ApiError::Message("development scenario player has no hand".to_string()))?;
    if matches!(
        scenario,
        "tribulation-earth-rending" | "tribulation-rusted-forest"
    ) {
        let (first_element, second_element, formation_id) = match scenario {
            "tribulation-earth-rending" => (
                Element::Earth,
                Element::Wood,
                crate::rules::tribulation::EARTH_RENDING,
            ),
            "tribulation-rusted-forest" => (
                Element::Wood,
                Element::Metal,
                crate::rules::tribulation::RUSTED_FOREST,
            ),
            _ => unreachable!(),
        };
        let cards = [4, 5]
            .into_iter()
            .flat_map(|size| card_combinations(hand, size))
            .find(|cards| {
                let facts = cards
                    .iter()
                    .filter_map(|card| {
                        Some(crate::rules::SubmittedCardFacts {
                            element: record.state().effective_card_facts(player, *card)?.element,
                            level: record.state().effective_card_facts(player, *card)?.level,
                        })
                    })
                    .collect::<Vec<_>>();
                facts.len() == cards.len()
                    && crate::rules::tribulation::matches_elements(
                        &facts,
                        first_element,
                        second_element,
                    )
            });
        let Some(cards) = cards else {
            return Ok(None);
        };
        return record
            .playable_actions(player, &cards)
            .map_err(ApiError::Game)
            .map(|actions| {
                actions.into_iter().find(|action| {
                    matches!(
                        action,
                        PlayableAction::PerformFormation(candidate)
                            if candidate.formation_id == formation_id
                    )
                })
            });
    }
    let candidate_sizes: &[usize] = match scenario {
        "hero-schools-transition" => &[1],
        "spirit-metal" | "spirit-fire" | "echo-pure-fire" | "echo-ringing-metal"
        | "echo-split-earth" => &[2],
        "pouch-chain-sheep" => &[3],
        _ => {
            return Err(ApiError::Message(
                "unknown development scenario".to_string(),
            ));
        }
    };
    for &size in candidate_sizes {
        for cards in card_combinations(hand, size) {
            let actions = record
                .playable_actions(player, &cards)
                .map_err(ApiError::Game)?;
            if let Some(action) = actions.into_iter().find(|action| match (scenario, action) {
                ("hero-schools-transition", PlayableAction::ChangeProfession(candidate)) => {
                    candidate.profession_id.as_str() == "mesmer"
                }
                ("spirit-metal", PlayableAction::PerformFormation(candidate)) => {
                    candidate.formation_id == "metal-spirit-summoning"
                }
                ("spirit-fire", PlayableAction::PerformFormation(candidate)) => {
                    candidate.formation_id == "fire-spirit-summoning"
                }
                ("echo-pure-fire", PlayableAction::PerformFormation(candidate)) => {
                    candidate.formation_id == crate::rules::echo::PURE_FIRE
                }
                ("echo-ringing-metal", PlayableAction::PerformFormation(candidate)) => {
                    candidate.formation_id == crate::rules::echo::RINGING_METAL
                }
                ("echo-split-earth", PlayableAction::PerformFormation(candidate)) => {
                    candidate.formation_id == crate::rules::echo::SPLIT_EARTH
                }
                ("pouch-chain-sheep", PlayableAction::PerformFormation(candidate)) => {
                    candidate.formation_id == crate::rules::pouch::CHAIN_ID
                }
                _ => false,
            }) {
                return Ok(Some(action));
            }
        }
    }
    Ok(None)
}

fn prepare_development_scenario(
    record: &mut GameRecord,
    player: &PlayerId,
    scenario: &str,
) -> Result<(), ApiError> {
    let skill = match scenario {
        "spirit-metal" => SpiritSkill::FlyingBlade,
        "spirit-fire" => SpiritSkill::Splendor,
        _ => {
            return Err(ApiError::Message(
                "development scenario does not need preparation".to_string(),
            ));
        }
    };
    let desired_power = crate::rules::spirit::skill_cost(skill);

    for _ in 0..80 {
        if record.state().current_player() == Some(player)
            && record.state().phase == Phase::ActiveEffects
            && development_skill_is_playable(record, player, skill)?
        {
            return Ok(());
        }

        if let Some(choice) = record.state().pending_choice.clone() {
            let PendingChoiceKind::Card { cards, .. } = choice.kind else {
                return Err(ApiError::Message(
                    "development scenario cannot answer pending choice".to_string(),
                ));
            };
            if !matches!(
                record.state().pending_resolution,
                Some(crate::domain::PendingResolution::TurnDrawDiscard)
            ) {
                return Err(ApiError::Message(
                    "development scenario cannot answer pending choice".to_string(),
                ));
            }
            let discard = cards
                .iter()
                .min_by_key(|discard| {
                    let mut candidate = record.clone();
                    if candidate
                        .handle(Command::AnswerChoice {
                            player: choice.player.clone(),
                            choice_id: choice.choice_id,
                            answer: ChoiceAnswer::Cards {
                                cards: vec![**discard],
                            },
                        })
                        .is_err()
                    {
                        return u32::MAX;
                    }
                    candidate
                        .state()
                        .spirit_for(player)
                        .map_or(u32::MAX, |owned| owned.power.abs_diff(desired_power))
                })
                .copied()
                .ok_or_else(|| {
                    ApiError::Message(
                        "development scenario discard choice has no Cards".to_string(),
                    )
                })?;
            record
                .handle(Command::AnswerChoice {
                    player: choice.player,
                    choice_id: choice.choice_id,
                    answer: ChoiceAnswer::Cards {
                        cards: vec![discard],
                    },
                })
                .map_err(ApiError::Game)?;
            advance_after_command(record)?;
            continue;
        }

        if record.state().phase != Phase::ActiveEffects || record.state().current_player().is_none()
        {
            advance_to_interactive_decision(record)?;
            continue;
        }

        let current =
            record.state().current_player().cloned().ok_or_else(|| {
                ApiError::Message("development scenario has no player".to_string())
            })?;
        let hand = record
            .state()
            .hand(&current)
            .ok_or_else(|| {
                ApiError::Message("development scenario player has no hand".to_string())
            })?
            .to_vec();
        let formation = hand.iter().find_map(|card| {
            record
                .playable_actions(&current, &[*card])
                .ok()?
                .into_iter()
                .find_map(|action| match action {
                    PlayableAction::PerformFormation(candidate) => Some(candidate),
                    _ => None,
                })
        });
        let Some(formation) = formation else {
            return Err(ApiError::Message(
                "development scenario player has no one-Card Formation".to_string(),
            ));
        };
        record
            .handle(Command::PerformFormation {
                player: current,
                formation_id: formation.formation_id,
                cards: formation.cards,
                declared_targets: formation.declared_targets,
            })
            .map_err(ApiError::Game)?;
        advance_after_command(record)?;
    }

    Err(ApiError::Message(
        "development scenario could not reach the requested Spirit Skill".to_string(),
    ))
}

fn development_skill_is_playable(
    record: &GameRecord,
    player: &PlayerId,
    skill: SpiritSkill,
) -> Result<bool, ApiError> {
    let mut selections = vec![Vec::new()];
    selections.extend(
        record
            .state()
            .hand(player)
            .into_iter()
            .flatten()
            .map(|card| vec![*card]),
    );
    for cards in selections {
        if record
            .playable_actions(player, &cards)
            .map_err(ApiError::Game)?
            .into_iter()
            .any(|action| {
                matches!(action, PlayableAction::UseSpiritSkill(candidate) if candidate.skill == skill)
            })
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 僅調整正式共用牌庫的發牌順序；事件記錄仍由規則引擎正常產生。
fn development_hands_deck_order(
    rules: &OfficialRules,
    setup: &GameSetup,
    hands: &[Vec<String>],
) -> Result<Vec<CardInstanceId>, ApiError> {
    if setup.has_rule_module(crate::domain::PERSONAL_DECK_MODULE_ID)
        || setup.has_rule_module(crate::domain::POUCH_MODULE_ID)
        || hands.len() != setup.turn_order.len()
        || hands
            .iter()
            .enumerate()
            .any(|(index, hand)| hand.len() != if index == 0 { 4 } else { 5 })
    {
        return Err(ApiError::Message(
            "development hands require a shared deck and complete starting hands".to_string(),
        ));
    }
    let deck = rules.official_deck_order(setup).map_err(ApiError::Game)?;
    let mut remaining = deck;
    let mut ordered = Vec::new();
    for definition in hands.iter().flatten() {
        let position = remaining
            .iter()
            .position(|card| {
                setup.card_instances.iter().any(|instance| {
                    instance.instance == *card && instance.definition.as_str() == definition
                })
            })
            .ok_or_else(|| {
                ApiError::Message("development hand uses unavailable cards".to_string())
            })?;
        ordered.push(remaining.remove(position));
    }
    ordered.extend(remaining);
    Ok(ordered)
}

fn development_scenario_deck_order(
    rules: &OfficialRules,
    setup: &GameSetup,
    player: &PlayerId,
    scenario: &str,
) -> Result<Vec<CardInstanceId>, ApiError> {
    let deck_order = rules.official_deck_order(setup).map_err(ApiError::Game)?;
    let uses_personal_decks = setup.has_rule_module(crate::domain::PERSONAL_DECK_MODULE_ID);
    let pool = deck_order
        .iter()
        .copied()
        .filter(|card| {
            if !uses_personal_decks {
                return true;
            }
            setup
                .card_instances
                .iter()
                .find(|instance| instance.instance == *card)
                .is_some_and(
                    |instance| matches!(&instance.origin, CardOrigin::Player(owner) if owner == player),
                )
        })
        .filter(|card| {
            let element = setup.card_instances.iter().find_map(|instance| {
                (instance.instance == *card).then(|| {
                    setup
                        .card_defs
                        .iter()
                        .find(|definition| definition.id == instance.definition)
                        .map(|definition| definition.element)
                })?
            });
            match (scenario, element) {
                ("hero-schools-transition", Some(Element::Water)) => true,
                ("spirit-metal", Some(element)) => {
                    element == crate::rules::spirit::element(SpiritKind::Metal)
                }
                ("spirit-fire", Some(element)) => {
                    element == crate::rules::spirit::element(SpiritKind::Fire)
                }
                ("echo-pure-fire", Some(Element::Fire | Element::Water)) => true,
                ("echo-ringing-metal", Some(Element::Metal)) => true,
                ("echo-split-earth", Some(Element::Earth)) => true,
                ("tribulation-earth-rending", Some(Element::Earth | Element::Wood)) => true,
                ("tribulation-rusted-forest", Some(Element::Wood | Element::Metal)) => true,
                ("pouch-chain-sheep", Some(_)) => true,
                _ => false,
            }
        })
        .collect::<Vec<_>>();
    let candidate_sizes: &[usize] = match scenario {
        "hero-schools-transition" => &[1],
        "spirit-metal" | "spirit-fire" | "echo-pure-fire" | "echo-ringing-metal"
        | "echo-split-earth" => &[2],
        "tribulation-earth-rending" | "tribulation-rusted-forest" => &[4, 5],
        "pouch-chain-sheep" => &[3],
        _ => {
            return Err(ApiError::Message(
                "unknown development scenario".to_string(),
            ));
        }
    };
    let selected = candidate_sizes
        .iter()
        .flat_map(|size| card_combinations(&pool, *size))
        .find(|cards| {
            let facts = cards
                .iter()
                .filter_map(|card| {
                    let instance = setup
                        .card_instances
                        .iter()
                        .find(|instance| instance.instance == *card)?;
                    let definition = setup
                        .card_defs
                        .iter()
                        .find(|definition| definition.id == instance.definition)?;
                    Some(crate::rules::SubmittedCardFacts {
                        element: definition.element,
                        level: definition.level.into(),
                    })
                })
                .collect::<Vec<_>>();
            if facts.len() != cards.len() {
                return false;
            }
            match scenario {
                "hero-schools-transition" => crate::rules::hero::matches_initial_profession(
                    crate::rules::hero::MESMER_ID,
                    &facts,
                ),
                "spirit-metal" => facts
                    .iter()
                    .all(|card| card.element == crate::rules::spirit::element(SpiritKind::Metal)),
                "spirit-fire" => facts
                    .iter()
                    .all(|card| card.element == crate::rules::spirit::element(SpiritKind::Fire)),
                "echo-pure-fire" => crate::rules::echo::matches_pure_fire(&facts),
                "echo-ringing-metal" => {
                    facts.len() == 2 && facts.iter().all(|card| card.element == Element::Metal)
                }
                "echo-split-earth" => {
                    facts.len() == 2 && facts.iter().all(|card| card.element == Element::Earth)
                }
                "tribulation-earth-rending" => crate::rules::tribulation::matches_elements(
                    &facts,
                    Element::Earth,
                    Element::Wood,
                ),
                "tribulation-rusted-forest" => crate::rules::tribulation::matches_elements(
                    &facts,
                    Element::Wood,
                    Element::Metal,
                ),
                "pouch-chain-sheep" => crate::rules::pouch::matches_chain(&facts),
                _ => false,
            }
        })
        .ok_or_else(|| {
            ApiError::Message(format!(
                "development scenario has no deterministic starting hand: {scenario}"
            ))
        })?;

    if scenario == "pouch-chain-sheep" {
        let initial_pouch = deck_order
            .iter()
            .copied()
            .find(|card| {
                !selected.contains(card)
                    && setup.card_instances.iter().any(|instance| {
                        instance.instance == *card
                            && matches!(
                                &instance.origin,
                                CardOrigin::Player(owner) if owner == player
                            )
                    })
            })
            .ok_or_else(|| {
                ApiError::Message("Pouch scenario needs an initial Pouch Card".to_string())
            })?;
        let head = std::iter::once(initial_pouch)
            .chain(selected.iter().copied())
            .collect::<Vec<_>>();
        return Ok(head
            .iter()
            .copied()
            .chain(deck_order.into_iter().filter(|card| !head.contains(card)))
            .collect());
    }

    let mut remaining = deck_order
        .into_iter()
        .filter(|card| !selected.contains(card))
        .collect::<Vec<_>>();
    match scenario {
        "spirit-metal" => remaining.sort_by_key(|card| {
            setup_card_element(setup, *card)
                == Some(crate::rules::spirit::element(SpiritKind::Metal))
        }),
        "spirit-fire" => remaining.sort_by_key(|card| {
            setup_card_element(setup, *card)
                != Some(crate::rules::spirit::element(SpiritKind::Fire))
        }),
        _ => {}
    }

    Ok(selected.iter().copied().chain(remaining).collect())
}

fn complete_pouch_chain_development_preparation(
    record: &mut GameRecord,
    scenario_player: &PlayerId,
) -> Result<(), ApiError> {
    while matches!(
        &record.state().status,
        GameStatus::Preparing {
            stage: GamePreparationStage::InitialPouchSelection,
        }
    ) {
        let player = record
            .state()
            .turn_order
            .iter()
            .find(|player| record.state().pouch_for(player).is_none())
            .cloned()
            .expect("Initial Pouch Selection must have an outstanding Player");
        let card = record
            .state()
            .deck_for(&player)
            .and_then(|deck| deck.first().copied())
            .ok_or_else(|| {
                ApiError::Message("Pouch scenario has no initial Pouch Card".to_string())
            })?;
        record
            .handle(Command::ChooseInitialPouch { player, card })
            .map_err(ApiError::Game)?;
    }
    while let Some(request) = record.state().pending_randomness.clone() {
        let shuffled_order = match &request.operation {
            crate::domain::RandomnessOperation::DeckShuffle {
                deck: crate::domain::RandomnessDeck::Player(player),
            } if player == scenario_player => {
                let chain_cards = card_combinations(&request.current_order, 3)
                    .into_iter()
                    .find(|cards| {
                        let facts = cards
                            .iter()
                            .filter_map(|card| {
                                record.state().card_def(*card).map(|definition| {
                                    crate::rules::SubmittedCardFacts {
                                        element: definition.element,
                                        level: definition.level.into(),
                                    }
                                })
                            })
                            .collect::<Vec<_>>();
                        facts.len() == cards.len() && crate::rules::pouch::matches_chain(&facts)
                    })
                    .ok_or_else(|| {
                        ApiError::Message("Pouch scenario has no Chain Cards".to_string())
                    })?;
                let remaining = request
                    .current_order
                    .iter()
                    .copied()
                    .filter(|card| !chain_cards.contains(card))
                    .collect::<Vec<_>>();
                let trigger = remaining
                    .iter()
                    .copied()
                    .find(|card| {
                        record
                            .state()
                            .card_def(*card)
                            .is_some_and(|definition| definition.level.value() == 2)
                    })
                    .ok_or_else(|| {
                        ApiError::Message("Pouch scenario has no Sheep trigger Card".to_string())
                    })?;
                let filler = remaining
                    .iter()
                    .copied()
                    .find(|card| *card != trigger)
                    .expect("a Personal Deck has more than one non-Chain Card");
                chain_cards
                    .iter()
                    .copied()
                    .chain(std::iter::once(filler))
                    .chain(std::iter::once(trigger))
                    .chain(
                        remaining
                            .into_iter()
                            .filter(|card| *card != filler && *card != trigger),
                    )
                    .collect()
            }
            _ => request.current_order.clone(),
        };
        record
            .resolve_randomness(TrustedRandomnessAnswer {
                request_id: request.request_id,
                shuffled_order,
            })
            .map_err(ApiError::Game)?;
    }
    advance_to_interactive_decision(record)?;
    if let Some(choice) = record.state().pending_choice.clone() {
        let PendingChoiceKind::Card { cards, .. } = choice.kind else {
            return Err(ApiError::Message(
                "Pouch scenario has no Turn Draw discard".to_string(),
            ));
        };
        let discard = cards.first().copied().ok_or_else(|| {
            ApiError::Message("Pouch scenario has no Turn Draw discard".to_string())
        })?;
        record
            .handle(Command::AnswerChoice {
                player: choice.player,
                choice_id: choice.choice_id,
                answer: ChoiceAnswer::Cards {
                    cards: vec![discard],
                },
            })
            .map_err(ApiError::Game)?;
        advance_to_interactive_decision(record)?;
    }
    Ok(())
}

fn setup_card_element(setup: &GameSetup, card: CardInstanceId) -> Option<Element> {
    let instance = setup
        .card_instances
        .iter()
        .find(|instance| instance.instance == card)?;
    setup
        .card_defs
        .iter()
        .find(|definition| definition.id == instance.definition)
        .map(|definition| definition.element)
}

fn card_combinations(cards: &[CardInstanceId], size: usize) -> Vec<Vec<CardInstanceId>> {
    if size == 0 {
        return vec![Vec::new()];
    }
    cards
        .iter()
        .enumerate()
        .flat_map(|(index, card)| {
            card_combinations(&cards[index + 1..], size - 1)
                .into_iter()
                .map(move |rest| std::iter::once(*card).chain(rest).collect())
        })
        .collect()
}

fn web_playable_action(candidate: PlayableAction) -> WebPlayableAction {
    let command_role = candidate.command_role();
    match candidate {
        PlayableAction::PerformFormation(candidate) => WebPlayableAction::PerformFormation {
            command_role,
            id: candidate.formation_id.clone(),
            name: candidate.formation_name,
            category: WebFormationCategory::from(candidate.category),
            detail: candidate.detail.into_optional(),
            cards: candidate.cards,
            star_substitution: candidate
                .star_substitution
                .map(WebStarElementSubstitution::from),
            match_option: candidate
                .declared_targets
                .iter()
                .find_map(|target| match target {
                    TargetDecl::FormationRole { role, card } => Some(WebFormationMatchOption {
                        role: role.clone(),
                        card: *card,
                        slots: 1,
                        preview: candidate.preview.clone(),
                    }),
                    TargetDecl::CardMultiplicity { card, slots } => Some(WebFormationMatchOption {
                        role: "card-multiplicity".to_string(),
                        card: *card,
                        slots: *slots,
                        preview: candidate.preview.clone(),
                    }),
                    _ => None,
                }),
        },
        PlayableAction::ChangeProfession(candidate) => WebPlayableAction::ChangeProfession {
            command_role,
            id: candidate.profession_id.as_str().to_string(),
            name: candidate.profession_name,
            detail: candidate.detail.into_optional(),
            cards: candidate.cards,
        },
        PlayableAction::ActivateProfessionAbility(candidate) => {
            WebPlayableAction::ActivateProfessionAbility {
                command_role,
                id: candidate.ability_id,
                name: candidate.ability_name,
                detail: candidate.detail.into_optional(),
                cards: candidate.cards,
                target_card: candidate.target_card,
                declared_element: candidate
                    .declared_element
                    .map(|element| format!("{element:?}")),
                declared_level: candidate.declared_level,
                input_requirement: candidate.input_requirement,
            }
        }
        PlayableAction::UseSpiritSkill(candidate) => WebPlayableAction::UseSpiritSkill {
            command_role,
            id: format!("{:?}", candidate.skill),
            name: candidate.skill_name,
            detail: candidate.detail.into_optional(),
            cards: candidate.selected_card.into_iter().collect(),
            selected_card: candidate.selected_card,
            declared_level: candidate.declared_level,
        },
        PlayableAction::TriggerSecretStrategy(candidate) => {
            WebPlayableAction::TriggerSecretStrategy {
                command_role,
                option: candidate,
            }
        }
        PlayableAction::RetrievePreviousTurnDiscard(candidate) => {
            WebPlayableAction::RetrievePreviousTurnDiscard {
                command_role,
                detail: candidate.detail.into_optional(),
            }
        }
        PlayableAction::Pass { reason } => WebPlayableAction::Pass {
            command_role,
            detail: None,
            reason,
        },
    }
}

fn trusted_random_hand_selection_count(action: &ApiAction) -> Option<usize> {
    match action {
        ApiAction::PerformFormation { formation_id, .. } => {
            crate::rules::randomness::trusted_random_hand_count_for_formation(formation_id)
        }
        ApiAction::UseSpiritSkill { skill, .. } => {
            crate::rules::randomness::trusted_random_hand_count_for_spirit_skill(*skill)
        }
        _ => None,
    }
}

fn fixture_setup(rules: &OfficialRules, first_player: Option<&str>) -> Result<GameSetup, ApiError> {
    let (first, second) = if first_player == Some("bob") {
        ("bob", "alice")
    } else {
        ("alice", "bob")
    };
    let setup = GameSetup::two_player(PlayerId::new(first), PlayerId::new(second), 20);

    rules
        .configure_game(setup.players, setup.turn_order, Vec::new())
        .map_err(ApiError::Game)
}

fn setup_for_request(
    rules: &OfficialRules,
    requested: Option<WebGameSetup>,
    first_player: Option<&str>,
) -> Result<GameSetup, ApiError> {
    let Some(requested) = requested else {
        return fixture_setup(rules, first_player);
    };

    if requested.players.is_empty() {
        return Err(ApiError::Message(
            "game setup must contain players".to_string(),
        ));
    }

    let players = requested
        .players
        .into_iter()
        .map(|player| Player {
            id: PlayerId::new(player.id),
            team: TeamId::new(player.team),
        })
        .collect::<Vec<_>>();
    let turn_order = requested
        .turn_order
        .into_iter()
        .map(PlayerId::new)
        .collect::<Vec<_>>();
    let modules = requested
        .enabled_rule_modules
        .into_iter()
        .map(RuleModuleId::new)
        .collect();
    let deck_lists = requested
        .deck_lists
        .into_iter()
        .map(|deck| PlayerDeckList {
            player: PlayerId::new(deck.player),
            name: deck.name,
            cards: deck.cards.into_iter().map(CardDefId::new).collect(),
        })
        .collect();
    let mut setup = rules
        .configure_versioned_game_with_decks(
            requested.rule_version,
            players,
            turn_order,
            modules,
            deck_lists,
        )
        .map_err(ApiError::Game)?;
    rules.validate_setup(&setup).map_err(ApiError::Game)?;
    if !requested.initial_hp.is_empty() {
        setup.hp = requested
            .initial_hp
            .into_iter()
            .map(|team_hp| TeamHp {
                team: TeamId::new(team_hp.team),
                hp: team_hp.hp,
            })
            .collect();
        rules.validate_setup(&setup).map_err(ApiError::Game)?;
    }
    Ok(setup)
}

fn deck_order_for_start(
    rules: &OfficialRules,
    setup: &GameSetup,
    deck_seed: Option<&str>,
) -> Result<Vec<CardInstanceId>, ApiError> {
    let mut deck_order = rules.official_deck_order(setup).map_err(ApiError::Game)?;
    shuffle_deck(
        &mut deck_order,
        deck_seed.unwrap_or("fewfc-default-shuffle"),
    );
    Ok(deck_order)
}

fn shuffle_deck(deck_order: &mut [CardInstanceId], seed: &str) {
    if deck_order.len() < 2 {
        return;
    }

    let mut state = seed_to_u64(seed);

    for index in (1..deck_order.len()).rev() {
        state = next_shuffle_state(state);
        let swap_index = (state as usize) % (index + 1);
        deck_order.swap(index, swap_index);
    }
}

fn seed_to_u64(seed: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;

    for byte in seed.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }

    if hash == 0 { 0x9e3779b97f4a7c15 } else { hash }
}

fn next_shuffle_state(mut state: u64) -> u64 {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;

    if state == 0 {
        0x9e3779b97f4a7c15
    } else {
        state
    }
}

fn viewer_from_request(viewer: Option<&str>) -> Viewer {
    match viewer {
        Some(viewer) if viewer != "observer" => Viewer::Player(PlayerId::new(viewer)),
        _ => Viewer::Observer,
    }
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum ApiResult {
    ComputerDecision {
        action: ApiAction,
    },
    NeedsRandomness {
        record: Vec<RecordedDecision>,
        request: PendingRandomness,
    },
    Ready {
        #[serde(flatten)]
        response: ApiResponse,
    },
    ReplayFrame {
        current_step: usize,
        total_steps: usize,
        state: WebPublicGameState,
        battle_record: WebBattleRecord,
        interaction: WebInteraction,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApiResponse {
    record: Vec<RecordedDecision>,
    state: WebPublicGameState,
    battle_record: WebBattleRecord,
    playable_actions: Vec<WebPlayableAction>,
    interaction: WebInteraction,
    #[serde(skip_serializing_if = "Option::is_none")]
    trusted_random_candidates: Option<Vec<CardInstanceId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trusted_random_candidate_count: Option<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebInteraction {
    can_choose_initial_pouch: bool,
}

impl WebInteraction {
    fn disabled() -> Self {
        Self {
            can_choose_initial_pouch: false,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPublicGameState {
    rule_version: crate::domain::RuleVersion,
    enabled_rule_modules: Vec<String>,
    status: String,
    winner_team: Option<String>,
    game_conclusion: Option<WebGameConclusion>,
    terminal_resolution: Option<WebTerminalResolution>,
    turn_number: u64,
    phase: String,
    current_player: Option<String>,
    players: Vec<WebPlayer>,
    turn_order: Vec<String>,
    hp: Vec<WebTeamHp>,
    initial_hp: Vec<WebTeamHp>,
    hands: Vec<WebPlayerHand>,
    deck_count: usize,
    discard: Vec<WebCard>,
    player_decks: Vec<WebPlayerDeck>,
    player_discards: Vec<WebPlayerDiscard>,
    pouches: Vec<WebPouch>,
    initial_pouch_selection: Option<WebInitialPouchSelection>,
    covered_passives: Vec<WebCoveredPassive>,
    counter_effects: Vec<WebCounterEffect>,
    pending_choice: Option<WebPendingChoice>,
    pending_randomness: Option<WebPendingRandomness>,
    shields: Vec<WebShield>,
    statuses: Vec<WebStatus>,
    jianghu_states: Vec<WebJianghuState>,
    limited_uses: Vec<WebLimitedUse>,
    confluence_card_obligations: Vec<WebConfluenceCardObligation>,
    scheduled_echoes: Vec<WebScheduledEcho>,
    flow_states: Vec<WebFlowState>,
    formation_suppressions: Vec<WebFormationSuppression>,
    scheduled_plant_earth: Vec<WebScheduledPlantEarth>,
    environment: Option<String>,
    team_stars: Vec<WebTeamStar>,
    star_histories: Vec<WebPlayerStarHistory>,
    five_star_alignment: Option<WebFiveStarAlignment>,
    professions: Vec<WebPlayerProfession>,
    profession_catalog: Vec<WebProfessionCatalogEntry>,
    card_interpretations: Vec<WebCardInterpretationPresentation>,
    spirits: Vec<WebPlayerSpirit>,
    totems: Vec<WebPlayerTotem>,
    previous_turn_formation: Option<WebPreviousTurnFormation>,
    last_completed_turn_discards: Vec<WebLastCompletedTurnDiscard>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebGameConclusion {
    outcome: WebGameOutcome,
    causes: Vec<WebGameEndCause>,
}

/// 已結束牌桌的中央展示。它是最後一個終局決策的公開事件投影，而不是
/// `GameConclusion` 的一部分；後者只保存勝負與規則原因。
#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum WebTerminalResolution {
    Formation {
        player: String,
        formation_id: Option<String>,
        formation_name: Option<String>,
        cards: WebCardRefs,
    },
    DiscardRetrieval {
        player: String,
        previous_player: String,
        card: WebCard,
    },
    Automatic {
        label: String,
    },
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum WebGameOutcome {
    Winner { team: String },
    Draw,
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum WebGameEndCause {
    TeamHpDepleted { teams: Vec<String> },
    DirectVictory { rule: String, team: String },
    RoomTimeExpired { teams: Vec<String> },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebInitialPouchSelection {
    remaining_players: Vec<String>,
}

impl WebPublicGameState {
    fn from_public(
        state: PublicGameState,
        labels: &HashMap<CardInstanceId, String>,
        card_facts: &HashMap<CardInstanceId, WebCardFact>,
        formation_names: &HashMap<String, String>,
    ) -> Self {
        let enabled_rule_modules = state.enabled_rule_modules.clone();
        let professions = crate::rules::profession::catalog_for_version(
            &enabled_rule_modules,
            state.rule_version,
        );
        let winner_team = match &state.status {
            crate::domain::GameStatus::Finished {
                conclusion:
                    crate::domain::GameConclusion {
                        outcome: crate::domain::GameOutcome::Winner(team),
                        ..
                    },
            } => Some(team.as_str().to_string()),
            _ => None,
        };
        let game_conclusion = match &state.status {
            crate::domain::GameStatus::Finished { conclusion } => Some(WebGameConclusion {
                outcome: match &conclusion.outcome {
                    crate::domain::GameOutcome::Winner(team) => WebGameOutcome::Winner {
                        team: team.as_str().to_string(),
                    },
                    crate::domain::GameOutcome::Draw => WebGameOutcome::Draw,
                },
                causes: conclusion
                    .causes
                    .iter()
                    .map(|cause| match cause {
                        crate::domain::GameEndCause::TeamHpDepleted { teams } => {
                            WebGameEndCause::TeamHpDepleted {
                                teams: teams.iter().map(|team| team.as_str().to_string()).collect(),
                            }
                        }
                        crate::domain::GameEndCause::DirectVictory { rule, team } => {
                            WebGameEndCause::DirectVictory {
                                rule: rule.clone(),
                                team: team.as_str().to_string(),
                            }
                        }
                        crate::domain::GameEndCause::RoomTimeExpired { teams } => {
                            WebGameEndCause::RoomTimeExpired {
                                teams: teams.iter().map(|team| team.as_str().to_string()).collect(),
                            }
                        }
                    })
                    .collect(),
            }),
            _ => None,
        };
        Self {
            enabled_rule_modules: enabled_rule_modules
                .iter()
                .map(|module| module.as_str().to_string())
                .collect(),
            rule_version: state.rule_version,
            status: match &state.status {
                crate::domain::GameStatus::Preparing { .. } => "Preparing".to_string(),
                crate::domain::GameStatus::InProgress => "InProgress".to_string(),
                crate::domain::GameStatus::Finished { .. } => "Finished".to_string(),
            },
            winner_team,
            game_conclusion,
            terminal_resolution: None,
            turn_number: state.turn_number,
            phase: format!("{:?}", state.phase),
            current_player: state
                .current_player
                .map(|player| player.as_str().to_string()),
            players: state
                .players
                .into_iter()
                .map(|player| WebPlayer {
                    id: player.id.as_str().to_string(),
                    team: serde_json::to_value(player.team)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_string(),
                })
                .collect(),
            turn_order: state
                .turn_order
                .into_iter()
                .map(|player| player.as_str().to_string())
                .collect(),
            hp: state
                .hp
                .into_iter()
                .map(|hp| WebTeamHp {
                    team: serde_json::to_value(hp.team)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_string(),
                    hp: hp.hp,
                })
                .collect(),
            initial_hp: state
                .initial_hp
                .into_iter()
                .map(|hp| WebTeamHp {
                    team: serde_json::to_value(hp.team)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_string(),
                    hp: hp.hp,
                })
                .collect(),
            hands: state
                .hands
                .into_iter()
                .map(|hand| WebPlayerHand {
                    player: hand.player.as_str().to_string(),
                    cards: WebCardRefs::from_public(hand.cards, labels, card_facts),
                    exposed_card_ids: Vec::new(),
                })
                .collect(),
            deck_count: state.deck_count,
            discard: state
                .discard
                .into_iter()
                .map(|card| WebCard::from_id(card, labels, card_facts))
                .collect(),
            player_decks: state
                .player_decks
                .into_iter()
                .map(|pile| WebPlayerDeck {
                    player: pile.player.as_str().to_string(),
                    cards: WebCardRefs::from_public(pile.cards, labels, card_facts),
                })
                .collect(),
            player_discards: state
                .player_discards
                .into_iter()
                .map(|pile| WebPlayerDiscard {
                    player: pile.player.as_str().to_string(),
                    cards: pile
                        .cards
                        .into_iter()
                        .map(|card| WebCard::from_id(card, labels, card_facts))
                        .collect(),
                })
                .collect(),
            pouches: state
                .pouches
                .into_iter()
                .map(|pouch| WebPouch {
                    owner: pouch.owner.as_str().to_string(),
                    card: pouch
                        .card
                        .map(|card| WebCard::from_id(card, labels, card_facts)),
                })
                .collect(),
            initial_pouch_selection: state.initial_pouch_selection.map(|selection| {
                WebInitialPouchSelection {
                    remaining_players: selection
                        .remaining_players
                        .into_iter()
                        .map(|player| player.as_str().to_string())
                        .collect(),
                }
            }),
            covered_passives: state
                .covered_passives
                .into_iter()
                .map(|passive| WebCoveredPassive {
                    owner: passive.owner.as_str().to_string(),
                    formation_id: passive.formation_id,
                    cards: WebCardRefs::from_public(passive.cards, labels, card_facts),
                    star_substitution: passive
                        .star_substitution
                        .map(WebStarElementSubstitution::from),
                })
                .collect(),
            counter_effects: state
                .counter_effects
                .into_iter()
                .map(|counter| WebCounterEffect {
                    owner: counter.owner.as_str().to_string(),
                    effect_id: counter.effect_id.clone(),
                    effect_name: formation_name(formation_names, &counter.effect_id),
                })
                .collect(),
            pending_choice: state.pending_choice.map(|choice| {
                WebPendingChoice::from_public(choice, labels, card_facts, &enabled_rule_modules)
            }),
            pending_randomness: state
                .pending_randomness
                .map(|request| WebPendingRandomness {
                    request_id: request.request_id,
                    deck: match request.deck {
                        crate::domain::RandomnessDeck::Shared => "shared".to_string(),
                        crate::domain::RandomnessDeck::Player(player) => {
                            format!("player:{}", player.as_str())
                        }
                    },
                    operation: match request.operation {
                        crate::public_view::PublicRandomnessOperation::DeckShuffle => "deckShuffle",
                        crate::public_view::PublicRandomnessOperation::DiscardShuffle => {
                            "discardShuffle"
                        }
                    }
                    .to_string(),
                    card_count: request.card_count,
                }),
            shields: state
                .shields
                .into_iter()
                .map(|shield| WebShield {
                    player: shield.player.as_str().to_string(),
                    value: shield.value,
                })
                .collect(),
            statuses: state
                .statuses
                .into_iter()
                .map(|status| {
                    let presentation = WebStatusPresentation::from_kind(&status.kind);
                    let owner = match status.owner {
                        StatusOwner::Player(player) => WebStatusOwner::Player {
                            id: player.as_str().to_string(),
                        },
                        StatusOwner::Team(team) => WebStatusOwner::Team {
                            id: serde_json::to_value(team)
                                .expect("team id should serialize")
                                .as_str()
                                .expect("team id should serialize as a string")
                                .to_string(),
                        },
                    };
                    WebStatus {
                        id: status.id,
                        owner,
                        kind: status.kind,
                        presentation,
                        duration: WebStatusDuration::from(status.duration),
                    }
                })
                .collect(),
            jianghu_states: state
                .jianghu_states
                .into_iter()
                .map(|active| WebJianghuState {
                    owner: active.owner.as_str().to_string(),
                    kind: format!("{:?}", active.kind),
                    remaining_turns: active.remaining_turns,
                    expires_on_turn: active.expires_on_turn,
                })
                .collect(),
            limited_uses: state
                .limited_uses
                .into_iter()
                .map(|use_count| {
                    let presentation = WebLimitedUsePresentation::from_key(&use_count.key);
                    WebLimitedUse {
                        owner: use_count.owner.as_str().to_string(),
                        key: use_count.key,
                        presentation,
                        remaining: use_count.remaining,
                        maximum: use_count.maximum,
                    }
                })
                .collect(),
            confluence_card_obligations: state
                .confluence_card_obligations
                .into_iter()
                .map(|obligation| WebConfluenceCardObligation {
                    owner: obligation.owner.as_str().to_string(),
                    card: obligation.card,
                    allow_profession_formation: obligation.allow_profession_formation,
                })
                .collect(),
            scheduled_echoes: state
                .scheduled_echoes
                .into_iter()
                .map(|schedule| WebScheduledEcho {
                    player: schedule.player.as_str().to_string(),
                    melody: WebEchoSchedulePresentation::from_id(&schedule.melody_id),
                    due_turn_number: schedule.due_turn_number,
                })
                .collect(),
            flow_states: state
                .flow_states
                .into_iter()
                .map(|flow| WebFlowState {
                    player: flow.player.as_str().to_string(),
                    layers: flow.layers,
                })
                .collect(),
            formation_suppressions: state
                .formation_suppressions
                .into_iter()
                .map(|suppression| WebFormationSuppression {
                    source: suppression.source.as_str().to_string(),
                    target: suppression.target.as_str().to_string(),
                    formation_name: formation_name(formation_names, &suppression.formation_id),
                    expires_on_turn_number: suppression.expires_on_turn_number,
                })
                .collect(),
            scheduled_plant_earth: state
                .scheduled_plant_earth
                .into_iter()
                .map(|schedule| WebScheduledPlantEarth {
                    player: schedule.player.as_str().to_string(),
                    due_turn_number: schedule.due_turn_number,
                })
                .collect(),
            environment: state
                .environment
                .map(|environment| format!("{environment:?}")),
            team_stars: state
                .team_stars
                .into_iter()
                .map(|owned| WebTeamStar {
                    team: owned.team.as_str().to_string(),
                    star: format!("{:?}", owned.star),
                })
                .collect(),
            star_histories: state
                .star_histories
                .into_iter()
                .map(|history| WebPlayerStarHistory {
                    player: history.player.as_str().to_string(),
                    stars: history
                        .stars
                        .into_iter()
                        .map(|star| format!("{star:?}"))
                        .collect(),
                })
                .collect(),
            five_star_alignment: state
                .five_star_alignment
                .map(|alignment| WebFiveStarAlignment {
                    player: alignment.player.as_str().to_string(),
                    team: alignment.team.as_str().to_string(),
                }),
            professions: state
                .professions
                .into_iter()
                .filter_map(|owned| {
                    let profession = professions.iter().find(|p| p.id == owned.profession)?;
                    Some(WebPlayerProfession {
                        player: owned.player.as_str().to_string(),
                        id: owned.profession.as_str().to_string(),
                        name: profession.name.to_string(),
                        abilities: crate::rules::profession::effective_ability_summaries(
                            &professions,
                            &enabled_rule_modules,
                            &owned.profession,
                        )
                        .into_iter()
                        .map(str::to_string)
                        .collect(),
                    })
                })
                .collect(),
            profession_catalog: professions
                .iter()
                .map(|profession| {
                    let parents = profession
                        .parents
                        .iter()
                        .filter_map(|parent| {
                            professions.iter().find(|p| &p.id == parent).map(|p| p.name)
                        })
                        .collect::<Vec<_>>();
                    let parent_name = (!parents.is_empty()).then(|| parents.join("、"));
                    let inheritance = if let Some(parent) = &parent_name {
                        format!("升階後保留 {parent} 的能力")
                    } else if matches!(profession.id.as_str(), "immortal" | "saint") {
                        "轉職後不保留原學派能力".to_string()
                    } else {
                        "不繼承其他職業能力".to_string()
                    };
                    WebProfessionCatalogEntry {
                        id: profession.id.as_str().to_string(),
                        name: profession.name.to_string(),
                        requirement: profession.rule_text.to_string(),
                        parent_name,
                        inheritance,
                        abilities: crate::rules::profession::effective_ability_summaries(
                            &professions,
                            &enabled_rule_modules,
                            &profession.id,
                        )
                        .into_iter()
                        .map(str::to_string)
                        .collect(),
                        formations: crate::rules::profession::profession_formation_summaries(
                            state.rule_version,
                            &enabled_rule_modules,
                            &profession.id,
                        )
                        .into_iter()
                        .map(|(name, summary)| WebProfessionFormationSummary { name, summary })
                        .collect(),
                    }
                })
                .collect(),
            card_interpretations: state
                .card_interpretations
                .into_iter()
                .map(|interpretation| match interpretation {
                    PublicCardInterpretation::ProfessionAbility {
                        player,
                        ability_id,
                        card,
                        element,
                        level,
                    } => WebCardInterpretationPresentation::ProfessionAbility {
                        player: player.as_str().to_string(),
                        ability: match ability_id.as_str() {
                            "illusion" => WebProfessionInterpretationAbility::Illusion,
                            "phantasm" => WebProfessionInterpretationAbility::Phantasm,
                            "jianghu:blazing-yang-art" => {
                                WebProfessionInterpretationAbility::BlazingYangArt
                            }
                            "dark:dark-spirit" => WebProfessionInterpretationAbility::DarkSpirit,
                            _ => WebProfessionInterpretationAbility::Unclassified,
                        },
                        card: card.map(|card| WebCard::from_id(card, labels, card_facts)),
                        element,
                        level,
                    },
                    PublicCardInterpretation::SpiritSkill {
                        player,
                        skill,
                        card,
                        level,
                    } => WebCardInterpretationPresentation::SpiritSkill {
                        player: player.as_str().to_string(),
                        skill: match skill {
                            Some(crate::domain::SpiritSkill::Glimmer) => {
                                WebSpiritInterpretationSkill::Glimmer
                            }
                            Some(crate::domain::SpiritSkill::Splendor) => {
                                WebSpiritInterpretationSkill::Splendor
                            }
                            None => WebSpiritInterpretationSkill::LegacyFireLevel,
                            Some(_) => WebSpiritInterpretationSkill::Unclassified,
                        },
                        card: card.map(|card| WebCard::from_id(card, labels, card_facts)),
                        level,
                    },
                })
                .collect(),
            spirits: state
                .spirits
                .into_iter()
                .map(|owned| WebPlayerSpirit {
                    player: owned.player.as_str().to_string(),
                    spirit: format!("{:?}", owned.spirit),
                    power: owned.power,
                })
                .collect(),
            totems: state
                .totems
                .into_iter()
                .map(|owned| WebPlayerTotem {
                    player: owned.player.as_str().to_string(),
                    totem: owned.totem,
                    name: totem_name(owned.totem).to_string(),
                })
                .collect(),
            previous_turn_formation: state.previous_turn_formation.map(|formation| {
                WebPreviousTurnFormation {
                    player: formation.player.as_str().to_string(),
                    formation_id: formation.formation_id.clone(),
                    formation_name: formation
                        .formation_id
                        .as_deref()
                        .map(|id| formation_name(formation_names, id)),
                    cards: WebCardRefs::from_public(formation.cards, labels, card_facts),
                }
            }),
            last_completed_turn_discards: state
                .last_completed_turn_discards
                .into_iter()
                .map(|discard| WebLastCompletedTurnDiscard {
                    player: discard.player.as_str().to_string(),
                    card: WebCard::from_id(discard.card, labels, card_facts),
                    turn_number: discard.turn_number,
                })
                .collect(),
        }
    }

    fn set_chain_strategy_options(&mut self, options: Vec<WebSecretStrategyOption>) {
        if let Some(WebPendingChoice::Visible {
            choice: WebChoice::Chain {
                strategy_options, ..
            },
            ..
        }) = &mut self.pending_choice
        {
            *strategy_options = options;
        }
    }

    fn set_exposed_hand_card_ids(&mut self, state: &GameState, events: &[GameEvent]) {
        let mut revealed = HashMap::<&str, HashSet<CardInstanceId>>::new();
        for event in events {
            match event {
                GameEvent::HandRevealed { player, cards } => {
                    revealed.entry(player.as_str()).or_default().extend(cards);
                }
                GameEvent::CardsMoved { card_moves } => {
                    for movement in card_moves {
                        if let CardZone::Hand(player) = &movement.to
                            && matches!(
                                movement.from,
                                CardZone::Discard | CardZone::PlayerDiscard(_)
                            )
                        {
                            revealed
                                .entry(player.as_str())
                                .or_default()
                                .insert(movement.card);
                        }
                    }
                }
                _ => {}
            }
        }

        for hand in &mut self.hands {
            let revealed_cards = revealed.get(hand.player.as_str());
            // 只標記此觀看者已可見的目前手牌，公開展示的歷史不會擴大手牌檢視權限。
            hand.exposed_card_ids = match &hand.cards {
                WebCardRefs::Known { cards } => cards
                    .iter()
                    .map(|card| card.id)
                    .filter(|id| {
                        state.exposed_foreign_cards.contains(id)
                            || revealed_cards.is_some_and(|cards| cards.contains(id))
                    })
                    .collect(),
                WebCardRefs::PartiallyKnown { cards } => {
                    cards.iter().flatten().map(|card| card.id).collect()
                }
                WebCardRefs::Hidden { .. } => Vec::new(),
            };
        }
    }

    fn set_terminal_resolution(&mut self, terminal_resolution: Option<WebTerminalResolution>) {
        self.terminal_resolution = terminal_resolution;
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPlayer {
    id: String,
    team: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebTeamHp {
    team: String,
    hp: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebTeamStar {
    team: String,
    star: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPlayerStarHistory {
    player: String,
    stars: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPlayerSpirit {
    player: String,
    spirit: String,
    power: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPlayerTotem {
    player: String,
    totem: crate::domain::TotemKind,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebJianghuState {
    owner: String,
    kind: String,
    remaining_turns: u32,
    expires_on_turn: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebLimitedUse {
    owner: String,
    key: String,
    presentation: WebLimitedUsePresentation,
    remaining: u32,
    maximum: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum WebLimitedUsePresentation {
    HeavenlyResonance,
    ImprisoningArray,
    Tailwind,
    VoidRealm,
    Unclassified,
}

impl WebLimitedUsePresentation {
    fn from_key(key: &str) -> Self {
        match key {
            "confluence:heavenly-resonance" => Self::HeavenlyResonance,
            "confluence:imprisoning-array" => Self::ImprisoningArray,
            "confluence:tailwind" => Self::Tailwind,
            "confluence:void-realm" => Self::VoidRealm,
            _ => Self::Unclassified,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebConfluenceCardObligation {
    owner: String,
    card: Option<CardInstanceId>,
    allow_profession_formation: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebFiveStarAlignment {
    player: String,
    team: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPlayerProfession {
    player: String,
    id: String,
    name: String,
    abilities: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebProfessionCatalogEntry {
    id: String,
    name: String,
    requirement: String,
    parent_name: Option<String>,
    inheritance: String,
    abilities: Vec<String>,
    formations: Vec<WebProfessionFormationSummary>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebProfessionFormationSummary {
    name: String,
    summary: String,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum WebCardInterpretationPresentation {
    ProfessionAbility {
        player: String,
        ability: WebProfessionInterpretationAbility,
        card: Option<WebCard>,
        element: Element,
        level: u32,
    },
    SpiritSkill {
        player: String,
        skill: WebSpiritInterpretationSkill,
        card: Option<WebCard>,
        level: u32,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum WebProfessionInterpretationAbility {
    Illusion,
    Phantasm,
    BlazingYangArt,
    DarkSpirit,
    Unclassified,
}

#[derive(Serialize)]
enum WebSpiritInterpretationSkill {
    Glimmer,
    Splendor,
    LegacyFireLevel,
    Unclassified,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPlayerHand {
    player: String,
    cards: WebCardRefs,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    exposed_card_ids: Vec<CardInstanceId>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPlayerDeck {
    player: String,
    cards: WebCardRefs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPlayerDiscard {
    player: String,
    cards: Vec<WebCard>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPouch {
    owner: String,
    card: Option<WebCard>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebCoveredPassive {
    owner: String,
    formation_id: Option<String>,
    cards: WebCardRefs,
    star_substitution: Option<WebStarElementSubstitution>,
}

#[derive(Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct WebStarElementSubstitution {
    card: CardInstanceId,
    printed_element: crate::domain::Element,
    interpreted_element: crate::domain::Element,
}

#[derive(Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct WebFormationMatchOption {
    role: String,
    card: CardInstanceId,
    slots: usize,
    preview: Option<String>,
}

impl From<crate::domain::StarElementSubstitution> for WebStarElementSubstitution {
    fn from(substitution: crate::domain::StarElementSubstitution) -> Self {
        Self {
            card: substitution.card,
            printed_element: substitution.printed_element,
            interpreted_element: substitution.interpreted_element,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebCounterEffect {
    owner: String,
    effect_id: String,
    effect_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPreviousTurnFormation {
    player: String,
    formation_id: Option<String>,
    formation_name: Option<String>,
    cards: WebCardRefs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebLastCompletedTurnDiscard {
    player: String,
    card: WebCard,
    turn_number: u64,
}

#[derive(Serialize)]
#[serde(
    tag = "visibility",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum WebPendingChoice {
    Visible {
        choice_id: ChoiceId,
        player: String,
        reason: PublicPendingChoicePresentation,
        choice: WebChoice,
    },
    Hidden {
        player: String,
        reason: PublicPendingChoicePresentation,
    },
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum WebChoice {
    Card {
        cards: Vec<WebCard>,
        minimum: usize,
        maximum: usize,
        can_decline: bool,
    },
    Player {
        players: Vec<String>,
        can_decline: bool,
    },
    Formation {
        formations: Vec<String>,
        formation_groups: Vec<WebFormationChoiceGroup>,
        can_decline: bool,
    },
    Environment {
        environments: Vec<Element>,
        can_decline: bool,
    },
    Chain {
        pouch_owners: Vec<String>,
        deck_cards: Vec<WebCard>,
        strategy_options: Vec<WebSecretStrategyOption>,
    },
    SheepStealing {
        deck_cards: Vec<WebCard>,
        discard_cards: Vec<WebCard>,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebFormationChoiceGroup {
    rule_module_id: Option<String>,
    formations: Vec<WebFormationChoice>,
}

#[derive(Serialize)]
struct WebFormationChoice {
    id: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebPendingRandomness {
    request_id: String,
    deck: String,
    operation: String,
    card_count: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebScheduledEcho {
    player: String,
    melody: WebEchoSchedulePresentation,
    due_turn_number: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum WebEchoSchedulePresentation {
    RingingMetal,
    FallingWood,
    FlowingWater,
    WarFire,
    SplitEarth,
    PureFire,
    Unclassified,
}

impl WebEchoSchedulePresentation {
    fn from_id(id: &str) -> Self {
        match id {
            "echo:ringing-metal" => Self::RingingMetal,
            "echo:falling-wood" => Self::FallingWood,
            "echo:flowing-water" => Self::FlowingWater,
            "echo:war-fire" => Self::WarFire,
            "echo:split-earth" => Self::SplitEarth,
            "echo:pure-fire" => Self::PureFire,
            _ => Self::Unclassified,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebFlowState {
    player: String,
    layers: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebFormationSuppression {
    source: String,
    target: String,
    formation_name: String,
    expires_on_turn_number: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebScheduledPlantEarth {
    player: String,
    due_turn_number: u64,
}

impl WebPendingChoice {
    fn from_public(
        choice: crate::public_view::PublicPendingChoice,
        labels: &HashMap<CardInstanceId, String>,
        card_facts: &HashMap<CardInstanceId, WebCardFact>,
        enabled_rule_modules: &[RuleModuleId],
    ) -> Self {
        match choice {
            crate::public_view::PublicPendingChoice::Hidden { player, reason } => Self::Hidden {
                player: player.as_str().to_string(),
                reason,
            },
            crate::public_view::PublicPendingChoice::Visible {
                choice_id,
                player,
                reason,
                choice,
            } => {
                let split_earth = matches!(
                    reason,
                    PublicPendingChoicePresentation::EchoSplitEarthFormation
                );
                let choice = match choice {
                    PendingChoiceKind::Card {
                        cards,
                        minimum,
                        maximum,
                        can_decline,
                    } => WebChoice::Card {
                        cards: cards
                            .into_iter()
                            .map(|card| WebCard::from_id(card, labels, card_facts))
                            .collect(),
                        minimum,
                        maximum,
                        can_decline,
                    },
                    PendingChoiceKind::Player {
                        players,
                        can_decline,
                    } => WebChoice::Player {
                        players: players
                            .into_iter()
                            .map(|player| player.as_str().to_string())
                            .collect(),
                        can_decline,
                    },
                    PendingChoiceKind::Formation {
                        formations,
                        can_decline,
                    } => WebChoice::Formation {
                        formation_groups: if split_earth {
                            web_formation_choice_groups(&formations, enabled_rule_modules)
                        } else {
                            Default::default()
                        },
                        formations,
                        can_decline,
                    },
                    PendingChoiceKind::Environment {
                        environments,
                        can_decline,
                    } => WebChoice::Environment {
                        environments,
                        can_decline,
                    },
                    PendingChoiceKind::Chain {
                        pouch_owners,
                        deck_cards,
                    } => WebChoice::Chain {
                        pouch_owners: pouch_owners
                            .into_iter()
                            .map(|player| player.as_str().to_string())
                            .collect(),
                        deck_cards: deck_cards
                            .into_iter()
                            .map(|card| WebCard::from_id(card, labels, card_facts))
                            .collect(),
                        strategy_options: Vec::new(),
                    },
                    PendingChoiceKind::SheepStealing {
                        deck_cards,
                        discard_cards,
                        ..
                    } => WebChoice::SheepStealing {
                        deck_cards: deck_cards
                            .into_iter()
                            .map(|card| WebCard::from_id(card, labels, card_facts))
                            .collect(),
                        discard_cards: discard_cards
                            .into_iter()
                            .map(|card| WebCard::from_id(card, labels, card_facts))
                            .collect(),
                    },
                };
                Self::Visible {
                    choice_id,
                    player: player.as_str().to_string(),
                    reason,
                    choice,
                }
            }
        }
    }
}

fn web_formation_choice_groups(
    allowed_formations: &[String],
    enabled_rule_modules: &[RuleModuleId],
) -> Vec<WebFormationChoiceGroup> {
    let allowed = allowed_formations
        .iter()
        .map(String::as_str)
        .collect::<std::collections::HashSet<_>>();

    crate::rules::official_formation_groups(enabled_rule_modules)
        .into_iter()
        .filter_map(|group| {
            let formations = group
                .formations
                .into_iter()
                .filter(|formation| allowed.contains(formation.id.as_str()))
                .map(|formation| WebFormationChoice {
                    id: formation.id,
                    name: formation.name,
                })
                .collect::<Vec<_>>();
            (!formations.is_empty()).then(|| WebFormationChoiceGroup {
                rule_module_id: group
                    .rule_module_id
                    .map(|module| module.as_str().to_string()),
                formations,
            })
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebShield {
    player: String,
    value: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebStatus {
    id: String,
    owner: WebStatusOwner,
    kind: String,
    presentation: WebStatusPresentation,
    duration: WebStatusDuration,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum WebStatusPresentation {
    CannotAct,
    CannotDraw,
    DivineCalculation,
    GaleRain,
    GoldenCicada,
    WatchFire,
    LurePlayer,
    LureSpirit,
    SpiritStoneShield,
    Backlight,
    PhantomSword,
    SkyfallDrawPenalty,
    JianghuFanBeyondHeaven,
    JianghuYangAura,
    JianghuDancingYang,
    JianghuMeteor,
    Unclassified,
}

impl WebStatusPresentation {
    fn from_kind(kind: &str) -> Self {
        match kind {
            "CannotAct" => Self::CannotAct,
            "CannotDraw" => Self::CannotDraw,
            "DivineCalculation" => Self::DivineCalculation,
            "GaleRain" => Self::GaleRain,
            "PouchGoldenCicada" => Self::GoldenCicada,
            "PouchWatchFire" => Self::WatchFire,
            "PouchLurePlayer" => Self::LurePlayer,
            "PouchLureSpirit" => Self::LureSpirit,
            "SpiritStoneShield" => Self::SpiritStoneShield,
            "Backlight" => Self::Backlight,
            "PhantomSword" => Self::PhantomSword,
            "SkyfallDrawPenalty" => Self::SkyfallDrawPenalty,
            "JianghuFanBeyondHeaven" => Self::JianghuFanBeyondHeaven,
            "JianghuYangAura" => Self::JianghuYangAura,
            "JianghuDancingYang" => Self::JianghuDancingYang,
            "JianghuMeteor" => Self::JianghuMeteor,
            _ => Self::Unclassified,
        }
    }
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum WebStatusDuration {
    UntilTurnStart { player: PlayerId },
    UntilTurnEnd { player: PlayerId },
    UntilTurnEndNumber { player: PlayerId, turn_number: u64 },
    Permanent,
}

impl From<StatusDuration> for WebStatusDuration {
    fn from(duration: StatusDuration) -> Self {
        match duration {
            StatusDuration::UntilTurnStart { player } => Self::UntilTurnStart { player },
            StatusDuration::UntilTurnEnd { player } => Self::UntilTurnEnd { player },
            StatusDuration::UntilTurnEndNumber {
                player,
                turn_number,
            } => Self::UntilTurnEndNumber {
                player,
                turn_number,
            },
            StatusDuration::Permanent => Self::Permanent,
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum WebStatusOwner {
    Player { id: String },
    Team { id: String },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum WebCardRefs {
    Known { cards: Vec<WebCard> },
    Hidden { count: usize },
    PartiallyKnown { cards: Vec<Option<WebCard>> },
}

impl WebCardRefs {
    fn from_public(
        cards: PublicCardRefs,
        labels: &HashMap<CardInstanceId, String>,
        card_facts: &HashMap<CardInstanceId, WebCardFact>,
    ) -> Self {
        match cards {
            PublicCardRefs::Known(cards) => Self::Known {
                cards: cards
                    .into_iter()
                    .map(|card| WebCard::from_id(card, labels, card_facts))
                    .collect(),
            },
            PublicCardRefs::Hidden { count } => Self::Hidden { count },
            PublicCardRefs::PartiallyKnown { cards } => Self::PartiallyKnown {
                cards: cards
                    .into_iter()
                    .map(|card| card.map(|card| WebCard::from_id(card, labels, card_facts)))
                    .collect(),
            },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebCard {
    id: CardInstanceId,
    label: String,
    element: Option<Element>,
    level: Option<u32>,
    secret_strategies: Vec<WebSecretStrategyCardOption>,
}

impl WebCard {
    fn from_id(
        id: CardInstanceId,
        labels: &HashMap<CardInstanceId, String>,
        card_facts: &HashMap<CardInstanceId, WebCardFact>,
    ) -> Self {
        let facts = card_facts.get(&id);
        Self {
            id,
            label: labels
                .get(&id)
                .cloned()
                .unwrap_or_else(|| "一張牌".to_string()),
            element: facts.map(|facts| facts.element),
            level: facts.map(|facts| facts.level),
            secret_strategies: facts
                .map(|facts| facts.secret_strategies.clone())
                .unwrap_or_default(),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct WebSecretStrategyCardOption {
    strategy: SecretStrategy,
}

type WebSecretStrategyOption = crate::rules::pouch::SecretStrategyOption;

impl From<crate::rules::pouch::SecretStrategyCardOption> for WebSecretStrategyCardOption {
    fn from(option: crate::rules::pouch::SecretStrategyCardOption) -> Self {
        Self {
            strategy: option.strategy,
        }
    }
}

/// 給戰局紀錄的內部公開決策資料。它只保存已套用檢視者遮罩的事件；標準命令
/// 與其分組資訊在這個接縫後不會序列化到瀏覽器。
#[derive(Clone)]
struct PublicDecisionFeed {
    decisions: Vec<PublicDecision>,
}

#[derive(Clone)]
struct PublicDecision {
    id: String,
    turn_number: Option<u64>,
    turn_player: Option<PlayerId>,
    source: PublicDecisionSource,
    events: Vec<PublicGameEvent>,
}

#[derive(Clone)]
enum PublicDecisionSource {
    Setup,
    /// 僅供投影保留 TurnStarted 的回合邊界，絕不產生戰局紀錄項目。
    TurnBoundary,
    Player {
        player: PlayerId,
        kind: PlayerDecisionKind,
    },
    Automatic,
    ForcedPass,
}

/// 決策來源只保留公開可說的行動種類與行動者。命令的牌、陣法與選項可能
/// 比事件投影知道得更多，絕不能跨越公開視圖接縫。
#[derive(Clone, Copy)]
enum PlayerDecisionKind {
    ChooseInitialPouch,
    TriggerSecretStrategy,
    PerformFormation,
    ChangeProfession,
    ActivateProfessionAbility,
    UseSpiritSkill,
    AnswerChoice,
    RetrievePreviousTurnDiscard,
}

fn player_decision_source(command: &Command) -> PublicDecisionSource {
    let (player, kind) = match command {
        Command::ChooseInitialPouch { player, .. } => {
            (player, PlayerDecisionKind::ChooseInitialPouch)
        }
        Command::TriggerSecretStrategy { player, .. } => {
            (player, PlayerDecisionKind::TriggerSecretStrategy)
        }
        Command::PerformFormation { player, .. }
        | Command::PerformFormationWithTrustedRandomness { player, .. } => {
            (player, PlayerDecisionKind::PerformFormation)
        }
        Command::ChangeProfession { player, .. } => (player, PlayerDecisionKind::ChangeProfession),
        Command::ActivateProfessionAbility { player, .. } => {
            (player, PlayerDecisionKind::ActivateProfessionAbility)
        }
        Command::UseSpiritSkill { player, .. }
        | Command::UseSpiritSkillWithTrustedRandomness { player, .. } => {
            (player, PlayerDecisionKind::UseSpiritSkill)
        }
        Command::AnswerChoice { player, .. } => (player, PlayerDecisionKind::AnswerChoice),
        Command::RetrievePreviousTurnDiscard { player } => {
            (player, PlayerDecisionKind::RetrievePreviousTurnDiscard)
        }
        // Pass 是強制流程，已在上游轉為 ForcedPass。
        Command::PassAction { .. } => unreachable!("pass decisions are never player decisions"),
    };
    PublicDecisionSource::Player {
        player: player.clone(),
        kind,
    }
}

/// 戰局紀錄是獨立於標準事件的玩家投影。介面只輸出穩定項目、準備組與回合組，
/// 不讓呼叫端理解事件型別或處理生命週期。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebBattleRecord {
    preparation: WebBattleRecordPreparationGroup,
    turns: Vec<WebBattleRecordTurnGroup>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebBattleRecordPreparationGroup {
    entries: Vec<WebBattleRecordEntry>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebBattleRecordTurnGroup {
    turn_number: u64,
    title: String,
    entries: Vec<WebBattleRecordEntry>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebBattleRecordEntry {
    id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
}

fn public_decision_feed(
    recorded_decisions: &[RecordedDecision],
    viewer: Viewer,
) -> PublicDecisionFeed {
    let mut decisions = Vec::new();
    let mut turn_number = None;
    let mut turn_player = None;

    for (index, decision) in recorded_decisions.iter().enumerate() {
        let source = match &decision.source {
            RecordedDecisionSource::Setup => PublicDecisionSource::Setup,
            RecordedDecisionSource::Command {
                command: Command::PassAction { .. },
                ..
            } => {
                // 唯一合法的 pass 是引擎提供的強制結果；雖以 Command 記錄，
                // 戰局紀錄不能把它說成玩家主動決策。
                PublicDecisionSource::ForcedPass
            }
            RecordedDecisionSource::Command { command, .. } => player_decision_source(command),
            RecordedDecisionSource::Automatic
            | RecordedDecisionSource::Randomness { .. }
            | RecordedDecisionSource::RoomTimeExpired { .. } => PublicDecisionSource::Automatic,
        };
        let public_events = crate::public_view::events_for(&decision.events, viewer.clone());
        let mut segment = Vec::new();
        let mut segment_source = source.clone();
        for (raw, public) in decision.events.iter().zip(public_events) {
            if let GameEvent::TurnStarted {
                player,
                turn_number: number,
            } = raw
            {
                append_public_decision(
                    &mut decisions,
                    format!("decision-{}", index + 1),
                    turn_number,
                    turn_player.clone(),
                    segment_source.clone(),
                    std::mem::take(&mut segment),
                );
                turn_number = Some(*number);
                turn_player = Some(player.clone());
                // 命令也可能在最後一個事件啟動下一回合。邊界不能依賴原決策的
                // source，否則沒有後續事件時會遺失空回合組。
                decisions.push(PublicDecision {
                    id: format!("decision-{}-turn-{}", index + 1, number),
                    turn_number,
                    turn_player: turn_player.clone(),
                    source: PublicDecisionSource::TurnBoundary,
                    events: Vec::new(),
                });
                // TurnStarted 後的事實屬於新回合的自動推進，不能沿用觸發
                // TurnEnded 的上一個玩家命令，否則會把舊決策投影成新決策。
                segment_source = PublicDecisionSource::Automatic;
                continue;
            }
            segment.push(public);
        }
        append_public_decision(
            &mut decisions,
            format!("decision-{}", index + 1),
            turn_number,
            turn_player.clone(),
            segment_source,
            segment,
        );
    }

    PublicDecisionFeed { decisions }
}

fn append_public_decision(
    decisions: &mut Vec<PublicDecision>,
    id: String,
    turn_number: Option<u64>,
    turn_player: Option<PlayerId>,
    source: PublicDecisionSource,
    events: Vec<PublicGameEvent>,
) {
    if events.is_empty() {
        return;
    }
    let append_to_previous = matches!(source, PublicDecisionSource::Automatic)
        && turn_number.is_some()
        && decisions.last().is_some_and(|previous| {
            previous.turn_number == turn_number
                && matches!(previous.source, PublicDecisionSource::Player { .. })
        });
    if append_to_previous {
        // 可信隨機與同回合的自動推進延續原決策；跨 TurnStarted 永不倒灌。
        decisions
            .last_mut()
            .expect("checked above")
            .events
            .extend(events);
    } else {
        decisions.push(PublicDecision {
            id,
            turn_number,
            turn_player,
            source,
            events,
        });
    }
}

fn terminal_resolution_for(
    recorded_decisions: &[RecordedDecision],
    viewer: Viewer,
    labels: &HashMap<CardInstanceId, String>,
    card_facts: &HashMap<CardInstanceId, WebCardFact>,
    formation_names: &HashMap<String, String>,
) -> Option<WebTerminalResolution> {
    let decision = recorded_decisions.iter().rev().find(|decision| {
        decision
            .events
            .iter()
            .any(|event| matches!(event, GameEvent::GameEnded { .. }))
    })?;
    let events = crate::public_view::events_for(&decision.events, viewer);

    if matches!(
        decision.source,
        RecordedDecisionSource::RoomTimeExpired { .. }
    ) {
        return None;
    }

    if matches!(
        decision.source,
        RecordedDecisionSource::Automatic | RecordedDecisionSource::Randomness { .. }
    ) {
        return Some(WebTerminalResolution::Automatic {
            label: automatic_terminal_label(&decision.events).to_string(),
        });
    }

    if let Some((attacker, formation_id, used_cards)) = events.iter().rev().find_map(|event| {
        let PublicGameEvent::Public(GameEvent::AttackResolved {
            attacker,
            formation_id,
            used_cards,
            ..
        }) = event
        else {
            return None;
        };
        Some((attacker, formation_id, used_cards))
    }) {
        return Some(WebTerminalResolution::Formation {
            player: attacker.as_str().to_string(),
            formation_id: Some(formation_id.clone()),
            formation_name: Some(formation_name(formation_names, formation_id)),
            cards: WebCardRefs::from_public(
                PublicCardRefs::Known(used_cards.clone()),
                labels,
                card_facts,
            ),
        });
    }

    if let Some((player, formation_id, cards)) = events.iter().rev().find_map(|event| {
        let PublicGameEvent::FormationCommitted {
            player,
            formation_id,
            cards,
        } = event
        else {
            return None;
        };
        Some((player, formation_id, cards))
    }) {
        return Some(WebTerminalResolution::Formation {
            player: player.as_str().to_string(),
            formation_id: formation_id.clone(),
            formation_name: formation_id
                .as_deref()
                .map(|formation_id| formation_name(formation_names, formation_id)),
            cards: WebCardRefs::from_public(cards.clone(), labels, card_facts),
        });
    }

    events.iter().rev().find_map(|event| {
        let PublicGameEvent::Public(GameEvent::DiscardRetrieved {
            player,
            previous_player,
            card,
            ..
        }) = event
        else {
            return None;
        };
        Some(WebTerminalResolution::DiscardRetrieval {
            player: player.as_str().to_string(),
            previous_player: previous_player.as_str().to_string(),
            card: WebCard::from_id(*card, labels, card_facts),
        })
    })
}

fn automatic_terminal_label(events: &[GameEvent]) -> &'static str {
    match events
        .iter()
        .rev()
        .find(|event| !matches!(event, GameEvent::GameEnded { .. }))
    {
        Some(GameEvent::JianghuPoisonTicked { .. }) => "江湖毒發",
        Some(GameEvent::JianghuDelayedDamageResolved { .. }) => "天外飛扇",
        Some(GameEvent::AutomaticBloomsResolved { .. }) => "自動綻放效果",
        Some(
            GameEvent::EchoResolutionStarted { .. } | GameEvent::EchoResolutionCompleted { .. },
        ) => "迴響效果",
        Some(
            GameEvent::PlantEarthResolutionStarted { .. }
            | GameEvent::PlantEarthResolutionCompleted { .. },
        ) => "植土效果",
        Some(GameEvent::FiveStarAlignmentAchieved { .. }) => "五星連珠效果",
        Some(GameEvent::KingYamaDecreeVictoryAchieved { .. }) => "閻王令效果",
        _ => "自動效果結算",
    }
}

fn battle_record_for(
    feed: PublicDecisionFeed,
    state: &GameState,
    perspective: Option<PlayerId>,
    labels: &HashMap<CardInstanceId, String>,
    formation_names: &HashMap<String, String>,
    vocabulary: &PlayerVocabulary,
) -> WebBattleRecord {
    let narrator = BattleRecordNarrator::new(state, perspective);
    let mut preparation = WebBattleRecordPreparationGroup {
        entries: vec![WebBattleRecordEntry {
            id: "preparation-rules".to_string(),
            title: "本局規則".to_string(),
            summary: Some(enabled_rule_modules_summary(&state.enabled_rule_modules)),
        }],
    };
    let mut turns: Vec<WebBattleRecordTurnGroup> = Vec::new();

    for decision in feed.decisions {
        let entries =
            battle_entries_for_decision(&decision, &narrator, labels, formation_names, vocabulary);
        match decision.turn_number {
            None if !entries.is_empty() => preparation.entries.extend(entries),
            None => {}
            Some(turn_number) => {
                let title = format!(
                    "第 {} 回合・{}",
                    turn_number,
                    narrator.player(decision.turn_player.as_ref())
                );
                match turns.last_mut() {
                    Some(group) if group.turn_number == turn_number => {
                        group.entries.extend(entries)
                    }
                    _ => turns.push(WebBattleRecordTurnGroup {
                        turn_number,
                        title,
                        entries,
                    }),
                }
            }
        }
    }

    WebBattleRecord { preparation, turns }
}

fn battle_entries_for_decision(
    decision: &PublicDecision,
    narrator: &BattleRecordNarrator,
    labels: &HashMap<CardInstanceId, String>,
    formation_names: &HashMap<String, String>,
    vocabulary: &PlayerVocabulary,
) -> Vec<WebBattleRecordEntry> {
    if matches!(
        decision.source,
        PublicDecisionSource::Automatic | PublicDecisionSource::ForcedPass
    ) {
        let mut title = None;
        let mut summaries = Vec::new();
        let mut terminal = Vec::new();
        let mut announced_turn_draw_choice_for = None;
        for event in &decision.events {
            if consumes_announced_turn_draw_choice(event, &mut announced_turn_draw_choice_for) {
                continue;
            }
            if let PublicGameEvent::Public(GameEvent::GameEnded { conclusion }) = event {
                terminal.push(WebBattleRecordEntry {
                    id: format!("{}-conclusion", decision.id),
                    title: "對局結束".to_string(),
                    summary: Some(narrator.text(game_conclusion_summary(conclusion))),
                });
                continue;
            }
            if let PublicGameEvent::Public(GameEvent::EchoResolutionStarted { schedule }) = event {
                title.get_or_insert_with(|| "迴響".to_string());
                summaries.push(format!(
                    "{} 的曲調迴響。",
                    narrator.player(Some(&schedule.player))
                ));
                continue;
            }
            if let PublicGameEvent::Public(GameEvent::PlantEarthResolutionStarted { schedule }) =
                event
            {
                title.get_or_insert_with(|| "植土效果".to_string());
                summaries.push(format!(
                    "{} 的植土效果發動。",
                    narrator.player(Some(&schedule.player))
                ));
                continue;
            }
            if battle_record_event_is_meaningful(event) {
                let (event_title, summary) = battle_event_presentation(
                    event,
                    narrator,
                    decision.turn_player.as_ref(),
                    labels,
                    formation_names,
                    vocabulary,
                );
                title.get_or_insert(event_title);
                if !summary.is_empty() {
                    summaries.push(narrator.text(summary));
                }
            }
        }
        let mut entries = title
            .map(|title| WebBattleRecordEntry {
                id: format!("{}-automatic", decision.id),
                title: narrator.text(title),
                summary: (!summaries.is_empty()).then(|| summaries.join(" ")),
            })
            .into_iter()
            .collect::<Vec<_>>();
        entries.extend(terminal);
        return entries;
    }
    let mut terminal = Vec::new();
    let mut details = Vec::new();
    let mut first_title = None;
    let mut announced_turn_draw_choice_for = None;

    for event in &decision.events {
        if consumes_announced_turn_draw_choice(event, &mut announced_turn_draw_choice_for) {
            continue;
        }
        if let PublicGameEvent::Public(GameEvent::GameEnded { conclusion }) = event {
            terminal.push(WebBattleRecordEntry {
                id: format!("{}-conclusion", decision.id),
                title: "對局結束".to_string(),
                summary: Some(narrator.text(game_conclusion_summary(conclusion))),
            });
            continue;
        }
        if !battle_record_event_is_meaningful(event) {
            continue;
        }
        if matches!(
            decision.source,
            PublicDecisionSource::Player {
                kind: PlayerDecisionKind::PerformFormation,
                ..
            }
        ) && decision.events.iter().any(|candidate| {
            matches!(
                (event, candidate),
                (
                    PublicGameEvent::FormationCommitted { cards, .. },
                    PublicGameEvent::PassiveCovered { cards: covered, .. },
                ) if cards == covered
            )
        }) {
            // 被動術式的覆蓋已由同一份公開牌面說明；避免在同一決策摘要重述。
            continue;
        }
        if let Some(summary) = decision_event_summary(&decision.source, event, labels) {
            if !summary.is_empty() {
                details.push(summary);
            }
            continue;
        }
        let (title, summary) = battle_event_presentation(
            event,
            narrator,
            decision.turn_player.as_ref(),
            labels,
            formation_names,
            vocabulary,
        );
        first_title.get_or_insert(title);
        if !summary.is_empty() {
            details.push(narrator.text(summary));
        }
    }

    let title = command_title(
        &decision.source,
        &decision.events,
        narrator,
        decision.turn_player.as_ref(),
        labels,
        formation_names,
        vocabulary,
    )
    .or_else(|| first_title.map(|title| narrator.text(title)));
    let mut entries = title
        .map(|title| WebBattleRecordEntry {
            id: decision.id.clone(),
            title,
            summary: (!details.is_empty()).then(|| details.join(" ")),
        })
        .into_iter()
        .collect::<Vec<_>>();
    entries.extend(terminal);
    entries
}

fn command_title(
    source: &PublicDecisionSource,
    events: &[PublicGameEvent],
    narrator: &BattleRecordNarrator,
    turn_player: Option<&PlayerId>,
    labels: &HashMap<CardInstanceId, String>,
    formation_names: &HashMap<String, String>,
    vocabulary: &PlayerVocabulary,
) -> Option<String> {
    let PublicDecisionSource::Player { player, kind } = source else {
        return None;
    };
    let verb = match kind {
        PlayerDecisionKind::PerformFormation => events
            .iter()
            .find_map(|event| match event {
                PublicGameEvent::PassiveCovered {
                    formation_id: Some(id),
                    ..
                } => Some(format!("覆蓋「{}」", formation_name(formation_names, id))),
                _ => None,
            })
            .or_else(|| {
                events.iter().find_map(|event| match event {
                    PublicGameEvent::FormationCommitted {
                        formation_id: Some(id),
                        ..
                    } => Some(format!("施展「{}」", formation_name(formation_names, id))),
                    _ => None,
                })
            })
            .unwrap_or_else(|| "施展陣法".to_string()),
        PlayerDecisionKind::AnswerChoice => events
            .iter()
            .find_map(|event| match event {
                PublicGameEvent::PouchPlaced {
                    owner,
                    card: Some(card),
                } => Some(format!(
                    "將{}放入{}的錦囊",
                    card_summary(card, labels),
                    owner.as_str()
                )),
                PublicGameEvent::Public(GameEvent::EarthRendingEnvironmentChosen {
                    environment,
                }) => Some(format!("選擇{}", element_name(*environment))),
                _ => None,
            })
            .unwrap_or_else(|| "作出選擇".to_string()),
        PlayerDecisionKind::ChooseInitialPouch => "選定初始錦囊".to_string(),
        PlayerDecisionKind::TriggerSecretStrategy => events
            .iter()
            .find_map(|event| match event {
                PublicGameEvent::Public(GameEvent::PouchRevealed { strategy, .. }) => {
                    Some(format!("發動秘計「{}」", secret_strategy_name(*strategy)))
                }
                _ => None,
            })
            .unwrap_or_else(|| "發動秘計".to_string()),
        PlayerDecisionKind::ChangeProfession => events
            .iter()
            .find_map(|event| match event {
                PublicGameEvent::Public(GameEvent::ProfessionChanged {
                    previous,
                    profession,
                    ..
                }) => Some(format!(
                    "由「{}」轉職為「{}」",
                    vocabulary.previous_profession(previous.as_ref()),
                    vocabulary.profession(profession)
                )),
                _ => None,
            })
            .unwrap_or_else(|| "改變職業".to_string()),
        PlayerDecisionKind::ActivateProfessionAbility => events
            .iter()
            .find_map(|event| match event {
                PublicGameEvent::Public(GameEvent::ProfessionAbilityActivated {
                    ability_id,
                    ..
                }) => Some(format!("發動「{}」", vocabulary.ability(ability_id))),
                _ => None,
            })
            .unwrap_or_else(|| "發動職業能力".to_string()),
        PlayerDecisionKind::UseSpiritSkill => events
            .iter()
            .find_map(|event| match event {
                PublicGameEvent::SpiritSkillUsed { skill, .. } => {
                    Some(format!("使用「{}」", spirit_skill_name(*skill)))
                }
                PublicGameEvent::Public(GameEvent::SpiritSkillUsed { skill, .. }) => {
                    Some(format!("使用「{}」", spirit_skill_name(*skill)))
                }
                _ => None,
            })
            .unwrap_or_else(|| "使用精靈技能".to_string()),
        PlayerDecisionKind::RetrievePreviousTurnDiscard => events
            .iter()
            .find_map(|event| match event {
                PublicGameEvent::Public(GameEvent::DiscardRetrieved {
                    previous_player,
                    card,
                    ..
                }) => Some(format!(
                    "取回 {} 的 {}",
                    narrator.player(Some(previous_player)),
                    card_summary(card, labels)
                )),
                _ => None,
            })
            .unwrap_or_else(|| "取回上回合棄牌".to_string()),
    };
    Some(format!(
        "{}{}",
        narrator.clause_subject(player, turn_player),
        narrator.text(verb)
    ))
}

/// 決策標題已命名動作時，摘要只補玩家作出決策時投入的公開資料或後果。
/// 此處使用事件攜帶的型別化欄位，不從已完成的句子刪除人名或動詞。
fn decision_event_summary(
    source: &PublicDecisionSource,
    event: &PublicGameEvent,
    labels: &HashMap<CardInstanceId, String>,
) -> Option<String> {
    let PublicDecisionSource::Player { kind, .. } = source else {
        return None;
    };
    match (kind, event) {
        (PlayerDecisionKind::ChooseInitialPouch, PublicGameEvent::InitialPouchChosen { .. }) => {
            Some(String::new())
        }
        (
            PlayerDecisionKind::PerformFormation,
            PublicGameEvent::FormationCommitted { cards, .. },
        ) => Some(format!("使用 {}。", card_refs_summary(cards, labels))),
        (PlayerDecisionKind::PerformFormation, PublicGameEvent::PassiveCovered { cards, .. }) => {
            Some(format!("使用 {}。", card_refs_summary(cards, labels)))
        }
        (
            PlayerDecisionKind::UseSpiritSkill,
            PublicGameEvent::SpiritSkillUsed {
                old_power,
                new_power,
                selected_card,
                declared_level,
                ..
            },
        ) => Some(format!(
            "靈力由 {} 變為 {}{}{}。",
            old_power,
            new_power,
            selected_card
                .map(|card| format!("，指定牌 {}", card_summary(&card, labels)))
                .unwrap_or_default(),
            declared_level
                .map(|level| format!("，宣告 {level} 級"))
                .unwrap_or_default(),
        )),
        (
            PlayerDecisionKind::TriggerSecretStrategy,
            PublicGameEvent::Public(GameEvent::PouchRevealed { .. }),
        ) => Some(String::new()),
        (PlayerDecisionKind::AnswerChoice, PublicGameEvent::PouchPlaced { card: Some(_), .. }) => {
            Some(String::new())
        }
        (
            PlayerDecisionKind::AnswerChoice,
            PublicGameEvent::Public(GameEvent::EarthRendingEnvironmentChosen { .. }),
        ) => Some(String::new()),
        (
            PlayerDecisionKind::ChangeProfession,
            PublicGameEvent::Public(GameEvent::ProfessionChanged { card_moves, .. }),
        ) => Some(if card_moves.is_empty() {
            String::new()
        } else {
            let cards = card_moves
                .iter()
                .map(|movement| movement.card)
                .collect::<Vec<_>>();
            format!("使用 {}。", cards_summary(&cards, labels))
        }),
        (
            PlayerDecisionKind::ActivateProfessionAbility,
            PublicGameEvent::Public(GameEvent::ProfessionAbilityActivated {
                prepared: Some(prepared),
                ..
            }),
        ) => Some(format!(
            "將牌 {} 準備為 {} {} 級。",
            card_summary(&prepared.card, labels),
            element_short_name(prepared.element),
            prepared.level
        )),
        (
            PlayerDecisionKind::ActivateProfessionAbility,
            PublicGameEvent::Public(GameEvent::ProfessionAbilityActivated { .. }),
        ) => Some(String::new()),
        (
            PlayerDecisionKind::RetrievePreviousTurnDiscard,
            PublicGameEvent::Public(GameEvent::DiscardRetrieved { hp_change, .. }),
        ) => Some(format!(
            "支付生命值（{} → {}）。",
            hp_change.old_hp(),
            hp_change.new_hp()
        )),
        _ => None,
    }
}

/// 戰局紀錄專用的句型。標準事件呈現仍保留完整主詞；只有這個投影接縫同時
/// 擁有型別化事件角色與回合玩家，才可選擇省略主詞的句子。
fn battle_event_presentation(
    event: &PublicGameEvent,
    narrator: &BattleRecordNarrator,
    turn_player: Option<&PlayerId>,
    labels: &HashMap<CardInstanceId, String>,
    formation_names: &HashMap<String, String>,
    vocabulary: &PlayerVocabulary,
) -> (String, String) {
    let action = |player: &PlayerId, predicate: String| {
        format!(
            "{}{}",
            narrator.clause_subject(player, turn_player),
            predicate
        )
    };
    let owner = |player: &PlayerId| narrator.player(Some(player));
    let possessor = |player: &PlayerId| narrator.possessive_player(player);

    match event {
        PublicGameEvent::InitialPouchChosen { player } => (
            "選擇錦囊".to_string(),
            action(player, "已完成錦囊選擇。".to_string()),
        ),
        PublicGameEvent::CardsDrawnForProfessionChoice { player, cards, .. } => (
            "職業能力抽牌".to_string(),
            action(
                player,
                format!("因職業能力抽取 {}。", card_refs_summary(cards, labels)),
            ),
        ),
        PublicGameEvent::PouchPlaced {
            owner: pouch_owner,
            card,
        } => (
            "覆蓋錦囊".to_string(),
            card.as_ref().map_or_else(
                || format!("{}獲得一個覆蓋錦囊。", owner(pouch_owner)),
                |card| {
                    format!(
                        "{}的錦囊為 {}。",
                        owner(pouch_owner),
                        card_summary(card, labels)
                    )
                },
            ),
        ),
        PublicGameEvent::FormationRequirementSet {
            player,
            virtual_card,
        } => (
            "陣法義務".to_string(),
            virtual_card.as_ref().map_or_else(
                || action(player, "必須在本回合完成指定陣法。".to_string()),
                |card| {
                    action(
                        player,
                        format!(
                            "建立了 {} {} 級虛擬牌。",
                            element_short_name(card.element),
                            card.level
                        ),
                    )
                },
            ),
        ),
        PublicGameEvent::FormationRequirementFulfilled {
            player,
            formation_id,
            virtual_card,
        } => (
            "陣法義務完成".to_string(),
            virtual_card.as_ref().map_or_else(
                || {
                    action(
                        player,
                        format!(
                            "完成「{}」。",
                            formation_name(formation_names, formation_id)
                        ),
                    )
                },
                |card| {
                    action(
                        player,
                        format!(
                            "以 {} {} 級虛擬牌完成「{}」。",
                            element_short_name(card.element),
                            card.level,
                            formation_name(formation_names, formation_id)
                        ),
                    )
                },
            ),
        ),
        PublicGameEvent::PassiveCovered {
            player,
            formation_id,
            cards,
            ..
        } => (
            "蓋牌".to_string(),
            formation_id.as_deref().map_or_else(
                || {
                    action(
                        player,
                        format!("蓋下 {}。", card_refs_summary(cards, labels)),
                    )
                },
                |formation_id| {
                    action(
                        player,
                        format!(
                            "蓋下「{}」，使用 {}。",
                            formation_name(formation_names, formation_id),
                            card_refs_summary(cards, labels)
                        ),
                    )
                },
            ),
        ),
        PublicGameEvent::FormationCommitted {
            player,
            formation_id,
            cards,
        } => (
            "施展陣法".to_string(),
            formation_id.as_deref().map_or_else(
                || {
                    action(
                        player,
                        format!("以 {} 施展陣法。", card_refs_summary(cards, labels)),
                    )
                },
                |formation_id| {
                    action(
                        player,
                        format!(
                            "以 {} 施展「{}」。",
                            card_refs_summary(cards, labels),
                            formation_name(formation_names, formation_id)
                        ),
                    )
                },
            ),
        ),
        PublicGameEvent::CardsDrawnForTurnDiscardChoice {
            player,
            drawn_cards,
            ..
        } => (
            "回合抽牌".to_string(),
            action(
                player,
                format!(
                    "進行回合抽牌，抽取 {}，需選擇一張捨棄。",
                    card_refs_summary(drawn_cards, labels)
                ),
            ),
        ),
        PublicGameEvent::TurnDrawResolved {
            player,
            discard,
            kept_cards,
        } => (
            "完成回合抽牌".to_string(),
            action(
                player,
                format!(
                    "捨棄 {}，保留 {}。",
                    card_summary(discard, labels),
                    card_refs_summary(kept_cards, labels)
                ),
            ),
        ),
        PublicGameEvent::HandInspected {
            viewer,
            target,
            cards,
        } => (
            "檢視手牌".to_string(),
            match cards {
                PublicCardRefs::Known(_) | PublicCardRefs::PartiallyKnown { .. } => action(
                    viewer,
                    format!(
                        "檢視{}{}手牌：{}。",
                        narrator.possessive_separator(target),
                        possessor(target),
                        card_refs_summary(cards, labels)
                    ),
                ),
                PublicCardRefs::Hidden { count } => action(
                    viewer,
                    format!(
                        "檢視了{}{} {} 張手牌。",
                        narrator.possessive_separator(target),
                        possessor(target),
                        count
                    ),
                ),
            },
        ),
        PublicGameEvent::SpiritSkillUsed {
            player,
            skill,
            old_power,
            new_power,
            selected_card,
            declared_level,
            ..
        } => (
            "使用精靈技能".to_string(),
            action(
                player,
                format!(
                    "使用「{}」，靈力由 {} 變為 {}{}{}。",
                    spirit_skill_name(*skill),
                    old_power,
                    new_power,
                    selected_card
                        .map(|card| format!("，指定牌 {}", card_summary(&card, labels)))
                        .unwrap_or_default(),
                    declared_level
                        .map(|level| format!("，宣告 {level} 級"))
                        .unwrap_or_default(),
                ),
            ),
        ),
        PublicGameEvent::SpiritLevelInterpreted {
            player,
            card,
            level,
            ..
        } => (
            "精靈改變等級".to_string(),
            card.map_or_else(
                || action(player, format!("指定一張手牌本回合視為 {} 級。", level)),
                |card| {
                    action(
                        player,
                        format!(
                            "指定牌 {} 本回合視為 {} 級。",
                            card_summary(&card, labels),
                            level
                        ),
                    )
                },
            ),
        ),
        PublicGameEvent::Public(game_event) => match game_event {
            GameEvent::PouchRevealed {
                player, strategy, ..
            } => (
                "觸發秘計".to_string(),
                action(
                    player,
                    format!("觸發「{}」。", secret_strategy_name(*strategy)),
                ),
            ),
            GameEvent::SpiritRevived { player, spirit, .. } => (
                "秘計‧還魂".to_string(),
                action(player, format!("召喚{}精靈。", spirit_name(*spirit))),
            ),
            GameEvent::TemporaryStarEffectGranted { effect } => (
                "秘計‧瞞天".to_string(),
                action(
                    &effect.player,
                    format!("暫時獲得{}效果。", star_name(effect.star)),
                ),
            ),
            GameEvent::ActionPassed { player, reason } => (
                "跳過行動".to_string(),
                action(
                    player,
                    format!(
                        "因{}而跳過行動。",
                        match reason {
                            PassActionReason::NoCardsInHand => "手中沒有牌",
                            PassActionReason::CannotActByStatus => "目前狀態無法行動",
                        }
                    ),
                ),
            ),
            GameEvent::ProfessionChanged {
                player,
                previous,
                profession,
                ..
            } => (
                "轉職".to_string(),
                action(
                    player,
                    format!(
                        "由{}轉職為{}。",
                        vocabulary.previous_profession(previous.as_ref()),
                        vocabulary.profession(profession)
                    ),
                ),
            ),
            GameEvent::ProfessionTransformed {
                player,
                previous,
                profession,
                reason,
                ..
            } => (
                "職業轉化".to_string(),
                action(
                    player,
                    format!(
                        "因「{}」由{}轉化為{}。",
                        vocabulary.reason(reason),
                        vocabulary.previous_profession(previous.as_ref()),
                        vocabulary.profession(profession)
                    ),
                ),
            ),
            GameEvent::ProfessionAbilityActivated {
                player,
                ability_id,
                prepared,
            } => (
                "發動職業能力".to_string(),
                prepared.as_ref().map_or_else(
                    || {
                        action(
                            player,
                            format!("發動「{}」。", vocabulary.ability(ability_id)),
                        )
                    },
                    |prepared| {
                        action(
                            player,
                            format!(
                                "發動「{}」，將牌 {} 準備為 {} {} 級。",
                                vocabulary.ability(ability_id),
                                card_summary(&prepared.card, labels),
                                element_short_name(prepared.element),
                                prepared.level
                            ),
                        )
                    },
                ),
            ),
            GameEvent::FormationCommitted {
                player,
                formation_id,
                cards,
                ..
            } => (
                "施展陣法".to_string(),
                action(
                    player,
                    format!(
                        "以 {} 施展「{}」。",
                        cards_summary(cards, labels),
                        formation_name(formation_names, formation_id)
                    ),
                ),
            ),
            GameEvent::CounterEffectEstablished {
                owner: effect_owner,
                effect_id,
            } => (
                "建立反制".to_string(),
                action(
                    effect_owner,
                    format!(
                        "建立了公開的「{}」效果。",
                        formation_name(formation_names, effect_id)
                    ),
                ),
            ),
            GameEvent::FormationRequirementSet { requirement } => (
                "陣法義務".to_string(),
                action(
                    &requirement.player,
                    "必須在本回合完成已準備的陣法。".to_string(),
                ),
            ),
            GameEvent::FormationRequirementFulfilled {
                player,
                formation_id,
                ..
            } => (
                "陣法義務完成".to_string(),
                action(
                    player,
                    format!(
                        "完成「{}」。",
                        formation_name(formation_names, formation_id)
                    ),
                ),
            ),
            GameEvent::TotemChanged {
                player,
                previous,
                totem,
                reason,
            } => (
                "圖騰變更".to_string(),
                action(player, totem_change_summary(*previous, *totem, *reason)),
            ),
            GameEvent::DragonSearchRevealed { player, card } => (
                "尋龍檢索".to_string(),
                action(player, format!("展示了牌 {}。", card_summary(card, labels))),
            ),
            GameEvent::SpiritSummoned {
                player,
                previous,
                spirit,
            } => (
                "召喚精靈".to_string(),
                previous.as_ref().map_or_else(
                    || {
                        action(
                            player,
                            format!("召喚{}精靈，靈力為 2。", spirit_name(*spirit)),
                        )
                    },
                    |previous| {
                        action(
                            player,
                            format!(
                                "以{}精靈取代{}精靈，靈力為 2。",
                                spirit_name(*spirit),
                                spirit_name(*previous)
                            ),
                        )
                    },
                ),
            ),
            GameEvent::SpiritSkillUsed {
                player,
                skill,
                old_power,
                new_power,
                ..
            } => (
                "使用精靈技能".to_string(),
                action(
                    player,
                    format!(
                        "使用「{}」，靈力由 {} 變為 {}。",
                        spirit_skill_name(*skill),
                        old_power,
                        new_power
                    ),
                ),
            ),
            GameEvent::SpiritLevelInterpreted {
                player,
                card,
                level,
                ..
            } => (
                "精靈改變等級".to_string(),
                action(
                    player,
                    format!(
                        "指定牌 {} 本回合視為 {} 級。",
                        card_summary(card, labels),
                        level
                    ),
                ),
            ),
            GameEvent::TurnDrawSkipped { player, reason } => (
                "略過抽牌".to_string(),
                action(
                    player,
                    format!(
                        "因{}而未抽牌。",
                        match reason {
                            TurnDrawSkipReason::HandLimitReached => "手牌已達上限",
                            TurnDrawSkipReason::CannotDrawByStatus => "目前狀態無法抽牌",
                        }
                    ),
                ),
            ),
            GameEvent::TurnDiscardChosen { player, discard } => (
                "捨棄".to_string(),
                action(
                    player,
                    format!("捨棄了 {}。", card_summary(discard, labels)),
                ),
            ),
            GameEvent::TurnDrawResolved {
                player,
                discard,
                kept_cards,
            } => (
                "完成回合抽牌".to_string(),
                action(
                    player,
                    format!(
                        "捨棄 {}，保留 {} 張牌。",
                        card_summary(discard, labels),
                        kept_cards.len()
                    ),
                ),
            ),
            GameEvent::HandInspected { viewer, target, .. } => (
                "檢視手牌".to_string(),
                action(
                    viewer,
                    format!(
                        "檢視了{}{}手牌。",
                        narrator.possessive_separator(target),
                        possessor(target)
                    ),
                ),
            ),
            GameEvent::DeckTopRevealed { player, card } => (
                "晴風".to_string(),
                action(
                    player,
                    format!("展示牌堆最上方的 {}。", cards_summary(&[*card], labels)),
                ),
            ),
            GameEvent::AttackResolved {
                attacker,
                target,
                formation_id,
                hp_changes,
                shield_change,
                elemental_context_update,
                ..
            } => {
                let hp_change = hp_changes
                    .iter()
                    .find(|resolved| matches!(&resolved.role, crate::domain::HpChangeRole::AttackDamage { target: damage_target } if damage_target == target))
                    .map(|resolved| &resolved.change);
                let result = shield_change.as_ref().map_or_else(
                    || {
                        let Some(hp_change) = hp_change else {
                            return "傷害在進入生命結算前被阻止。".to_string();
                        };
                        format!(
                            "生命值{} {} 點，剩餘 {}",
                            if hp_change.effective_delta() >= 0 {
                                "增加"
                            } else {
                                "減少"
                            },
                            hp_change.effective_delta().unsigned_abs(),
                            hp_change.new_hp()
                        )
                    },
                    |change| {
                        format!(
                            "{}防護罩{} {} 點，剩餘 {}",
                            possessor(target),
                            if change.delta >= 0 {
                                "增加"
                            } else {
                                "減少"
                            },
                            change.delta.unsigned_abs(),
                            change.new_value
                        )
                    },
                );
                (
                    "攻擊結算".to_string(),
                    format!(
                        "{}{}",
                        action(
                            attacker,
                            format!(
                                "以「{}」攻擊 {}，{}。",
                                formation_name(formation_names, formation_id),
                                owner(target),
                                result
                            ),
                        ),
                        attack_totem_summary(elemental_context_update.as_ref(), |player, text| {
                            action(player, text)
                        })
                    ),
                )
            }
            GameEvent::EchoCostPaid { player, .. } => (
                "支付迴響代價".to_string(),
                action(player, "捨棄一張牌並排定迴響。".to_string()),
            ),
            GameEvent::EchoDeclined { player, .. } => (
                "放棄迴響".to_string(),
                action(player, "選擇不觸發迴響。".to_string()),
            ),
            GameEvent::JianghuStateApplied { state } => (
                "江湖狀態生效".to_string(),
                action(
                    &state.owner,
                    format!("進入{}狀態。", jianghu_state_name(state.kind)),
                ),
            ),
            GameEvent::JianghuPoisonTicked {
                owner: poisoned,
                damage,
                remaining_turns,
                ..
            } => (
                "中毒".to_string(),
                action(
                    poisoned,
                    format!("因中毒扣除 {damage} 點生命，剩餘 {remaining_turns} 回合。"),
                ),
            ),
            GameEvent::JianghuDelayedDamageResolved {
                owner: delayed,
                hp_change,
                ..
            } => (
                "天外飛扇".to_string(),
                action(
                    delayed,
                    format!("行動後扣除 {} 點生命。", -hp_change.effective_delta()),
                ),
            ),
            GameEvent::ConfluenceCardObligationSet { obligation } => (
                "調律".to_string(),
                action(
                    &obligation.owner,
                    "取得的牌須於本回合依調律限制使用。".to_string(),
                ),
            ),
            GameEvent::ConfluenceCardObligationCleared { owner: cleared, .. } => (
                "調律完成".to_string(),
                action(cleared, "已完成調律牌義務。".to_string()),
            ),
            GameEvent::TimedEffectsReduced {
                source,
                target,
                reductions,
            } => (
                "淨火".to_string(),
                action(
                    source,
                    format!(
                        "使{}{} {} 個合格時效效果減少一回合或一層。",
                        narrator.possessive_separator(target),
                        possessor(target),
                        reductions.len()
                    ),
                ),
            ),
            GameEvent::FlowStateTriggered { player, .. } => (
                "流水觸發".to_string(),
                action(player, "消耗一層流水，使本回合抽牌＋１。".to_string()),
            ),
            GameEvent::FormationSuppressionSet { suppression } => (
                "裂土指定".to_string(),
                action(
                    &suppression.source,
                    format!(
                        "指定 {}陣法「{}」於下回合無效。",
                        possessor(&suppression.target),
                        formation_name(formation_names, &suppression.formation_id)
                    ),
                ),
            ),
            GameEvent::HandRevealed { player, cards } => (
                "展示手牌".to_string(),
                action(player, format!("展示了 {}。", cards_summary(cards, labels))),
            ),
            GameEvent::RingingMetalCardRevealed { selection } => (
                "鳴金檢索".to_string(),
                action(
                    &selection.player,
                    format!("展示了牌 {}。", card_summary(&selection.card, labels)),
                ),
            ),
            GameEvent::StarSummoned { player, star, .. } => (
                "召喚星辰".to_string(),
                action(player, format!("召喚了{}。", star_name(*star))),
            ),
            GameEvent::VoidReversionResolved {
                player,
                hp_change,
                broken_professions,
                retained_legendary_professions,
                ..
            } => (
                "虛空返璞".to_string(),
                action(
                    player,
                    format!(
                        "使隊伍生命值由 {} 降至 {}（扣除 {} 點），破除 {} 個職業，保留 {} 個低等級保護的傳說職業。",
                        hp_change.old_hp(),
                        hp_change.new_hp(),
                        -hp_change.effective_delta(),
                        broken_professions.len(),
                        retained_legendary_professions.len()
                    ),
                ),
            ),
            GameEvent::VoidSpiritShatteringResolved {
                player,
                spirit_changes,
                broken_spirits,
                hp_changes,
                ..
            } => (
                "虛空碎靈".to_string(),
                action(
                    player,
                    format!(
                        "使 {} 個精靈靈力下降、破除 {} 個精靈；{}。",
                        spirit_changes.len(),
                        broken_spirits.len(),
                        hp_changes
                            .iter()
                            .map(|change| format!(
                                "{} 生命值 {} → {}",
                                change.team().as_str(),
                                change.old_hp(),
                                change.new_hp()
                            ))
                            .collect::<Vec<_>>()
                            .join("、")
                    ),
                ),
            ),
            GameEvent::FiveStarAlignmentAchieved { player, .. } => (
                "五星連珠".to_string(),
                action(player, "完成五星連珠，所屬隊伍獲勝。".to_string()),
            ),
            GameEvent::KingYamaDecreeVictoryAchieved { player, .. } => (
                "閻王令".to_string(),
                action(player, "施展閻王令，所屬隊伍直接獲勝。".to_string()),
            ),
            GameEvent::EarthRendingPlayerAnswered { answer } => (
                "裂地崩山選擇".to_string(),
                action(
                    &answer.player,
                    if answer.protected {
                        "受神算保護。".to_string()
                    } else if answer.card.is_some() {
                        "選擇捨棄一張環行牌。".to_string()
                    } else {
                        "沒有環行牌並展示手牌。".to_string()
                    },
                ),
            ),
            _ => event_presentation_with_vocabulary(event, labels, formation_names, vocabulary),
        },
        _ => event_presentation_with_vocabulary(event, labels, formation_names, vocabulary),
    }
}

fn battle_record_event_is_meaningful(event: &PublicGameEvent) -> bool {
    match event {
        PublicGameEvent::DeckPrepared { .. }
        | PublicGameEvent::PlayerDeckPrepared { .. }
        | PublicGameEvent::CardsDealt { .. }
        | PublicGameEvent::ChoiceMade { .. }
        | PublicGameEvent::RandomnessRequested { .. }
        | PublicGameEvent::RandomnessResolved { .. } => false,
        PublicGameEvent::Public(event) => !matches!(
            event,
            GameEvent::TurnStarted { .. }
                | GameEvent::GamePreparationStarted { .. }
                | GameEvent::ActionStarted { .. }
                | GameEvent::FormationCardsDiscarded { .. }
                | GameEvent::ChoiceMade { .. }
                | GameEvent::RandomnessRequested { .. }
                | GameEvent::RandomnessResolved { .. }
                | GameEvent::TurnEnded { .. }
                | GameEvent::FormationPerformed { .. }
                | GameEvent::FormationMatchOptionDeclared { .. }
                | GameEvent::VoidStarBreakingCompleted { .. }
                | GameEvent::EchoResolutionStarted { .. }
                | GameEvent::EchoResolutionCompleted { .. }
                | GameEvent::RingingMetalCompleted { .. }
                | GameEvent::DragonSearchCompleted { card: Some(_), .. }
                | GameEvent::PlantEarthResolutionStarted { .. }
                | GameEvent::PlantEarthResolutionCompleted { .. }
                | GameEvent::EarthRendingStarted { .. }
                | GameEvent::EarthRendingCompleted { .. }
                | GameEvent::RustedForestStarted { .. }
                | GameEvent::RustedForestDeckProcessed { .. }
                | GameEvent::RustedForestCompleted { .. }
        ),
        _ => true,
    }
}

struct BattleRecordNarrator {
    player_labels: HashMap<String, String>,
    team_labels: HashMap<String, String>,
}

impl BattleRecordNarrator {
    fn new(state: &GameState, perspective: Option<PlayerId>) -> Self {
        let perspective_team = perspective.as_ref().and_then(|player| {
            state
                .players
                .iter()
                .find(|entry| &entry.id == player)
                .map(|entry| &entry.team)
        });
        let first_team = state.turn_order.first().and_then(|first| {
            state
                .players
                .iter()
                .find(|entry| &entry.id == first)
                .map(|entry| &entry.team)
        });
        let mut player_labels = HashMap::new();
        for player in &state.players {
            player_labels.insert(
                player.id.as_str().to_string(),
                if perspective.as_ref() == Some(&player.id) {
                    "你".to_string()
                } else {
                    player.id.as_str().to_string()
                },
            );
        }
        let mut team_labels = HashMap::new();
        for team in &state.hp {
            let label = match perspective_team {
                Some(own) if own == &team.team => "我方",
                Some(_) => "對方",
                None if first_team == Some(&team.team) => "先手方",
                None => "後手方",
            };
            team_labels.insert(team.team.as_str().to_string(), label.to_string());
        }
        Self {
            player_labels,
            team_labels,
        }
    }

    fn player(&self, player: Option<&PlayerId>) -> String {
        player
            .and_then(|player| self.player_labels.get(player.as_str()))
            .cloned()
            .unwrap_or_else(|| "未知玩家".to_string())
    }

    /// 所有格不把「你」拆成「你 的」，同時保留其他玩家顯示名稱的可讀空格。
    fn possessive_player(&self, player: &PlayerId) -> String {
        let label = self.player(Some(player));
        if label == "你" {
            "你的".to_string()
        } else {
            format!("{label} 的")
        }
    }

    fn possessive_separator(&self, player: &PlayerId) -> &'static str {
        (self.player(Some(player)) != "你")
            .then_some(" ")
            .unwrap_or("")
    }

    /// 回合組標題已標示回合玩家，僅該玩家作為句子的主詞時才可省略。
    fn clause_subject(&self, player: &PlayerId, turn_player: Option<&PlayerId>) -> String {
        if turn_player == Some(player) {
            String::new()
        } else {
            self.player(Some(player))
        }
    }

    fn text(&self, text: String) -> String {
        let mut team_labels = self.team_labels.iter().collect::<Vec<_>>();
        team_labels.sort_by_key(|(id, _)| std::cmp::Reverse(id.len()));
        let text = team_labels
            .into_iter()
            .fold(text, |text, (id, label)| text.replace(id, label));
        let mut player_labels = self.player_labels.iter().collect::<Vec<_>>();
        player_labels.sort_by_key(|(id, _)| std::cmp::Reverse(id.len()));
        player_labels
            .into_iter()
            .fold(text, |text, (id, label)| text.replace(id, label))
    }
}

fn enabled_rule_modules_summary(enabled: &[RuleModuleId]) -> String {
    let mut names = vec!["基礎規則"];
    names.extend(enabled.iter().map(|module| match module.as_str() {
        crate::domain::STAR_MODULE_ID => "星辰圖記規則",
        crate::domain::FIVE_DIRECTIONS_LEGEND_MODULE_ID => "五方傳說規則",
        crate::domain::HERO_SCHOOLS_MODULE_ID => "英雄學派規則",
        crate::domain::SPIRIT_MODULE_ID => "精靈規則",
        crate::domain::POUCH_MODULE_ID => "錦囊規則",
        crate::domain::ECHO_MODULE_ID => "迴響規則",
        crate::domain::TRIBULATION_MODULE_ID => "天劫規則",
        crate::domain::SUPER_DUAL_SCHOOLS_MODULE_ID => "超級雙學派規則",
        crate::domain::JIANGHU_MODULE_ID => "江湖規則",
        crate::domain::CONFLUENCE_GENERATION_MODULE_ID => "匯流世代規則",
        crate::domain::DARK_GLIMMER_MODULE_ID => "黑暗微光規則",
        crate::domain::TOTEM_FORMATION_MODULE_ID => "圖騰法陣規則",
        _ => "選用規則",
    }));
    names.join("、")
}

fn game_conclusion_summary(conclusion: &crate::domain::GameConclusion) -> String {
    let outcome = match &conclusion.outcome {
        crate::domain::GameOutcome::Winner(team) => format!("{}獲勝", team.as_str()),
        crate::domain::GameOutcome::Draw => "平局".to_string(),
    };
    let causes = conclusion
        .causes
        .iter()
        .map(|cause| match cause {
            crate::domain::GameEndCause::TeamHpDepleted { teams } => format!(
                "{}生命值歸零",
                teams
                    .iter()
                    .map(|team| team.as_str())
                    .collect::<Vec<_>>()
                    .join("、"),
            ),
            crate::domain::GameEndCause::DirectVictory { team, .. } => {
                format!("{}達成特殊勝利條件", team.as_str())
            }
            crate::domain::GameEndCause::RoomTimeExpired { teams } => format!(
                "{}操作逾時",
                teams
                    .iter()
                    .map(|team| team.as_str())
                    .collect::<Vec<_>>()
                    .join("、"),
            ),
        })
        .collect::<Vec<_>>()
        .join("；");
    format!("{}：{}。", outcome, causes)
}

/// 穩定規則識別轉換為面向玩家語言的唯一邊界。標準事件特意保留識別碼以供
/// 確定性回放。
struct PlayerVocabulary {
    professions: HashMap<ProfessionId, String>,
}

impl PlayerVocabulary {
    #[cfg(test)]
    fn for_modules(enabled_modules: &[RuleModuleId]) -> Self {
        Self::for_version(enabled_modules, crate::domain::RuleVersion::default())
    }
    fn for_version(enabled_modules: &[RuleModuleId], version: crate::domain::RuleVersion) -> Self {
        Self {
            professions: crate::rules::profession::catalog_for_version(enabled_modules, version)
                .into_iter()
                .map(|profession| (profession.id, profession.name.to_string()))
                .collect(),
        }
    }

    #[cfg(test)]
    fn all_official() -> Self {
        Self::for_modules(
            &[
                crate::domain::HERO_SCHOOLS_MODULE_ID,
                crate::domain::JIANGHU_MODULE_ID,
                crate::domain::CONFLUENCE_GENERATION_MODULE_ID,
                crate::domain::DARK_GLIMMER_MODULE_ID,
            ]
            .into_iter()
            .map(RuleModuleId::new)
            .collect::<Vec<_>>(),
        )
    }

    fn profession(&self, profession: &ProfessionId) -> String {
        self.professions
            .get(profession)
            .cloned()
            .unwrap_or_else(|| "未知職業".to_string())
    }

    fn previous_profession(&self, profession: Option<&ProfessionId>) -> String {
        profession.map_or_else(
            || "無職業".to_string(),
            |profession| self.profession(profession),
        )
    }

    fn ability(&self, id: &str) -> &'static str {
        match id {
            "dual:backlight" => "逆光",
            "dual:no-thought" => "無想",
            "dual:reverse-generation" => "逆生",
            "dual:illusion-walk" => "幻行術",
            "dual:illusion-research" => "幻術法研",
            "confluence:meteor-water" => "流星點水",
            "shadow-cut" => "影切",
            "meditation" => "冥思",
            "revelation" => "啟示",
            "illusion" => "幻術",
            "phantasm" => "幻朧",
            "hero:physical-damage-resistance" => "卸勁",
            "hero:weapon-proficiency" => "武器專精",
            "hero:defense-proficiency" => "防禦專精",
            "hero:countershock-proficiency" => "反震專精",
            "hero:weapon-mastery" => "武器精研",
            "hero:shock-burst-proficiency" => "震暴專精",
            "hero:metal-resistance" => "金行抗性",
            "hero:battle-soul" => "戰魄",
            "hero:seeker-discount" => "尋道術",
            "hero:generating-formation-proficiency" => "生陣專精",
            "hero:overcoming-formation-proficiency" => "剋陣專精",
            "hero:return-to-origin-proficiency" => "歸元專精",
            "hero:five-elements-cycle-proficiency" => "五行輪迴專精",
            "hero:wood-resistance" => "木行抗性",
            "hero:spell-protection" => "道源",
            "hero:illusion" => "幻術",
            "hero:seal-proficiency" => "封印專精",
            "hero:illusion-refinement" => "幻術精研",
            "hero:barrier-proficiency" => "氣壁專精",
            "hero:phantasm" => "幻朧",
            "hero:water-resistance" => "水行抗性",
            "hero:triple-element-proficiency" => "五行三張攻擊專精",
            "hero:radiance-proficiency" => "光芒專精",
            "hero:five-streams-unite-proficiency" => "五流歸一專精",
            "hero:fire-resistance" => "火行抗性",
            "hero:arcane-essence" => "法粹",
            "hero:windwalking" => "風行術",
            "hero:metamorphosis-proficiency" => "幻化專精",
            "hero:shadow-cut" => "影切",
            "hero:chaos-proficiency" => "混沌專精",
            "hero:earth-resistance" => "土行抗性",
            "hero:shadow-escape" => "影遁",
            "hero:choice" => "抉擇",
            "hero:breakthrough" => "突破",
            "hero:immortal-draw-bonus" => "仙術",
            "hero:meditation" => "冥思",
            "hero:sacred-art" => "聖術",
            "hero:revelation" => "啟示",
            "jianghu:heavenly-yang-aura" => "天陽罡",
            "jianghu:blazing-yang-art" => "烈陽訣",
            "jianghu:pure-yang-force" => "純陽勁",
            "jianghu:divine-yang-aura" => "神陽罡",
            "jianghu:dancing-yang-art" => "舞陽訣",
            "jianghu:extreme-yang-force" => "極陽勁",
            "jianghu:azure-cloud-step" => "青雲步",
            "jianghu:righteous-spirit" => "浩然正氣",
            "jianghu:meteor-step" => "流星步",
            "jianghu:poison-mastery" => "毒絕",
            "confluence:tuning" => "調律",
            "confluence:string-changing" => "易弦",
            "confluence:heavenly-resonance" => "天響",
            "confluence:living-dao" => "道法心生",
            "confluence:clear-wind" => "晴風",
            "confluence:tailwind" => "順風",
            "confluence:void-seeking" => "虛空追尋",
            "confluence:void-destruction" => "虛空破滅",
            "confluence:void-realm" => "虛空境界",
            "dark:dark-walking" => "暗行",
            "dark:dark-spirit" => "暗靈",
            "dark:dark-realm" => "暗境",
            "dark:berserk-shadow" => "狂影",
            "dark:demon-spirit-possession" => "魔靈附體",
            "dark:demon-spirit-revival" => "魔靈復甦",
            _ => "未知能力",
        }
    }

    fn limited_use(&self, key: &str) -> &'static str {
        match key {
            "confluence:heavenly-resonance" => "天響",
            "confluence:imprisoning-array" => "禁錮法陣",
            "confluence:tailwind" => "順風",
            "confluence:void-realm" => "虛空境界",
            _ => "未知能力",
        }
    }

    fn reason(&self, id: &str) -> &'static str {
        match id {
            "pouch:dark-crossing" => "暗渡",
            "confluence:void-seeking" => "虛空追尋",
            "dark:dark-walking" => "暗行",
            _ => "未知原因",
        }
    }
}

#[derive(Serialize, PartialEq, Eq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum WebPlayableAction {
    PerformFormation {
        command_role: crate::rules::MainPhaseCommandRole,
        id: String,
        name: String,
        category: WebFormationCategory,
        detail: Option<PlayerFacingActionDetail>,
        cards: Vec<CardInstanceId>,
        star_substitution: Option<WebStarElementSubstitution>,
        match_option: Option<WebFormationMatchOption>,
    },
    ChangeProfession {
        command_role: crate::rules::MainPhaseCommandRole,
        id: String,
        name: String,
        detail: Option<PlayerFacingActionDetail>,
        cards: Vec<CardInstanceId>,
    },
    ActivateProfessionAbility {
        command_role: crate::rules::MainPhaseCommandRole,
        id: String,
        name: String,
        detail: Option<PlayerFacingActionDetail>,
        cards: Vec<CardInstanceId>,
        target_card: Option<CardInstanceId>,
        declared_element: Option<String>,
        declared_level: Option<u32>,
        input_requirement: Option<crate::rules::ActionInputRequirement>,
    },
    UseSpiritSkill {
        command_role: crate::rules::MainPhaseCommandRole,
        id: String,
        name: String,
        detail: Option<PlayerFacingActionDetail>,
        cards: Vec<CardInstanceId>,
        selected_card: Option<CardInstanceId>,
        declared_level: Option<u32>,
    },
    TriggerSecretStrategy {
        command_role: crate::rules::MainPhaseCommandRole,
        option: WebSecretStrategyOption,
    },
    RetrievePreviousTurnDiscard {
        command_role: crate::rules::MainPhaseCommandRole,
        detail: Option<PlayerFacingActionDetail>,
    },
    Pass {
        command_role: crate::rules::MainPhaseCommandRole,
        detail: Option<PlayerFacingActionDetail>,
        reason: PassActionReason,
    },
}

#[derive(Serialize, PartialEq, Eq)]
enum WebFormationCategory {
    Attack,
    Spell,
}

impl From<FormationCategory> for WebFormationCategory {
    fn from(category: FormationCategory) -> Self {
        match category {
            FormationCategory::Attack => Self::Attack,
            FormationCategory::Spell => Self::Spell,
        }
    }
}

#[cfg(test)]
fn event_presentation(
    event: &PublicGameEvent,
    labels: &HashMap<CardInstanceId, String>,
    formation_names: &HashMap<String, String>,
) -> (String, String) {
    event_presentation_with_vocabulary(
        event,
        labels,
        formation_names,
        &PlayerVocabulary::all_official(),
    )
}

fn event_presentation_with_vocabulary(
    event: &PublicGameEvent,
    labels: &HashMap<CardInstanceId, String>,
    formation_names: &HashMap<String, String>,
    vocabulary: &PlayerVocabulary,
) -> (String, String) {
    match event {
        PublicGameEvent::GamePreparationStarted => {
            ("錦囊準備".to_string(), "玩家開始選擇初始錦囊。".to_string())
        }
        PublicGameEvent::InitialPouchChosen { player } => (
            "選擇錦囊".to_string(),
            format!("{} 已完成錦囊選擇。", player.as_str()),
        ),
        PublicGameEvent::InitialPouchSelectionCompleted => (
            "錦囊選擇完成".to_string(),
            "所有玩家已完成初始錦囊選擇，正在洗牌。".to_string(),
        ),
        PublicGameEvent::PouchPlaced { owner, card } => (
            "覆蓋錦囊".to_string(),
            card.map_or_else(
                || format!("{} 獲得一個覆蓋錦囊。", owner.as_str()),
                |card| {
                    format!(
                        "{} 的錦囊為 {}。",
                        owner.as_str(),
                        card_summary(&card, labels)
                    )
                },
            ),
        ),
        PublicGameEvent::CardsDealt { player, cards } => (
            "初始發牌".to_string(),
            format!(
                "{} 收到 {}。",
                player.as_str(),
                card_refs_summary(cards, labels)
            ),
        ),
        PublicGameEvent::CardsDrawnForProfessionChoice {
            player,
            ability_id: _,
            cards,
        } => (
            "職業能力抽牌".to_string(),
            format!(
                "{} 因職業能力抽取 {}。",
                player.as_str(),
                card_refs_summary(cards, labels)
            ),
        ),
        PublicGameEvent::FormationRequirementSet {
            player,
            virtual_card,
        } => (
            "陣法義務".to_string(),
            virtual_card.as_ref().map_or_else(
                || format!("{} 必須在本回合完成指定陣法。", player.as_str()),
                |card| {
                    format!(
                        "{} 建立了 {} {} 級虛擬牌。",
                        player.as_str(),
                        element_short_name(card.element),
                        card.level
                    )
                },
            ),
        ),
        PublicGameEvent::FormationRequirementFulfilled {
            player,
            formation_id,
            virtual_card,
        } => (
            "陣法義務完成".to_string(),
            virtual_card.as_ref().map_or_else(
                || formation_requirement_fulfillment_summary(player, formation_id, formation_names),
                |card| {
                    format!(
                        "{} 以 {} {} 級虛擬牌完成「{}」。",
                        player.as_str(),
                        element_short_name(card.element),
                        card.level,
                        formation_name(formation_names, formation_id)
                    )
                },
            ),
        ),
        PublicGameEvent::DeckPrepared { deck } => (
            "準備牌庫".to_string(),
            format!("已準備 {}。", card_refs_summary(deck, labels)),
        ),
        PublicGameEvent::PlayerDeckPrepared { player, deck } => (
            "準備個人牌庫".to_string(),
            format!(
                "{} 已準備 {}。",
                player.as_str(),
                card_refs_summary(deck, labels)
            ),
        ),
        PublicGameEvent::Public(event) => {
            game_event_presentation_with_vocabulary(event, labels, formation_names, vocabulary)
        }
        PublicGameEvent::PassiveCovered {
            player,
            formation_id,
            cards,
            star_substitution: _,
        } => (
            "蓋牌".to_string(),
            formation_id.as_deref().map_or_else(
                || {
                    format!(
                        "{} 蓋下了 {}。",
                        player.as_str(),
                        card_refs_summary(cards, labels)
                    )
                },
                |formation_id| {
                    format!(
                        "{} 蓋下「{}」，使用 {}。",
                        player.as_str(),
                        formation_name(formation_names, formation_id),
                        card_refs_summary(cards, labels)
                    )
                },
            ),
        ),
        PublicGameEvent::FormationCommitted {
            player,
            formation_id,
            cards,
        } => (
            "施展陣法".to_string(),
            formation_id.as_deref().map_or_else(
                || {
                    format!(
                        "{} 以 {} 施展陣法。",
                        player.as_str(),
                        card_refs_summary(cards, labels),
                    )
                },
                |formation_id| {
                    format!(
                        "{} 以 {} 施展「{}」。",
                        player.as_str(),
                        card_refs_summary(cards, labels),
                        formation_name(formation_names, formation_id),
                    )
                },
            ),
        ),
        PublicGameEvent::CardsDrawnForTurnDiscardChoice {
            player,
            drawn_cards,
            ..
        } => (
            "回合抽牌".to_string(),
            format!(
                "{} 進行回合抽牌，抽取 {}，需選擇一張捨棄。",
                player.as_str(),
                card_refs_summary(drawn_cards, labels)
            ),
        ),
        PublicGameEvent::TurnDrawResolved {
            player,
            discard,
            kept_cards,
        } => (
            "完成回合抽牌".to_string(),
            format!(
                "{} 捨棄 {}，保留 {}。",
                player.as_str(),
                card_summary(discard, labels),
                card_refs_summary(kept_cards, labels)
            ),
        ),
        PublicGameEvent::ChoiceRequested { choice } => (
            "等待選擇".to_string(),
            public_choice_requirement(choice).map_or_else(
                || "等待作出選擇。".to_string(),
                |requirement| {
                    format!(
                        "接著由{}{}。",
                        public_choice_player(choice).as_str(),
                        requirement
                    )
                },
            ),
        ),
        PublicGameEvent::ChoiceMade { player } => (
            "效果選擇".to_string(),
            format!("{} 已完成效果選擇。", player.as_str()),
        ),
        PublicGameEvent::RandomnessRequested {
            card_count,
            operation,
            ..
        } => (
            "等待洗牌".to_string(),
            match operation {
                crate::public_view::PublicRandomnessOperation::DeckShuffle => {
                    format!("正在洗牌組中的 {card_count} 張牌。")
                }
                crate::public_view::PublicRandomnessOperation::DiscardShuffle => {
                    format!("正在洗棄牌堆的 {card_count} 張牌並放回牌組。")
                }
            },
        ),
        PublicGameEvent::RandomnessResolved {
            card_count,
            operation,
            ..
        } => (
            "完成洗牌".to_string(),
            match operation {
                crate::public_view::PublicRandomnessOperation::DeckShuffle => {
                    format!("已洗牌組中的 {card_count} 張牌。")
                }
                crate::public_view::PublicRandomnessOperation::DiscardShuffle => {
                    format!("已洗棄牌堆的 {card_count} 張牌並放回牌組。")
                }
            },
        ),
        PublicGameEvent::HandInspected {
            viewer,
            target,
            cards,
        } => (
            "檢視手牌".to_string(),
            match cards {
                PublicCardRefs::Known(_) => format!(
                    "{} 檢視 {} 的手牌：{}。",
                    viewer.as_str(),
                    target.as_str(),
                    card_refs_summary(cards, labels)
                ),
                PublicCardRefs::Hidden { count } => format!(
                    "{} 檢視了 {} 的 {} 張手牌。",
                    viewer.as_str(),
                    target.as_str(),
                    count
                ),
                PublicCardRefs::PartiallyKnown { .. } => format!(
                    "{} 檢視 {} 的手牌：{}。",
                    viewer.as_str(),
                    target.as_str(),
                    card_refs_summary(cards, labels)
                ),
            },
        ),
        PublicGameEvent::SpiritSkillUsed {
            player,
            skill,
            old_power,
            new_power,
            selected_card,
            declared_level,
            ..
        } => (
            "使用精靈技能".to_string(),
            format!(
                "{} 使用「{}」，靈力由 {} 變為 {}{}{}。",
                player.as_str(),
                spirit_skill_name(*skill),
                old_power,
                new_power,
                selected_card
                    .map(|card| format!("，指定牌 {}", card_summary(&card, labels)))
                    .unwrap_or_default(),
                declared_level
                    .map(|level| format!("，宣告 {level} 級"))
                    .unwrap_or_default(),
            ),
        ),
        PublicGameEvent::SpiritLevelInterpreted {
            player,
            card,
            level,
            ..
        } => (
            "精靈改變等級".to_string(),
            card.map_or_else(
                || format!("{} 指定一張手牌本回合視為 {} 級。", player.as_str(), level),
                |card| {
                    format!(
                        "{} 指定牌 {} 本回合視為 {} 級。",
                        player.as_str(),
                        card_summary(&card, labels),
                        level
                    )
                },
            ),
        ),
        PublicGameEvent::CardsMoved { cards } => {
            ("卡牌移動".to_string(), card_movement_summary(cards, labels))
        }
    }
}

/// 只有已有具體句型的公開要求才附上選擇者；其餘統一呈現等待提示。
fn public_choice_requirement(
    choice: &crate::public_view::PublicPendingChoice,
) -> Option<&'static str> {
    use crate::public_view::PublicPendingChoicePresentation as Choice;
    match choice {
        crate::public_view::PublicPendingChoice::Hidden { .. } => None,
        crate::public_view::PublicPendingChoice::Visible { reason, .. } => match reason {
            Choice::TurnDrawDiscard => Some("選擇一張牌捨棄"),
            Choice::EarthRendingEnvironment => Some("選擇環境"),
            Choice::SouthSpiritArrayElement => Some("選擇南靈陣的攻擊屬性"),
            Choice::CentralSpiritArrayCard => Some("選擇下家的一張手牌加入手牌"),
            Choice::DragonSearchDeckCard => Some("選擇尋龍檢索的牌，或放棄檢索"),
            Choice::EarthRendingCard => Some("選擇一張手牌，或翻開手牌"),
            Choice::Chain => Some("選擇錦囊與是否觸發秘計"),
            Choice::SheepStealing => Some("選擇要交換的牌"),
            Choice::EchoCost { .. } => Some("決定是否支付迴響代價"),
            _ => None,
        },
    }
}

fn public_choice_player(choice: &crate::public_view::PublicPendingChoice) -> &PlayerId {
    match choice {
        crate::public_view::PublicPendingChoice::Visible { player, .. }
        | crate::public_view::PublicPendingChoice::Hidden { player, .. } => player,
    }
}

/// 回合抽牌事件已公開同一玩家必須捨棄一張牌；緊接的同型選擇不再重述。
/// 任一 ChoiceRequested 都會消耗這個最近前文，避免跨越另一個選擇誤吞後續流程。
fn consumes_announced_turn_draw_choice(
    event: &PublicGameEvent,
    announced_for: &mut Option<PlayerId>,
) -> bool {
    match event {
        PublicGameEvent::CardsDrawnForTurnDiscardChoice { player, .. } => {
            *announced_for = Some(player.clone());
            false
        }
        PublicGameEvent::ChoiceRequested { choice } => {
            let suppress = announced_for.as_ref() == Some(public_choice_player(choice))
                && matches!(
                    choice,
                    crate::public_view::PublicPendingChoice::Visible {
                        reason: PublicPendingChoicePresentation::TurnDrawDiscard,
                        ..
                    } | crate::public_view::PublicPendingChoice::Hidden {
                        reason: PublicPendingChoicePresentation::TurnDrawDiscard,
                        ..
                    }
                );
            *announced_for = None;
            suppress
        }
        _ => false,
    }
}

#[cfg(test)]
fn game_event_presentation(
    event: &GameEvent,
    labels: &HashMap<CardInstanceId, String>,
    formation_names: &HashMap<String, String>,
) -> (String, String) {
    game_event_presentation_with_vocabulary(
        event,
        labels,
        formation_names,
        &PlayerVocabulary::all_official(),
    )
}

fn game_event_presentation_with_vocabulary(
    event: &GameEvent,
    labels: &HashMap<CardInstanceId, String>,
    formation_names: &HashMap<String, String>,
    vocabulary: &PlayerVocabulary,
) -> (String, String) {
    match event {
        GameEvent::GamePreparationStarted { .. } => {
            ("錦囊準備".to_string(), "玩家開始選擇初始錦囊。".to_string())
        }
        GameEvent::InitialPouchChosen { player, .. } => (
            "選擇錦囊".to_string(),
            format!("{} 已選擇初始錦囊。", player.as_str()),
        ),
        GameEvent::InitialPouchSelectionCompleted => (
            "錦囊選擇完成".to_string(),
            "所有玩家已完成初始錦囊選擇，正在洗牌。".to_string(),
        ),
        GameEvent::GamePreparationCompleted => (
            "準備完成".to_string(),
            "錦囊、洗牌與初始發牌已完成。".to_string(),
        ),
        GameEvent::PouchPlaced { owner, .. } => (
            "覆蓋錦囊".to_string(),
            format!("{} 獲得一個錦囊。", owner.as_str()),
        ),
        GameEvent::PouchRevealed {
            player, strategy, ..
        } => (
            "觸發秘計".to_string(),
            format!(
                "{} 觸發「{}」。",
                player.as_str(),
                secret_strategy_name(*strategy)
            ),
        ),
        GameEvent::PouchConsumed { card, .. } => (
            "錦囊捨棄".to_string(),
            format!("捨棄了 {}。", card_summary(card, labels)),
        ),
        GameEvent::PouchLevelBonusGranted { bonus } => (
            "秘計‧偷梁".to_string(),
            format!("{} 的既有手牌等級提升。", bonus.player.as_str()),
        ),
        GameEvent::TemporaryStarEffectGranted { effect } => (
            "秘計‧瞞天".to_string(),
            format!(
                "{} 暫時獲得{}效果。",
                effect.player.as_str(),
                star_name(effect.star)
            ),
        ),
        GameEvent::SpiritRevived { player, spirit, .. } => (
            "秘計‧還魂".to_string(),
            format!("{} 召喚{}精靈。", player.as_str(), spirit_name(*spirit)),
        ),
        GameEvent::DeckPrepared { deck_order } => (
            "準備牌庫".to_string(),
            format!("已準備 {} 張牌。", deck_order.len()),
        ),
        GameEvent::PlayerDeckPrepared { player, deck_order } => (
            "準備個人牌庫".to_string(),
            format!("{} 已準備 {} 張牌。", player.as_str(), deck_order.len()),
        ),
        GameEvent::CardsDealt { player, cards } => (
            "初始發牌".to_string(),
            format!("{} 收到 {} 張牌。", player.as_str(), cards.len()),
        ),
        GameEvent::TurnStarted {
            player,
            turn_number,
        } if *turn_number == 1 => (
            "對局開始".to_string(),
            format!("已完成洗牌與發牌，{} 先手。", player.as_str()),
        ),
        GameEvent::TurnStarted {
            player,
            turn_number,
        } => (
            "回合開始".to_string(),
            format!("第 {turn_number} 回合由 {} 行動。", player.as_str()),
        ),
        GameEvent::ActionStarted { player } => (
            "進入行動".to_string(),
            format!("{} 開始處理本回合的行動。", player.as_str()),
        ),
        GameEvent::ActionPassed { player, reason } => (
            "跳過行動".to_string(),
            format!(
                "{} 因{}而跳過行動。",
                player.as_str(),
                match reason {
                    PassActionReason::NoCardsInHand => "手中沒有牌",
                    PassActionReason::CannotActByStatus => "目前狀態無法行動",
                }
            ),
        ),
        GameEvent::ProfessionChanged {
            player,
            previous,
            profession,
            ..
        } => (
            "轉職".to_string(),
            format!(
                "{} 由{}轉職為{}。",
                player.as_str(),
                vocabulary.previous_profession(previous.as_ref()),
                vocabulary.profession(profession)
            ),
        ),
        GameEvent::ProfessionTransformed {
            player,
            previous,
            profession,
            reason,
            ..
        } => (
            "職業轉化".to_string(),
            format!(
                "{} 因「{}」由{}轉化為{}。",
                player.as_str(),
                vocabulary.reason(reason),
                vocabulary.previous_profession(previous.as_ref()),
                vocabulary.profession(profession)
            ),
        ),
        GameEvent::ProfessionBroken { player, profession } => (
            "職業破除".to_string(),
            format!(
                "{} 的{}已被破除。",
                player.as_str(),
                vocabulary.profession(profession)
            ),
        ),
        GameEvent::ProfessionAbilityActivated {
            player,
            ability_id,
            prepared,
        } => (
            "發動職業能力".to_string(),
            prepared.as_ref().map_or_else(
                || {
                    format!(
                        "{} 發動了「{}」。",
                        player.as_str(),
                        vocabulary.ability(ability_id)
                    )
                },
                |prepared| {
                    format!(
                        "{} 發動「{}」，將牌 {} 準備為 {} {} 級。",
                        player.as_str(),
                        vocabulary.ability(ability_id),
                        card_summary(&prepared.card, labels),
                        element_short_name(prepared.element),
                        prepared.level
                    )
                },
            ),
        ),
        GameEvent::FormationRequirementSet { requirement } => (
            "陣法義務".to_string(),
            format!(
                "{} 必須在本回合完成已準備的陣法。",
                requirement.player.as_str()
            ),
        ),
        GameEvent::FormationRequirementFulfilled {
            player,
            formation_id,
            ..
        } => (
            "陣法義務完成".to_string(),
            formation_requirement_fulfillment_summary(player, formation_id, formation_names),
        ),
        GameEvent::TotemChanged {
            player,
            previous,
            totem,
            reason,
        } => (
            "圖騰變更".to_string(),
            format!(
                "{} {}",
                player.as_str(),
                totem_change_summary(*previous, *totem, *reason)
            ),
        ),
        GameEvent::DragonSearchRevealed { player, card } => (
            "尋龍檢索".to_string(),
            format!(
                "{} 展示了牌 {}。",
                player.as_str(),
                card_summary(card, labels)
            ),
        ),
        GameEvent::DragonSearchCompleted { player, card } => (
            "尋龍完成".to_string(),
            format!(
                "{} {}",
                player.as_str(),
                if card.is_some() {
                    "將展示牌放到牌堆最上方。"
                } else {
                    "未選擇檢索牌，完成洗牌。"
                }
            ),
        ),
        GameEvent::SpiritSummoned {
            player,
            previous,
            spirit,
        } => (
            "召喚精靈".to_string(),
            if let Some(previous) = previous {
                format!(
                    "{} 的{}精靈被{}精靈取代，靈力為 2。",
                    player.as_str(),
                    spirit_name(*previous),
                    spirit_name(*spirit)
                )
            } else {
                format!(
                    "{} 召喚{}精靈，靈力為 2。",
                    player.as_str(),
                    spirit_name(*spirit)
                )
            },
        ),
        GameEvent::SpiritTransformed {
            player,
            previous,
            spirit,
            power,
        } => (
            "魔靈附體".to_string(),
            format!(
                "{} 的{}精靈轉化為{}精靈，保留 {power} 點靈力。",
                player.as_str(),
                spirit_name(*previous),
                spirit_name(*spirit)
            ),
        ),
        GameEvent::SpiritPowerChanged {
            player,
            spirit,
            old_power: _,
            delta,
            new_power,
            ..
        } => (
            "精靈靈力增加".to_string(),
            format!(
                "{} 的{}精靈靈力{} {} 點，剩餘 {}。",
                player.as_str(),
                spirit_name(*spirit),
                if *delta >= 0 { "增加" } else { "減少" },
                delta.unsigned_abs(),
                new_power
            ),
        ),
        GameEvent::SpiritSkillUsed {
            player,
            skill,
            old_power,
            new_power,
            ..
        } => (
            "使用精靈技能".to_string(),
            format!(
                "{} 使用「{}」，靈力由 {} 變為 {}。",
                player.as_str(),
                spirit_skill_name(*skill),
                old_power,
                new_power
            ),
        ),
        GameEvent::SpiritLevelInterpreted {
            player,
            card,
            level,
            ..
        } => (
            "精靈改變等級".to_string(),
            format!(
                "{} 指定牌 {} 本回合視為 {} 級。",
                player.as_str(),
                card_summary(card, labels),
                level
            ),
        ),
        GameEvent::SpiritBroken { player, spirit, .. } => (
            "精靈破除".to_string(),
            format!("{} 的{}精靈已破除。", player.as_str(), spirit_name(*spirit)),
        ),
        GameEvent::AutomaticBloomsResolved { resolutions } => (
            "自動綻放".to_string(),
            format!(
                "{}。",
                resolutions
                    .iter()
                    .map(|resolution| format!(
                        "{} 有 {} 個木精靈綻放，生命值 {} → {}",
                        resolution.team.as_str(),
                        resolution.spirit_changes.len(),
                        resolution.hp_change.old_hp(),
                        resolution.hp_change.new_hp()
                    ))
                    .collect::<Vec<_>>()
                    .join("；")
            ),
        ),
        GameEvent::FormationCommitted {
            player,
            formation_id,
            cards,
            ..
        } => (
            "施展陣法".to_string(),
            format!(
                "{} 以 {} 施展「{}」。",
                player.as_str(),
                cards_summary(cards, labels),
                formation_name(formation_names, formation_id),
            ),
        ),
        GameEvent::FormationCardsDiscarded { player, cards, .. } => (
            "陣法棄置".to_string(),
            format!(
                "{} 的 {} 張陣法牌進入棄牌堆。",
                player.as_str(),
                cards.len()
            ),
        ),
        GameEvent::CardsDrawnForProfessionChoice { .. } => (
            "職業能力抽牌".to_string(),
            "已抽取職業能力指定的牌。".to_string(),
        ),
        GameEvent::CardsDrawnForTurnDiscardChoice {
            player,
            drawn_cards,
            ..
        } => (
            "回合抽牌".to_string(),
            format!(
                "{} 進行回合抽牌，抽取 {}，需選擇一張捨棄。",
                player.as_str(),
                cards_summary(drawn_cards, labels)
            ),
        ),
        GameEvent::TurnDiscardChosen { player, discard } => (
            "捨棄".to_string(),
            format!(
                "{} 捨棄了 {}。",
                player.as_str(),
                card_summary(discard, labels)
            ),
        ),
        GameEvent::TurnDrawResolved {
            player,
            discard,
            kept_cards,
        } => (
            "完成回合抽牌".to_string(),
            format!(
                "{} 捨棄 {}，保留 {} 張牌。",
                player.as_str(),
                card_summary(discard, labels),
                kept_cards.len()
            ),
        ),
        GameEvent::TurnDrawSkipped { player, reason } => (
            "略過抽牌".to_string(),
            format!(
                "{} 因{}而未抽牌。",
                player.as_str(),
                match reason {
                    TurnDrawSkipReason::HandLimitReached => "手牌已達上限",
                    TurnDrawSkipReason::CannotDrawByStatus => "目前狀態無法抽牌",
                }
            ),
        ),
        GameEvent::FormationPerformed {
            player,
            formation_id,
            used_cards,
            ..
        } => (
            "發動陣法".to_string(),
            format!(
                "{} 發動「{}」，使用 {}。",
                player.as_str(),
                formation_name(formation_names, formation_id),
                cards_summary(used_cards, labels)
            ),
        ),
        GameEvent::FormationMatchOptionDeclared {
            player,
            formation_id,
            ..
        } => (
            "陣法解釋".to_string(),
            format!(
                "{} 已指定「{}」的組成方式。",
                player.as_str(),
                formation_name(formation_names, formation_id)
            ),
        ),
        GameEvent::FormationEffectCopied { player, effect_id } => (
            "幻化".to_string(),
            format!(
                "{} 的幻化複製了「{}」。",
                player.as_str(),
                formation_name(formation_names, effect_id)
            ),
        ),
        GameEvent::FormationEffectIgnored {
            player,
            formation_id,
            reason: crate::domain::FormationNoEffectReason::IneffectiveInEnvironment { environment },
        } => (
            "陣法無效".to_string(),
            format!(
                "{} 的「{}」因{}而無效。",
                player.as_str(),
                formation_name(formation_names, formation_id),
                element_name(*environment),
            ),
        ),
        GameEvent::FormationEffectIgnored {
            player,
            formation_id,
            reason: crate::domain::FormationNoEffectReason::SuppressedBySplitEarth { .. },
        } => (
            "陣法無效".to_string(),
            format!(
                "{} 的「{}」受裂土影響而無效。",
                player.as_str(),
                formation_name(formation_names, formation_id),
            ),
        ),
        GameEvent::CounterEffectEstablished { owner, effect_id } => (
            "建立反制".to_string(),
            format!(
                "{} 建立了公開的「{}」效果。",
                owner.as_str(),
                formation_name(formation_names, effect_id)
            ),
        ),
        GameEvent::CounterEffectResolved {
            owner, effect_id, ..
        } => (
            "反制發動".to_string(),
            format!(
                "{} 的「{}」已發動。",
                owner.as_str(),
                formation_name(formation_names, effect_id)
            ),
        ),
        GameEvent::HandInspected { viewer, target, .. } => (
            "檢視手牌".to_string(),
            format!("{} 檢視了 {} 的手牌。", viewer.as_str(), target.as_str()),
        ),
        GameEvent::DeckTopRevealed { player, card } => (
            "晴風".to_string(),
            format!(
                "{} 展示牌堆最上方的 {}。",
                player.as_str(),
                cards_summary(&[*card], labels)
            ),
        ),
        GameEvent::AttackResolved {
            attacker,
            target,
            formation_id,
            hp_changes,
            shield_change,
            elemental_context_update,
            ..
        } => {
            let hp_change = hp_changes
                .iter()
                .find(|resolved| matches!(&resolved.role, crate::domain::HpChangeRole::AttackDamage { target: damage_target } if damage_target == target))
                .map(|resolved| &resolved.change);
            let result = shield_change.as_ref().map_or_else(
                || {
                    let Some(hp_change) = hp_change else {
                        return "傷害在進入生命結算前被阻止。".to_string();
                    };
                    format!(
                        "生命值{} {} 點，剩餘 {}",
                        if hp_change.effective_delta() >= 0 {
                            "增加"
                        } else {
                            "減少"
                        },
                        hp_change.effective_delta().unsigned_abs(),
                        hp_change.new_hp()
                    )
                },
                |change| {
                    format!(
                        "{} 的防護罩{} {} 點，剩餘 {}",
                        target.as_str(),
                        if change.delta >= 0 {
                            "增加"
                        } else {
                            "減少"
                        },
                        change.delta.unsigned_abs(),
                        change.new_value
                    )
                },
            );

            (
                "攻擊結算".to_string(),
                format!(
                    "{} 以「{}」攻擊 {}，{}。{}",
                    attacker.as_str(),
                    formation_name(formation_names, formation_id),
                    target.as_str(),
                    result,
                    attack_totem_summary(
                        elemental_context_update.as_ref(),
                        |player, text| format!("{} {}", player.as_str(), text)
                    )
                ),
            )
        }
        GameEvent::TurnDrawBonusChanged {
            player,
            old_value,
            new_value,
            ..
        } => (
            "抽牌調整".to_string(),
            format!(
                "{} 的額外抽牌數由 {old_value} 變為 {new_value}。",
                player.as_str()
            ),
        ),
        GameEvent::ShieldChanged {
            player,
            old_value: _,
            delta,
            new_value,
            ..
        } => (
            "防護罩變化".to_string(),
            format!(
                "{} 的防護罩{} {} 點，剩餘 {new_value}。",
                player.as_str(),
                if *delta >= 0 { "增加" } else { "減少" },
                delta.unsigned_abs()
            ),
        ),
        GameEvent::HpChanged { change } => (
            "生命變化".to_string(),
            format!(
                "{}生命值{} {} 點，剩餘 {}。",
                change.team().as_str(),
                if change.effective_delta() >= 0 {
                    "增加"
                } else {
                    "減少"
                },
                change.effective_delta().unsigned_abs(),
                change.new_hp()
            ),
        ),
        GameEvent::CardsMoved { card_moves } => (
            "卡牌移動".to_string(),
            format!("有 {} 張牌移動到新的區域。", card_moves.len()),
        ),
        GameEvent::StatusAdded { .. } => {
            ("狀態生效".to_string(), "新的狀態效果已生效。".to_string())
        }
        GameEvent::StatusExpired { .. } => {
            ("狀態結束".to_string(), "一個狀態效果已到期。".to_string())
        }
        GameEvent::StatusRemoved { .. } => {
            ("狀態解除".to_string(), "一個狀態效果已解除。".to_string())
        }
        GameEvent::JianghuStateApplied { state } => (
            "江湖狀態生效".to_string(),
            format!(
                "{} 進入{}狀態。",
                state.owner.as_str(),
                jianghu_state_name(state.kind)
            ),
        ),
        GameEvent::JianghuStateExpired { owner, kind } => (
            "江湖狀態結束".to_string(),
            format!(
                "{} 的{}狀態已結束。",
                owner.as_str(),
                jianghu_state_name(*kind)
            ),
        ),
        GameEvent::JianghuPoisonTicked {
            owner,
            damage,
            remaining_turns,
            ..
        } => (
            "中毒".to_string(),
            format!(
                "{} 因中毒扣除 {damage} 點生命，剩餘 {remaining_turns} 回合。",
                owner.as_str()
            ),
        ),
        GameEvent::JianghuDelayedDamageResolved {
            owner, hp_change, ..
        } => (
            "天外飛扇".to_string(),
            format!(
                "{} 行動後扣除 {} 點生命。",
                owner.as_str(),
                -hp_change.effective_delta()
            ),
        ),
        GameEvent::LimitedUseChanged {
            owner,
            key,
            old_remaining,
            new_remaining,
            maximum,
            ..
        } if key == crate::rules::confluence::TAILWIND_USE
            && *old_remaining == 0
            && *new_remaining == *maximum =>
        {
            (
                "順風回復".to_string(),
                format!(
                    "洗棄牌完成，{} 的順風回復為 {new_remaining}/{maximum} 次。",
                    owner.as_str()
                ),
            )
        }
        GameEvent::LimitedUseChanged {
            owner,
            key,
            new_remaining,
            maximum,
            ..
        } => (
            "次數限制".to_string(),
            format!(
                "{} 的{}剩餘 {new_remaining}/{maximum} 次。",
                owner.as_str(),
                vocabulary.limited_use(key)
            ),
        ),
        GameEvent::ConfluenceCardObligationSet { obligation } => (
            "調律".to_string(),
            format!(
                "{} 取得的牌須於本回合依調律限制使用。",
                obligation.owner.as_str()
            ),
        ),
        GameEvent::ConfluenceCardObligationCleared { owner, .. } => (
            "調律完成".to_string(),
            format!("{} 已完成調律牌義務。", owner.as_str()),
        ),
        GameEvent::ChoiceRequested { choice, .. } => (
            "效果選擇".to_string(),
            format!("{} 需要選擇效果。", choice.player.as_str()),
        ),
        GameEvent::ChoiceMade { player, answer, .. } => {
            let selection = match answer {
                crate::domain::ChoiceAnswer::Cards { cards } => cards_summary(cards, labels),
                crate::domain::ChoiceAnswer::Player { player } => {
                    format!("玩家 {}", player.as_str())
                }
                crate::domain::ChoiceAnswer::Formation { formation_id } => {
                    format!("陣法 {}", formation_name(formation_names, formation_id))
                }
                crate::domain::ChoiceAnswer::Environment { environment } => {
                    element_name(*environment).to_string()
                }
                crate::domain::ChoiceAnswer::Chain { .. } => "連環選擇".to_string(),
                crate::domain::ChoiceAnswer::SheepStealing { .. } => "牽羊交換".to_string(),
                crate::domain::ChoiceAnswer::Decline => "放棄".to_string(),
            };
            (
                "完成選擇".to_string(),
                format!("{} 選擇了 {}。", player.as_str(), selection),
            )
        }
        GameEvent::RandomnessRequested { request, .. } => (
            "等待洗牌".to_string(),
            format!("正在重新排列 {} 張牌。", request.current_order.len()),
        ),
        GameEvent::RandomnessResolved { shuffled_order, .. } => (
            "完成洗牌".to_string(),
            format!("已重新排列 {} 張牌。", shuffled_order.len()),
        ),
        GameEvent::PassiveCovered { player, cards, .. } => (
            "蓋牌".to_string(),
            format!("{} 蓋下了 {} 張牌。", player.as_str(), cards.len()),
        ),
        GameEvent::PassiveCoverRevealed { owner } => (
            "蓋牌公開".to_string(),
            format!("{} 的蓋牌改為正面展示。", owner.as_str()),
        ),
        GameEvent::PassiveFlipped {
            owner,
            passive_id,
            cards,
            outcome,
            ..
        } => {
            let detail = if passive_id == "empty-city" {
                format!("{} 的「空城」翻開。", owner.as_str())
            } else {
                let base = format!(
                    "{} 的「{}」以{}翻開並完成結算。",
                    owner.as_str(),
                    formation_name(formation_names, passive_id),
                    cards_summary(cards, labels)
                );
                match outcome {
                    crate::domain::PassiveFlipOutcome::Applied { .. } => base,
                    crate::domain::PassiveFlipOutcome::NoEffect { grounds } => format!(
                        "{} 未生效：{}。",
                        base.trim_end_matches('。'),
                        grounds
                            .iter()
                            .map(passive_no_effect_ground_name)
                            .collect::<Vec<_>>()
                            .join("、")
                    ),
                }
            };
            ("蓋牌翻開".to_string(), detail)
        }
        GameEvent::DiscardRetrieved {
            player,
            previous_player,
            card,
            hp_change,
            ..
        } => (
            "棄牌回收".to_string(),
            format!(
                "{} 支付生命值（{} → {}），回收 {} 的 {}。",
                player.as_str(),
                hp_change.old_hp(),
                hp_change.new_hp(),
                previous_player.as_str(),
                card_summary(card, labels)
            ),
        ),
        GameEvent::EnvironmentTransferred {
            player,
            formation_id,
            from,
            to,
        } => (
            "環境轉移".to_string(),
            format!(
                "{} 的「{}」將環境由{}轉移為{}。",
                player.as_str(),
                formation_name(formation_names, formation_id),
                from.map(element_name).unwrap_or("無環境"),
                element_name(*to),
            ),
        ),
        GameEvent::EnvironmentCleared {
            player,
            formation_id,
            environment,
            hp_changes,
        } => (
            "環境破除".to_string(),
            format!(
                "{} 的「{}」破除{}，{}。",
                player.as_str(),
                formation_name(formation_names, formation_id),
                element_name(*environment),
                hp_changes
                    .iter()
                    .map(|change| format!(
                        "{} 生命值 {} → {}",
                        change.team().as_str(),
                        change.old_hp(),
                        change.new_hp()
                    ))
                    .collect::<Vec<_>>()
                    .join("、"),
            ),
        ),
        GameEvent::StarBroken {
            team,
            star,
            hp_change,
            ..
        } => (
            "星辰破除".to_string(),
            hp_change.as_ref().map_or_else(
                || format!("{} 的{}已被破除。", team.as_str(), star_name(*star)),
                |change| {
                    format!(
                        "{} 的{}已被破除，生命值 {} → {}。",
                        team.as_str(),
                        star_name(*star),
                        change.old_hp(),
                        change.new_hp()
                    )
                },
            ),
        ),
        GameEvent::StarSummoned { player, star, .. } => (
            "召喚星辰".to_string(),
            format!("{} 召喚了{}。", player.as_str(), star_name(*star)),
        ),
        GameEvent::VoidStarBreakingCompleted { player } => (
            "破星結算".to_string(),
            format!("{} 的虛空破星術已完成結算。", player.as_str()),
        ),
        GameEvent::VoidReversionResolved {
            player,
            hp_change,
            broken_professions,
            retained_legendary_professions,
            ..
        } => (
            "虛空返璞".to_string(),
            format!(
                "{} 使隊伍生命值由 {} 降至 {}（扣除 {} 點），破除 {} 個職業，保留 {} 個低等級保護的傳說職業。",
                player.as_str(),
                hp_change.old_hp(),
                hp_change.new_hp(),
                -hp_change.effective_delta(),
                broken_professions.len(),
                retained_legendary_professions.len()
            ),
        ),
        GameEvent::VoidSpiritShatteringResolved {
            player,
            spirit_changes,
            broken_spirits,
            hp_changes,
            ..
        } => (
            "虛空碎靈".to_string(),
            format!(
                "{} 使 {} 個精靈靈力下降、破除 {} 個精靈；{}。",
                player.as_str(),
                spirit_changes.len(),
                broken_spirits.len(),
                hp_changes
                    .iter()
                    .map(|change| format!(
                        "{} 生命值 {} → {}",
                        change.team().as_str(),
                        change.old_hp(),
                        change.new_hp()
                    ))
                    .collect::<Vec<_>>()
                    .join("、")
            ),
        ),
        GameEvent::FiveStarAlignmentAchieved { player, .. } => (
            "五星連珠".to_string(),
            format!("{} 完成五星連珠，所屬隊伍獲勝。", player.as_str()),
        ),
        GameEvent::KingYamaDecreeVictoryAchieved { player, .. } => (
            "閻王令".to_string(),
            format!("{} 施展閻王令，所屬隊伍直接獲勝。", player.as_str()),
        ),
        GameEvent::GameEnded { conclusion } => (
            "遊戲結束".to_string(),
            match &conclusion.outcome {
                crate::domain::GameOutcome::Winner(team) => {
                    format!("{} 獲勝。", team.as_str())
                }
                crate::domain::GameOutcome::Draw => "平局。".to_string(),
            },
        ),
        GameEvent::EchoCostPaid { player, .. } => (
            "支付迴響代價".to_string(),
            format!("{} 捨棄一張牌並排定迴響。", player.as_str()),
        ),
        GameEvent::EchoDeclined { player, .. } => (
            "放棄迴響".to_string(),
            format!("{} 選擇不觸發迴響。", player.as_str()),
        ),
        GameEvent::EchoScheduled { schedule } => (
            "排定迴響".to_string(),
            format!(
                "{} 的曲調將於第 {} 回合開始時迴響。",
                schedule.player.as_str(),
                schedule.due_turn_number
            ),
        ),
        GameEvent::EchoResolutionStarted { schedule } => (
            "迴響開始".to_string(),
            format!("{} 開始執行曲調迴響。", schedule.player.as_str()),
        ),
        GameEvent::EchoResolutionCompleted { player, .. } => (
            "迴響完成".to_string(),
            format!("{} 已完成曲調迴響。", player.as_str()),
        ),
        GameEvent::TimedEffectsReduced {
            source,
            target,
            reductions,
        } => (
            "淨火".to_string(),
            format!(
                "{} 使 {} 的 {} 個合格時效效果減少一回合或一層。",
                source.as_str(),
                target.as_str(),
                reductions.len()
            ),
        ),
        GameEvent::FlowStateChanged {
            player, new_layers, ..
        } => (
            "流水狀態".to_string(),
            format!("{} 的流水狀態為 {} 層。", player.as_str(), new_layers),
        ),
        GameEvent::FlowStateTriggered { player, .. } => (
            "流水觸發".to_string(),
            format!("{} 消耗一層流水，使本回合抽牌＋１。", player.as_str()),
        ),
        GameEvent::FormationSuppressionSet { suppression } => (
            "裂土指定".to_string(),
            format!(
                "{} 指定 {} 的陣法「{}」於下回合無效。",
                suppression.source.as_str(),
                suppression.target.as_str(),
                formation_name(formation_names, &suppression.formation_id)
            ),
        ),
        GameEvent::FormationSuppressionExpired {
            target,
            formation_id,
            ..
        } => (
            "裂土結束".to_string(),
            format!(
                "{} 的陣法「{}」不再受裂土影響。",
                target.as_str(),
                formation_name(formation_names, formation_id)
            ),
        ),
        GameEvent::RingingMetalCardRevealed { selection } => (
            "鳴金檢索".to_string(),
            format!(
                "{} 展示了牌 {}。",
                selection.player.as_str(),
                card_summary(&selection.card, labels)
            ),
        ),
        GameEvent::RingingMetalCompleted { selection } => (
            "鳴金完成".to_string(),
            format!("{} 將展示牌放到牌組最上方。", selection.player.as_str()),
        ),
        GameEvent::PlantEarthScheduled { schedule } => (
            "植土排定".to_string(),
            format!(
                "{} 將於第 {} 回合開始選擇曲調主效果。",
                schedule.player.as_str(),
                schedule.due_turn_number
            ),
        ),
        GameEvent::PlantEarthResolutionStarted { schedule } => (
            "植土開始".to_string(),
            format!("{} 開始結算植土。", schedule.player.as_str()),
        ),
        GameEvent::PlantEarthResolutionCompleted {
            player, melody_id, ..
        } => (
            "植土完成".to_string(),
            format!(
                "{} 已執行曲調「{}」的主效果。",
                player.as_str(),
                formation_name(formation_names, melody_id)
            ),
        ),
        GameEvent::EarthRendingStarted { resolution } => (
            "裂地崩山".to_string(),
            format!("{} 開始選擇裂地崩山的環境。", resolution.attacker.as_str()),
        ),
        GameEvent::EarthRendingEnvironmentChosen { environment } => (
            "選擇環境".to_string(),
            format!("裂地崩山選擇了 {}。", element_name(*environment)),
        ),
        GameEvent::EarthRendingPlayerAnswered { answer } => (
            "裂地崩山選擇".to_string(),
            if answer.protected {
                format!("{} 受神算保護。", answer.player.as_str())
            } else if answer.card.is_some() {
                format!("{} 選擇捨棄一張環行牌。", answer.player.as_str())
            } else {
                format!("{} 沒有環行牌並展示手牌。", answer.player.as_str())
            },
        ),
        GameEvent::HandRevealed { player, cards } => (
            "展示手牌".to_string(),
            format!(
                "{} 展示了 {}。",
                player.as_str(),
                cards_summary(cards, labels)
            ),
        ),
        GameEvent::EarthRendingCompleted { player } => (
            "裂地崩山完成".to_string(),
            format!("{} 完成裂地崩山。", player.as_str()),
        ),
        GameEvent::RustedForestStarted { resolution } => (
            "鏽鐵枯林".to_string(),
            format!("{} 開始處理鏽鐵枯林。", resolution.attacker.as_str()),
        ),
        GameEvent::RustedForestCardsRevealed { cards, .. } => (
            "鏽鐵枯林展示".to_string(),
            format!("展示了 {}。", cards_summary(cards, labels)),
        ),
        GameEvent::RustedForestDeckProcessed { .. } => (
            "鏽鐵枯林洗牌".to_string(),
            "已完成一個牌組的處理。".to_string(),
        ),
        GameEvent::RustedForestCompleted { player } => (
            "鏽鐵枯林完成".to_string(),
            format!("{} 完成鏽鐵枯林。", player.as_str()),
        ),
        GameEvent::TurnEnded { player } => (
            "回合結束".to_string(),
            format!("{} 的回合結束。", player.as_str()),
        ),
    }
}

fn passive_no_effect_ground_name(ground: &crate::domain::PassiveNoEffectGround) -> String {
    match ground {
        crate::domain::PassiveNoEffectGround::NotAnAttack => "不是攻擊".to_string(),
        crate::domain::PassiveNoEffectGround::NotASpell => "不是術式".to_string(),
        crate::domain::PassiveNoEffectGround::Sealed => "已被封印".to_string(),
        crate::domain::PassiveNoEffectGround::Neutralized => "已被無效化".to_string(),
        crate::domain::PassiveNoEffectGround::EmptyCity => "空城".to_string(),
        crate::domain::PassiveNoEffectGround::IgnoredBySacredBeast => "受聖獸保護".to_string(),
        crate::domain::PassiveNoEffectGround::IgnoredByProfessionAbility => {
            "受職業能力保護".to_string()
        }
        crate::domain::PassiveNoEffectGround::IgnoredByGoldenCicada => "受金蟬保護".to_string(),
        crate::domain::PassiveNoEffectGround::AttackPointsExceedLimit { maximum } => {
            format!("攻擊點超過 {maximum}")
        }
        crate::domain::PassiveNoEffectGround::IneffectiveInEnvironment { environment } => {
            format!("{}環境下無效", element_name(*environment))
        }
    }
}

fn star_name(star: crate::domain::StarKind) -> &'static str {
    crate::rules::star::star_name(star)
}

fn element_name(element: crate::domain::Element) -> &'static str {
    match element {
        crate::domain::Element::Metal => "金行環境",
        crate::domain::Element::Wood => "木行環境",
        crate::domain::Element::Water => "水行環境",
        crate::domain::Element::Fire => "火行環境",
        crate::domain::Element::Earth => "土行環境",
    }
}

fn element_short_name(element: crate::domain::Element) -> &'static str {
    match element {
        crate::domain::Element::Metal => "金",
        crate::domain::Element::Wood => "木",
        crate::domain::Element::Water => "水",
        crate::domain::Element::Fire => "火",
        crate::domain::Element::Earth => "土",
    }
}

fn attack_totem_summary(
    effects: Option<&crate::domain::AttackResolutionEffects>,
    describe: impl Fn(&PlayerId, String) -> String,
) -> String {
    effects
        .into_iter()
        .flat_map(|effects| &effects.totem_changes)
        .map(|change| {
            format!(
                " {}",
                describe(
                    &change.player,
                    totem_change_summary(change.previous, change.totem, change.reason)
                )
            )
        })
        .collect()
}

fn totem_name(totem: crate::domain::TotemKind) -> &'static str {
    use crate::domain::TotemKind;
    match totem {
        TotemKind::AzureHorn => "青角圖騰",
        TotemKind::WhiteFang => "白牙圖騰",
        TotemKind::VermilionFeather => "朱羽圖騰",
        TotemKind::BlackShell => "玄甲圖騰",
        TotemKind::YellowScales => "黃鱗圖騰",
    }
}

fn totem_change_summary(
    previous: Option<crate::domain::TotemKind>,
    totem: Option<crate::domain::TotemKind>,
    reason: crate::domain::TotemChangeReason,
) -> String {
    use crate::domain::TotemChangeReason;
    match (previous, totem, reason) {
        (Some(previous), Some(totem), _) => {
            format!("以{}取代{}。", totem_name(totem), totem_name(previous))
        }
        (_, Some(totem), _) => format!("獲得{}。", totem_name(totem)),
        (Some(previous), None, TotemChangeReason::EnvironmentRecoveryPrevented) => format!(
            "消耗{}，使本次攻擊不因環境效果改為回復生命。",
            totem_name(previous)
        ),
        (Some(previous), None, TotemChangeReason::EnvironmentCleared) => {
            format!("{}因虛空斷脈術破除環境而被破除。", totem_name(previous))
        }
        (Some(previous), None, _) => format!("失去{}。", totem_name(previous)),
        (None, None, _) => "目前沒有圖騰。".to_string(),
    }
}

fn spirit_name(spirit: crate::domain::SpiritKind) -> &'static str {
    match spirit {
        crate::domain::SpiritKind::Metal => "金",
        crate::domain::SpiritKind::Wood => "木",
        crate::domain::SpiritKind::Water => "水",
        crate::domain::SpiritKind::Fire => "火",
        crate::domain::SpiritKind::Earth => "土",
        crate::domain::SpiritKind::Evil => "惡",
        crate::domain::SpiritKind::Death => "死",
    }
}

fn spirit_skill_name(skill: crate::domain::SpiritSkill) -> &'static str {
    match skill {
        crate::domain::SpiritSkill::FlyingBlade => "飛刃",
        crate::domain::SpiritSkill::SwordRain => "劍雨",
        crate::domain::SpiritSkill::Fragrance => "芬芳",
        crate::domain::SpiritSkill::Bloom => "綻放",
        crate::domain::SpiritSkill::Flow => "川流",
        crate::domain::SpiritSkill::Vastness => "浩瀚",
        crate::domain::SpiritSkill::Glimmer => "螢光",
        crate::domain::SpiritSkill::Splendor => "絢爛",
        crate::domain::SpiritSkill::StoneShield => "石盾",
        crate::domain::SpiritSkill::RockWall => "岩壁",
        crate::domain::SpiritSkill::EvilGaze => "惡視",
        crate::domain::SpiritSkill::DeathOmen => "死兆",
    }
}

fn secret_strategy_name(strategy: SecretStrategy) -> &'static str {
    match strategy {
        SecretStrategy::GoldenCicada => "金蟬",
        SecretStrategy::StealTheBeam => "偷梁",
        SecretStrategy::MuddyWaters => "混水",
        SecretStrategy::WatchTheFire => "觀火",
        SecretStrategy::LureTheTigerAway => "離山",
        SecretStrategy::ReturnSoul => "還魂",
        SecretStrategy::SheepStealing => "牽羊",
        SecretStrategy::DarkCrossing => "暗渡",
        SecretStrategy::DeceiveHeaven => "瞞天",
        SecretStrategy::Retreat => "走為",
    }
}

fn jianghu_state_name(kind: crate::domain::JianghuStateKind) -> &'static str {
    match kind {
        crate::domain::JianghuStateKind::ThousandBlades => "千鋒",
        crate::domain::JianghuStateKind::SnowTreading => "踏雪",
        crate::domain::JianghuStateKind::Poison => "中毒",
    }
}

fn formation_name(formation_names: &HashMap<String, String>, formation_id: &str) -> String {
    formation_names
        .get(formation_id)
        .cloned()
        .unwrap_or_else(|| "未知陣法".to_string())
}

fn formation_requirement_fulfillment_summary(
    player: &PlayerId,
    formation_id: &str,
    formation_names: &HashMap<String, String>,
) -> String {
    format!(
        "{} 已以「{}」完成陣法義務。",
        player.as_str(),
        formation_name(formation_names, formation_id)
    )
}

fn card_summary(card: &CardInstanceId, labels: &HashMap<CardInstanceId, String>) -> String {
    labels
        .get(card)
        .cloned()
        .unwrap_or_else(|| "一張牌".to_string())
}

fn cards_summary(cards: &[CardInstanceId], labels: &HashMap<CardInstanceId, String>) -> String {
    if cards.is_empty() {
        return "0 張牌".to_string();
    }

    cards
        .iter()
        .map(|card| card_summary(card, labels))
        .collect::<Vec<_>>()
        .join("、")
}

fn card_refs_summary(cards: &PublicCardRefs, labels: &HashMap<CardInstanceId, String>) -> String {
    match cards {
        PublicCardRefs::Known(cards) => cards
            .iter()
            .map(|card| card_summary(card, labels))
            .collect::<Vec<_>>()
            .join("、"),
        PublicCardRefs::Hidden { count } => format!("{count} 張牌"),
        PublicCardRefs::PartiallyKnown { cards } => {
            let known = cards.iter().flatten().count();
            format!("{} 張牌（其中 {known} 張公開）", cards.len())
        }
    }
}

fn card_movement_summary(
    cards: &PublicCardRefs,
    labels: &HashMap<CardInstanceId, String>,
) -> String {
    match cards {
        PublicCardRefs::Known(cards) => {
            format!("{} 移動到新的區域。", cards_summary(cards, labels))
        }
        PublicCardRefs::Hidden { count } => {
            format!("有 {count} 張牌移動到新的區域。")
        }
        PublicCardRefs::PartiallyKnown { cards } => {
            let known = cards.iter().flatten().copied().collect::<Vec<_>>();
            let hidden = cards.len() - known.len();
            format!(
                "{} 與 {hidden} 張未公開牌移動到新的區域。",
                cards_summary(&known, labels)
            )
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum ApiError {
    Game(GameError),
    Message(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_legacy_passive_migration_uses_cover_environment_not_later_environment() {
        for (cover_environment, later_environment) in [
            (None, Element::Metal),
            (Some(Element::Metal), Element::Wood),
        ] {
            let player = PlayerId::new("alice");
            let cards = vec![CardInstanceId::new(1), CardInstanceId::new(2)];
            let mut events = vec![
                GameEvent::DeckPrepared {
                    deck_order: cards.clone(),
                },
                GameEvent::CardsDealt {
                    player: player.clone(),
                    cards,
                },
            ];
            if let Some(to) = cover_environment {
                events.push(GameEvent::EnvironmentTransferred {
                    player: player.clone(),
                    formation_id: "west-white-tiger".into(),
                    from: None,
                    to,
                });
            }
            events.push(GameEvent::PassiveCovered {
                player: player.clone(),
                formation_id: "defense".into(),
                cards: vec![CardInstanceId::new(1), CardInstanceId::new(2)],
                star_substitution: None,
                sealed: false,
                ineffective_environment: None,
            });
            events.push(GameEvent::EnvironmentTransferred {
                player,
                formation_id: "pouch:retreat".into(),
                from: cover_environment,
                to: later_environment,
            });
            let mut record = serde_json::to_value(vec![RecordedDecision {
                source: RecordedDecisionSource::Automatic,
                events,
            }])
            .unwrap();
            for event in record[0]["events"].as_array_mut().unwrap() {
                if let Some(cover) = event.get_mut("PassiveCovered") {
                    cover
                        .as_object_mut()
                        .unwrap()
                        .remove("ineffective_environment");
                }
            }
            let request = serde_json::json!({
                "action": { "type": "refresh" },
                "setup": { "players": [{"id":"alice","team":"a"},{"id":"bob","team":"b"}], "turnOrder":["alice","bob"], "enabledRuleModules":["five-directions-legend"] },
                "record": record
            });
            let decoded = decode_api_request(&request.to_string()).unwrap();
            assert_eq!(
                decoded.setup.unwrap().rule_version,
                crate::domain::RuleVersion::V5_16
            );
            let decisions = decoded.record.unwrap();
            let snapshot = decisions[0]
                .events
                .iter()
                .find_map(|event| match event {
                    GameEvent::PassiveCovered {
                        ineffective_environment,
                        ..
                    } => Some(*ineffective_environment),
                    _ => None,
                })
                .unwrap();
            assert_eq!(snapshot, cover_environment);
            let mut migrated_request = request;
            migrated_request["record"] = serde_json::to_value(&decisions).unwrap();
            let repeated = decode_api_request(&migrated_request.to_string()).unwrap();
            assert_eq!(repeated.record.unwrap(), decisions);
        }
    }

    #[test]
    fn totem_state_and_atomic_changes_use_player_facing_names() {
        use crate::domain::{TotemChange, TotemChangeReason, TotemKind};
        let dto = WebPlayerTotem {
            player: "alice".to_string(),
            totem: TotemKind::AzureHorn,
            name: totem_name(TotemKind::AzureHorn).to_string(),
        };
        assert_eq!(
            serde_json::to_value(dto).unwrap(),
            serde_json::json!({
                "player": "alice", "totem": "AzureHorn", "name": "青角圖騰"
            })
        );
        let effects = crate::domain::AttackResolutionEffects {
            totem_changes: vec![TotemChange {
                player: PlayerId::new("alice"),
                previous: Some(TotemKind::AzureHorn),
                totem: None,
                reason: TotemChangeReason::EnvironmentRecoveryPrevented,
            }],
            ..Default::default()
        };
        let summary = attack_totem_summary(Some(&effects), |_, text| format!("你{text}"));
        assert_eq!(
            summary,
            " 你消耗青角圖騰，使本次攻擊不因環境效果改為回復生命。"
        );
        let changed = GameEvent::TotemChanged {
            player: PlayerId::new("alice"),
            previous: Some(TotemKind::AzureHorn),
            totem: Some(TotemKind::VermilionFeather),
            reason: TotemChangeReason::Granted,
        };
        assert_eq!(
            game_event_presentation(&changed, &HashMap::new(), &HashMap::new()).1,
            "alice 以朱羽圖騰取代青角圖騰。"
        );
    }

    #[test]
    fn totem_pending_reasons_serialize_for_web_clients() {
        for (reason, expected) in [
            (
                PublicPendingChoicePresentation::SouthSpiritArrayElement,
                "southSpiritArrayElement",
            ),
            (
                PublicPendingChoicePresentation::CentralSpiritArrayCard,
                "centralSpiritArrayCard",
            ),
            (
                PublicPendingChoicePresentation::DragonSearchDeckCard,
                "dragonSearchDeckCard",
            ),
        ] {
            assert_eq!(serde_json::to_value(reason).unwrap()["type"], expected);
        }
    }
    use crate::domain::DISCARD_RETRIEVAL_MODULE_ID;

    fn test_action_detail() -> PlayerFacingActionDetail {
        PlayerFacingActionDetail::composed(vec![crate::rules::RuleConsequence::ImmediateEffect {
            certainty: crate::rules::ConsequenceCertainty::Guaranteed,
            effect: crate::rules::ImmediateEffect::ResolveFormationEffect {
                effect: crate::rules::FormationEffect::PoisonNextPlayer { duration_turns: 1 },
            },
        }])
    }

    fn expect_ready(result: ApiResult) -> ApiResponse {
        match result {
            ApiResult::Ready { response } => response,
            ApiResult::NeedsRandomness { request, .. } => {
                panic!("expected ready response, got randomness request {request:?}")
            }
            ApiResult::ReplayFrame { .. } => panic!("expected ready response, got replay frame"),
            ApiResult::ComputerDecision { .. } => {
                panic!("expected ready response, got computer decision")
            }
        }
    }

    #[test]
    fn computer_decision_uses_the_online_command_shape_without_returning_a_player_view() {
        let request = serde_json::json!({
            "action": { "type": "start" }, "deckSeed": "computer-dto"
        });
        let started: serde_json::Value =
            serde_json::from_str(&handle_request_json(&request.to_string()).unwrap()).unwrap();
        let record = &started["record"];
        let pick = |viewer| {
            serde_json::json!({
                "action": { "type": "computerDecision", "player": "alice" },
                "viewer": viewer, "record": record, "deckSeed": "computer-dto"
            })
        };
        assert!(handle_request_json(&pick("observer").to_string()).is_err());
        let selected: serde_json::Value =
            serde_json::from_str(&handle_request_json(&pick("alice").to_string()).unwrap())
                .unwrap();
        assert_eq!(selected["type"], "computerDecision");
        assert_eq!(selected.as_object().unwrap().len(), 2);
        assert!(selected["action"]["formationId"].is_string());
        let committed: serde_json::Value = serde_json::from_str(
            &handle_request_json(&serde_json::json!({
                "action": selected["action"], "viewer": "observer", "record": record, "deckSeed": "computer-dto"
            }).to_string()).unwrap()
        ).unwrap();
        assert!(committed["record"].as_array().unwrap().len() > record.as_array().unwrap().len());
    }

    #[test]
    fn start_request_returns_default_game_state() {
        let response = handle_request_json(r#"{"action":{"type":"start"},"viewer":"alice"}"#)
            .expect("start request should succeed");
        let json: serde_json::Value = serde_json::from_str(&response).unwrap();

        assert_eq!(json["type"], "ready");
        assert_eq!(json["state"]["turnNumber"], 1);
        assert!(json["record"].is_array());
        assert!(json.get("request").is_none());
    }

    #[test]
    fn room_time_expiry_serializes_and_replays_as_its_own_terminal_step() {
        let request = |value: serde_json::Value| -> serde_json::Value {
            serde_json::from_str(&handle_request_json(&value.to_string()).unwrap()).unwrap()
        };
        let started = request(serde_json::json!({
            "action": { "type": "start" },
            "viewer": "alice",
        }));
        let wrong_player = serde_json::json!({
            "action": { "type": "expireRoomTime", "players": ["bob"] },
            "record": started["record"],
        });
        assert!(
            handle_request_json(&wrong_player.to_string())
                .unwrap_err()
                .contains("InvalidRoomTimeExpiry")
        );

        let expired = request(serde_json::json!({
            "action": { "type": "expireRoomTime", "players": ["alice"] },
            "viewer": "alice",
            "record": started["record"],
        }));
        assert_eq!(expired["state"]["status"], "Finished");
        let conclusion = &expired["state"]["gameConclusion"];
        assert_eq!(conclusion["outcome"]["type"], "winner");
        assert_eq!(conclusion["causes"][0]["type"], "roomTimeExpired");
        assert_eq!(
            conclusion["causes"][0]["teams"][0],
            started["state"]["players"][0]["team"]
        );
        assert_eq!(expired["playableActions"], serde_json::json!([]));

        let before = request(serde_json::json!({
            "action": { "type": "replayFrame", "step": 0 },
            "record": expired["record"],
        }));
        let after = request(serde_json::json!({
            "action": { "type": "replayFrame", "step": 1 },
            "record": expired["record"],
        }));
        assert_eq!(before["state"]["status"], "InProgress");
        assert_eq!(&after["state"]["gameConclusion"], conclusion);
        assert!(after["battleRecord"].to_string().contains("操作逾時"));
        let refreshed = request(serde_json::json!({
            "action": { "type": "refresh" },
            "record": expired["record"],
        }));
        assert_eq!(&refreshed["state"]["gameConclusion"], conclusion);
    }

    #[test]
    fn replay_frame_dto_uses_camel_case_contract_fields() {
        let response = handle_request_json(
            r#"{"action":{"type":"replayFrame","step":0},"viewer":"replay","record":[]}"#,
        )
        .expect("replay frame should serialize");
        let json: serde_json::Value = serde_json::from_str(&response).unwrap();
        assert_eq!(json["type"], "replayFrame");
        assert!(json.get("currentStep").is_some());
        assert!(json.get("totalSteps").is_some());
        assert!(json["battleRecord"]["preparation"]["entries"].is_array());
        assert!(json.get("current_step").is_none());
        assert!(json.get("total_steps").is_none());
        assert!(json.get("battle_record").is_none());
    }

    #[test]
    fn public_replay_frame_keeps_private_hands_hidden() {
        let public = handle_request_json(
            r#"{"action":{"type":"publicReplayFrame","step":0},"viewer":"observer","record":[]}"#,
        )
        .expect("public replay frame should serialize");
        let public: serde_json::Value = serde_json::from_str(&public).unwrap();
        assert_eq!(public["type"], "replayFrame");
        assert!(
            public["state"]["hands"]
                .as_array()
                .unwrap()
                .iter()
                .all(|hand| hand["cards"]["kind"] == "hidden")
        );

        let private = handle_request_json(
            r#"{"action":{"type":"replayFrame","step":0},"viewer":"replay","record":[]}"#,
        )
        .expect("private replay frame should serialize");
        let private: serde_json::Value = serde_json::from_str(&private).unwrap();
        assert!(
            private["state"]["hands"]
                .as_array()
                .unwrap()
                .iter()
                .any(|hand| hand["cards"]["kind"] == "known")
        );
    }

    #[test]
    fn retrieving_the_only_discard_auto_passes_a_cannot_act_player() {
        let rules = OfficialRules::new();
        let alice = PlayerId::new("alice");
        let bob = PlayerId::new("bob");
        let enabled_rule_modules = [DISCARD_RETRIEVAL_MODULE_ID];
        let setup = rules
            .configure_game(
                vec![
                    Player {
                        id: alice.clone(),
                        team: TeamId::new("team:alice"),
                    },
                    Player {
                        id: bob.clone(),
                        team: TeamId::new("team:bob"),
                    },
                ],
                vec![alice.clone(), bob.clone()],
                enabled_rule_modules
                    .iter()
                    .map(|module| RuleModuleId::new(*module))
                    .collect(),
            )
            .unwrap();
        let web_setup = || WebGameSetup {
            rule_version: crate::domain::RuleVersion::default(),
            players: vec![
                WebSetupPlayer {
                    id: "alice".to_string(),
                    team: "team:alice".to_string(),
                },
                WebSetupPlayer {
                    id: "bob".to_string(),
                    team: "team:bob".to_string(),
                },
            ],
            turn_order: vec!["alice".to_string(), "bob".to_string()],
            enabled_rule_modules: enabled_rule_modules
                .iter()
                .map(|module| (*module).to_string())
                .collect(),
            deck_lists: Vec::new(),
            initial_hp: Vec::new(),
        };
        let mut used = Vec::new();
        let radiance_cards = [
            (Element::Metal, 1),
            (Element::Metal, 2),
            (Element::Fire, 1),
            (Element::Water, 1),
        ]
        .into_iter()
        .map(|(element, level)| {
            let card = setup
                .card_instances
                .iter()
                .map(|instance| instance.instance)
                .find(|card| {
                    !used.contains(card)
                        && setup
                            .card_instances
                            .iter()
                            .find(|instance| instance.instance == *card)
                            .and_then(|instance| {
                                setup
                                    .card_defs
                                    .iter()
                                    .find(|definition| definition.id == instance.definition)
                            })
                            .is_some_and(|definition| {
                                definition.element == element && definition.level.value() == level
                            })
                })
                .expect("official deck must contain the Radiance cards");
            used.push(card);
            card
        })
        .collect::<Vec<_>>();
        let mut deck_order = radiance_cards.clone();
        deck_order.extend(
            rules
                .official_deck_order(&setup)
                .unwrap()
                .into_iter()
                .filter(|card| !radiance_cards.contains(card)),
        );
        let mut record = GameRecord::start(setup.clone(), deck_order).unwrap();
        advance_to_interactive_decision(&mut record).unwrap();
        assert_eq!(record.state().hand(&alice), Some(radiance_cards.as_slice()));

        let after_formation = expect_ready(
            handle(ApiRequest {
                action: ApiAction::PerformFormation {
                    player: "alice".to_string(),
                    formation_id: "radiance".to_string(),
                    cards: radiance_cards,
                    star_substitution_card: None,
                    match_option_role: None,
                    match_option_card: None,
                    match_option_slots: None,
                    trusted_random_cards: None,
                },
                viewer: Some("alice".to_string()),
                record: Some(record.recorded_decisions()),
                setup: Some(web_setup()),
                first_player: None,
                deck_seed: None,
            })
            .unwrap(),
        );
        let (choice_id, discarded_card) = match after_formation
            .state
            .pending_choice
            .as_ref()
            .expect("turn draw should await a discard choice")
        {
            WebPendingChoice::Visible {
                choice_id,
                choice: WebChoice::Card { cards, .. },
                ..
            } => (*choice_id, cards[0].id),
            _ => panic!("turn draw should expose a visible Card choice"),
        };

        let before_retrieval = expect_ready(
            handle(ApiRequest {
                action: ApiAction::AnswerChoice {
                    player: "alice".to_string(),
                    choice_id,
                    answer: ChoiceAnswer::Cards {
                        cards: vec![discarded_card],
                    },
                },
                viewer: Some("bob".to_string()),
                record: Some(after_formation.record),
                setup: Some(web_setup()),
                first_player: None,
                deck_seed: None,
            })
            .unwrap(),
        );

        assert_eq!(before_retrieval.state.phase, "ActiveEffects");
        assert_eq!(
            before_retrieval.state.current_player.as_deref(),
            Some("bob")
        );
        assert!(
            before_retrieval
                .state
                .statuses
                .iter()
                .any(|status| status.kind == "CannotAct")
        );
        assert!(
            before_retrieval
                .state
                .statuses
                .iter()
                .any(|status| status.kind == "CannotDraw")
        );
        assert!(
            before_retrieval
                .playable_actions
                .iter()
                .any(|action| matches!(
                    action,
                    WebPlayableAction::Pass {
                        reason: PassActionReason::CannotActByStatus,
                        ..
                    }
                ))
        );
        assert!(
            before_retrieval
                .playable_actions
                .iter()
                .any(|action| matches!(
                    action,
                    WebPlayableAction::RetrievePreviousTurnDiscard { .. }
                ))
        );
        let selected_card =
            GameRecord::from_recorded_decisions(setup.clone(), before_retrieval.record.clone())
                .unwrap()
                .state()
                .hand(&bob)
                .and_then(|hand| hand.first())
                .copied()
                .expect("bob should still have a selectable Card");
        let selected_response = expect_ready(
            handle(ApiRequest {
                action: ApiAction::PlayableActions {
                    player: "bob".to_string(),
                    cards: vec![selected_card],
                },
                viewer: Some("bob".to_string()),
                record: Some(before_retrieval.record.clone()),
                setup: Some(web_setup()),
                first_player: None,
                deck_seed: None,
            })
            .unwrap(),
        );
        assert!(
            selected_response
                .playable_actions
                .iter()
                .all(|action| !matches!(
                    action,
                    WebPlayableAction::Pass { .. }
                        | WebPlayableAction::RetrievePreviousTurnDiscard { .. }
                )),
            "selection-independent actions must disappear for a non-empty selection"
        );

        let decisions_before_retrieval = before_retrieval.record.len();
        let after_retrieval = expect_ready(
            handle(ApiRequest {
                action: ApiAction::RetrievePreviousTurnDiscard {
                    player: "bob".to_string(),
                },
                viewer: Some("bob".to_string()),
                record: Some(before_retrieval.record),
                setup: Some(web_setup()),
                first_player: None,
                deck_seed: None,
            })
            .unwrap(),
        );
        let events = after_retrieval
            .record
            .iter()
            .skip(decisions_before_retrieval)
            .flat_map(|decision| &decision.events)
            .collect::<Vec<_>>();

        assert!(after_retrieval.record.iter().any(|decision| matches!(
            &decision.source,
            crate::application::RecordedDecisionSource::Command {
                command: Command::PassAction { player, .. },
                ..
            } if player == &bob
        )));
        let retrieval_and_pass = events
            .into_iter()
            .filter(|event| {
                matches!(
                    event,
                    GameEvent::DiscardRetrieved { .. } | GameEvent::ActionPassed { .. }
                )
            })
            .collect::<Vec<_>>();
        assert!(matches!(
            retrieval_and_pass.as_slice(),
            [
                GameEvent::DiscardRetrieved { player: retriever, .. },
                GameEvent::ActionPassed { player: passer, reason: PassActionReason::CannotActByStatus }
            ] if retriever == &bob && passer == &bob
        ));
        assert_ne!(after_retrieval.state.current_player.as_deref(), Some("bob"));
        assert_ne!(
            (
                after_retrieval.state.current_player.as_deref(),
                after_retrieval.state.phase.as_str(),
            ),
            (Some("bob"), "ActiveEffects")
        );
    }

    #[test]
    fn tribulation_development_scenario_uses_a_deterministic_starting_hand() {
        let rules = OfficialRules::new();
        let alice = PlayerId::new("alice");
        let bob = PlayerId::new("bob");
        let setup = rules
            .configure_game(
                vec![
                    Player {
                        id: alice.clone(),
                        team: TeamId::new("team:alice"),
                    },
                    Player {
                        id: bob.clone(),
                        team: TeamId::new("team:bob"),
                    },
                ],
                vec![alice.clone(), bob],
                rules
                    .default_rule_modules()
                    .into_iter()
                    .filter(|module| module.as_str() != crate::domain::POUCH_MODULE_ID)
                    .collect(),
            )
            .unwrap();

        let deck_order =
            development_scenario_deck_order(&rules, &setup, &alice, "tribulation-earth-rending")
                .unwrap();
        let mut record = GameRecord::start(setup, deck_order).unwrap();
        advance_to_interactive_decision(&mut record).unwrap();

        let action =
            development_scenario_action(&record, &alice, "tribulation-earth-rending").unwrap();

        assert!(matches!(
            action,
            Some(PlayableAction::PerformFormation(candidate))
                if candidate.formation_id == crate::rules::tribulation::EARTH_RENDING
        ));
    }

    #[test]
    fn pouch_chain_sheep_development_scenario_reaches_chain() {
        let rules = OfficialRules::new();
        let base = GameSetup::two_player(PlayerId::new("alice"), PlayerId::new("bob"), 20);
        let modules = rules.default_rule_modules();
        let setup = rules
            .configure_game(base.players, base.turn_order, modules)
            .unwrap();
        let alice = PlayerId::new("alice");
        assert!(setup.has_rule_module(crate::domain::POUCH_MODULE_ID));
        let deck_order =
            development_scenario_deck_order(&rules, &setup, &alice, "pouch-chain-sheep").unwrap();
        let mut record = GameRecord::start(setup.clone(), deck_order).unwrap();
        complete_pouch_chain_development_preparation(&mut record, &alice).unwrap();
        assert!(record.state().deck_for(&alice).unwrap().iter().any(|card| {
            record
                .state()
                .card_def(*card)
                .is_some_and(|definition| definition.level.value() == 2)
        }));

        let action = development_scenario_action(&record, &alice, "pouch-chain-sheep").unwrap();
        let Some(PlayableAction::PerformFormation(candidate)) = action else {
            panic!("Pouch development scenario should offer Chain")
        };
        assert_eq!(candidate.formation_id, crate::rules::pouch::CHAIN_ID);
        record
            .handle(Command::PerformFormation {
                player: alice.clone(),
                formation_id: candidate.formation_id,
                cards: candidate.cards,
                declared_targets: candidate.declared_targets,
            })
            .unwrap();

        let chain_actions =
            OfficialRules::new().pending_chain_strategy_options(record.state(), &alice);
        assert!(
            chain_actions
                .iter()
                .any(|action| { matches!(action, WebSecretStrategyOption::SheepStealing { .. }) })
        );
        assert!(
            OfficialRules::new()
                .pending_chain_strategy_options(record.state(), &PlayerId::new("bob"))
                .is_empty(),
            "a private Chain choice must not disclose its strategy options to another player"
        );
        let response = response_for(
            &record,
            Viewer::Player(alice),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
            None,
        )
        .unwrap();
        let json = serde_json::to_value(response).unwrap();
        assert!(
            json["state"]["pendingChoice"]["choice"]["strategyOptions"]
                .as_array()
                .is_some_and(|options| !options.is_empty())
        );
        assert!(json["interaction"].get("secretStrategyOptions").is_none());
    }

    #[test]
    fn legal_rusted_forest_returns_only_public_randomness_input() {
        let rules = OfficialRules::new();
        let alice = PlayerId::new("alice");
        let bob = PlayerId::new("bob");
        let setup = rules
            .configure_game(
                vec![
                    Player {
                        id: alice.clone(),
                        team: TeamId::new("team:alice"),
                    },
                    Player {
                        id: bob.clone(),
                        team: TeamId::new("team:bob"),
                    },
                ],
                vec![alice.clone(), bob],
                rules
                    .default_rule_modules()
                    .into_iter()
                    .filter(|module| {
                        !matches!(
                            module.as_str(),
                            crate::domain::POUCH_MODULE_ID | crate::domain::PERSONAL_DECK_MODULE_ID
                        )
                    })
                    .collect(),
            )
            .unwrap();
        let mut used = Vec::new();
        let formation_cards = [
            (Element::Wood, 3),
            (Element::Wood, 4),
            (Element::Metal, 3),
            (Element::Metal, 4),
        ]
        .into_iter()
        .map(|(element, level)| {
            let card = setup
                .card_instances
                .iter()
                .find_map(|instance| {
                    let definition = setup
                        .card_defs
                        .iter()
                        .find(|definition| definition.id == instance.definition)?;
                    (!used.contains(&instance.instance)
                        && definition.element == element
                        && definition.level.value() == level)
                        .then_some(instance.instance)
                })
                .expect("official Deck must contain the Rusted Forest Cards");
            used.push(card);
            card
        })
        .collect::<Vec<_>>();
        let mut deck_order = formation_cards.clone();
        deck_order.extend(
            rules
                .official_deck_order(&setup)
                .unwrap()
                .into_iter()
                .filter(|card| !formation_cards.contains(card)),
        );
        let mut record = GameRecord::start(setup.clone(), deck_order).unwrap();
        advance_to_interactive_decision(&mut record).unwrap();
        assert_eq!(
            record.state().hand(&alice),
            Some(formation_cards.as_slice())
        );

        let request = serde_json::json!({
            "action": {
                "type": "performFormation",
                "player": "alice",
                "formationId": crate::rules::tribulation::RUSTED_FOREST,
                "cards": formation_cards,
            },
            "viewer": "alice",
            "record": record.recorded_decisions(),
            "setup": {
                "players": [
                    { "id": "alice", "team": "team:alice" },
                    { "id": "bob", "team": "team:bob" },
                ],
                "turnOrder": ["alice", "bob"],
                "enabledRuleModules": setup.enabled_rule_modules,
            },
        });
        let response = handle_request_json(&request.to_string())
            .expect("a legal Rusted Forest should return a randomness input request");
        let json: serde_json::Value = serde_json::from_str(&response).unwrap();

        let root_fields = json
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            root_fields,
            ["record", "request", "type"]
                .into_iter()
                .map(str::to_string)
                .collect(),
        );
        assert_eq!(json["type"], "needsRandomness");
        assert!(
            json["record"]
                .as_array()
                .is_some_and(|record| !record.is_empty())
        );
        let request_fields = json["request"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            request_fields,
            ["currentOrder", "operation", "requestId"]
                .into_iter()
                .map(str::to_string)
                .collect(),
        );
        assert_eq!(
            json["request"]["requestId"],
            "tribulation:rusted-forest:1:shared"
        );
        assert_eq!(
            json["request"]["operation"],
            serde_json::json!({"type": "deckShuffle", "deck": "Shared"})
        );
        assert!(json["request"].get("continuation").is_none());
        assert!(json["request"]["currentOrder"].as_array().is_some());
        for player_ready_field in ["state", "events", "playableActions", "interaction"] {
            assert!(json.get(player_ready_field).is_none());
        }
    }

    #[test]
    fn every_named_action_scenario_has_a_repeatable_official_start() {
        let rules = OfficialRules::new();
        let alice = PlayerId::new("alice");
        let bob = PlayerId::new("bob");
        let setup = rules
            .configure_game(
                vec![
                    Player {
                        id: alice.clone(),
                        team: TeamId::new("team:alice"),
                    },
                    Player {
                        id: bob.clone(),
                        team: TeamId::new("team:bob"),
                    },
                ],
                vec![alice.clone(), bob],
                rules
                    .default_rule_modules()
                    .into_iter()
                    .filter(|module| module.as_str() != crate::domain::POUCH_MODULE_ID)
                    .collect(),
            )
            .unwrap();

        for scenario in [
            "hero-schools-transition",
            "spirit-metal",
            "spirit-fire",
            "echo-pure-fire",
            "echo-ringing-metal",
            "echo-split-earth",
            "tribulation-earth-rending",
            "tribulation-rusted-forest",
        ] {
            let first = development_scenario_deck_order(&rules, &setup, &alice, scenario).unwrap();
            let second = development_scenario_deck_order(&rules, &setup, &alice, scenario).unwrap();
            assert_eq!(first, second, "{scenario} must have a fixed starting order");

            let mut record = GameRecord::start(setup.clone(), first).unwrap();
            advance_to_interactive_decision(&mut record).unwrap();
            assert!(
                development_scenario_action(&record, &alice, scenario)
                    .unwrap()
                    .is_some(),
                "{scenario} must reach its official action"
            );
        }
    }

    #[test]
    fn trusted_randomness_requirement_is_owned_by_the_rules_adapter() {
        assert_eq!(
            trusted_random_hand_selection_count(&ApiAction::PerformFormation {
                player: "alice".to_string(),
                formation_id: crate::rules::dark::DARK_CHAOS.to_string(),
                cards: Vec::new(),
                star_substitution_card: None,
                match_option_role: None,
                match_option_card: None,
                match_option_slots: None,
                trusted_random_cards: None,
            }),
            Some(2)
        );
        assert_eq!(
            trusted_random_hand_selection_count(&ApiAction::UseSpiritSkill {
                player: "alice".to_string(),
                skill: crate::domain::SpiritSkill::EvilGaze,
                selected_card: None,
                declared_level: None,
                trusted_random_cards: None,
            }),
            Some(2)
        );
        assert_eq!(
            trusted_random_hand_selection_count(&ApiAction::PassAction {
                reason: PassActionReason::NoCardsInHand,
            }),
            None
        );
    }

    #[test]
    fn public_cards_serialize_structured_rule_facts() {
        let response = handle_request_json(
            r#"{
                "action":{"type":"start"},
                "viewer":"alice",
                "setup":{
                    "players":[
                        {"id":"alice","team":"team:alice"},
                        {"id":"bob","team":"team:bob"}
                    ],
                    "turnOrder":["alice","bob"]
                }
            }"#,
        )
        .expect("start request should succeed");
        let json: serde_json::Value = serde_json::from_str(&response).unwrap();
        let card = &json["state"]["hands"][0]["cards"]["cards"][0];

        assert!(card["element"].as_str().is_some());
        assert!(card["level"].as_u64().is_some());
        assert_eq!(card["secretStrategies"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn start_request_supports_default_on_optional_rules_and_personal_decks() {
        let response = handle_request_json(
            r#"{
                "action":{"type":"start"},
                "viewer":"alice",
                "setup":{
                    "players":[
                        {"id":"alice","team":"team:alice"},
                        {"id":"bob","team":"team:bob"}
                    ],
                    "turnOrder":["alice","bob"],
                    "enabledRuleModules":["discard-retrieval","personal-deck"],
                    "deckLists":[]
                }
            }"#,
        )
        .expect("personal deck start should succeed");
        let json: serde_json::Value = serde_json::from_str(&response).unwrap();

        assert_eq!(
            json["state"]["enabledRuleModules"],
            serde_json::json!(["discard-retrieval", "personal-deck"])
        );
        assert_eq!(json["state"]["playerDecks"][0]["cards"]["count"], 56);
        assert_eq!(json["state"]["playerDecks"][1]["cards"]["count"], 55);
    }

    #[test]
    fn web_hand_exposure_ids_only_describe_visible_current_hand_cards() {
        let alice = PlayerId::new("alice");
        let bob = PlayerId::new("bob");
        let foreign = CardInstanceId::new(1);
        let revealed = CardInstanceId::new(2);
        let private = CardInstanceId::new(3);
        let discarded = CardInstanceId::new(4);
        let retrieved = CardInstanceId::new(5);
        let setup = GameSetup::two_player(alice.clone(), bob.clone(), 30);
        let mut state = GameState::from_setup(&setup);
        state.hands[0].cards = vec![private, revealed, foreign, retrieved];
        state.exposed_foreign_cards.push(foreign);
        state.discard.push(discarded);
        let events = [
            GameEvent::HandRevealed {
                player: alice.clone(),
                cards: vec![revealed, discarded],
            },
            GameEvent::HandInspected {
                viewer: bob.clone(),
                target: alice.clone(),
                cards: vec![private, revealed, foreign],
            },
            GameEvent::CardsMoved {
                card_moves: vec![
                    crate::domain::CardMoveDelta {
                        card: retrieved,
                        from: CardZone::Discard,
                        to: CardZone::Hand(alice.clone()),
                    },
                    crate::domain::CardMoveDelta {
                        card: private,
                        from: CardZone::DeckTop,
                        to: CardZone::Hand(alice.clone()),
                    },
                ],
            },
        ];

        for (viewer, kind, expected) in [
            (
                Viewer::Player(alice),
                "known",
                vec![revealed, foreign, retrieved],
            ),
            (Viewer::Replay, "known", vec![revealed, foreign, retrieved]),
            (Viewer::Player(bob), "partiallyKnown", vec![foreign]),
            (Viewer::Observer, "partiallyKnown", vec![foreign]),
        ] {
            let mut web = WebPublicGameState::from_public(
                crate::public_view::state_for(&state, viewer),
                &HashMap::new(),
                &HashMap::new(),
                &HashMap::new(),
            );
            web.set_exposed_hand_card_ids(&state, &events);
            let json = serde_json::to_value(web).unwrap();
            let hand = &json["hands"][0];
            assert_eq!(hand["cards"]["kind"], kind);
            assert_eq!(hand["exposedCardIds"], serde_json::json!(expected));
            assert_eq!(hand["cards"]["cards"][2]["id"], serde_json::json!(foreign));
            if kind == "known" {
                assert_eq!(hand["cards"]["cards"][0]["id"], serde_json::json!(private));
            } else {
                assert!(hand["cards"]["cards"][0].is_null());
                assert!(hand["cards"]["cards"][1].is_null());
                assert!(hand["cards"]["cards"][3].is_null());
            }
        }
    }

    #[test]
    fn star_state_and_events_are_projected_for_web_clients() {
        let rules = OfficialRules::new();
        let setup = rules
            .configure_game(
                vec![
                    crate::domain::Player {
                        id: PlayerId::new("alice"),
                        team: TeamId::new("team:alice"),
                    },
                    crate::domain::Player {
                        id: PlayerId::new("bob"),
                        team: TeamId::new("team:bob"),
                    },
                ],
                vec![PlayerId::new("alice"), PlayerId::new("bob")],
                vec![RuleModuleId::new(crate::domain::STAR_MODULE_ID)],
            )
            .unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        state.team_stars.push(crate::domain::TeamStar {
            team: TeamId::new("team:alice"),
            star: crate::domain::StarKind::Metal,
        });
        state.star_histories[0].stars = vec![crate::domain::StarKind::Metal];
        let public = crate::public_view::state_for(&state, Viewer::Observer);
        let web = WebPublicGameState::from_public(
            public,
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        );
        let json = serde_json::to_value(web).unwrap();

        assert_eq!(json["teamStars"][0]["star"], "Metal");
        assert_eq!(json["starHistories"][0]["stars"][0], "Metal");
        assert!(json["fiveStarAlignment"].is_null());

        let event = GameEvent::StarSummoned {
            player: PlayerId::new("alice"),
            team: TeamId::new("team:alice"),
            star: crate::domain::StarKind::Metal,
        };
        assert_eq!(
            game_event_presentation(&event, &HashMap::new(), &HashMap::new()),
            (
                "召喚星辰".to_string(),
                "alice 召喚了金星‧太白。".to_string()
            )
        );
    }

    #[test]
    fn spirit_state_and_events_are_projected_for_web_clients() {
        let rules = OfficialRules::new();
        let setup = rules
            .configure_game(
                vec![
                    crate::domain::Player {
                        id: PlayerId::new("alice"),
                        team: TeamId::new("team:alice"),
                    },
                    crate::domain::Player {
                        id: PlayerId::new("bob"),
                        team: TeamId::new("team:bob"),
                    },
                ],
                vec![PlayerId::new("alice"), PlayerId::new("bob")],
                [
                    crate::domain::STAR_MODULE_ID,
                    crate::domain::FIVE_DIRECTIONS_LEGEND_MODULE_ID,
                    crate::domain::HERO_SCHOOLS_MODULE_ID,
                    crate::domain::SPIRIT_MODULE_ID,
                ]
                .into_iter()
                .map(RuleModuleId::new)
                .collect(),
            )
            .unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        state.spirits.push(crate::domain::PlayerSpirit {
            player: PlayerId::new("alice"),
            spirit: crate::domain::SpiritKind::Fire,
            power: 4,
        });
        let interpreted_card = setup.card_instances[0].instance;
        state
            .spirit_level_interpretations
            .push(crate::domain::SpiritLevelInterpretation {
                player: PlayerId::new("alice"),
                skill: Some(crate::domain::SpiritSkill::Glimmer),
                card: interpreted_card,
                level: crate::domain::EffectiveCardLevel::new(3),
                applied_on_turn: state.turn_number,
                interpretation_revision: 1,
            });
        let public = crate::public_view::state_for(&state, Viewer::Observer);
        let web = WebPublicGameState::from_public(
            public,
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        );
        let json = serde_json::to_value(web).unwrap();

        assert_eq!(json["spirits"][0]["player"], "alice");
        assert_eq!(json["spirits"][0]["spirit"], "Fire");
        assert_eq!(json["spirits"][0]["power"], 4);
        assert_eq!(json["cardInterpretations"][0]["type"], "spiritSkill");
        assert_eq!(json["cardInterpretations"][0]["skill"], "Glimmer");
        assert!(json["cardInterpretations"][0]["card"].is_null());
        assert_eq!(json["cardInterpretations"][0]["level"], 3);

        let owner_web = WebPublicGameState::from_public(
            crate::public_view::state_for(&state, Viewer::Player(PlayerId::new("alice"))),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        );
        let owner_json = serde_json::to_value(owner_web).unwrap();
        assert_eq!(
            owner_json["cardInterpretations"][0]["card"]["id"],
            serde_json::to_value(interpreted_card).unwrap()
        );

        let event = GameEvent::SpiritSummoned {
            player: PlayerId::new("alice"),
            previous: None,
            spirit: crate::domain::SpiritKind::Fire,
        };
        assert_eq!(
            game_event_presentation(&event, &HashMap::new(), &HashMap::new()),
            (
                "召喚精靈".to_string(),
                "alice 召喚火精靈，靈力為 2。".to_string()
            )
        );
    }

    #[test]
    fn star_substitution_is_exposed_and_accepted_by_the_web_formation_flow() {
        let substitution = WebStarElementSubstitution {
            card: CardInstanceId::new(42),
            printed_element: crate::domain::Element::Water,
            interpreted_element: crate::domain::Element::Wood,
        };
        let candidate = WebPlayableAction::PerformFormation {
            command_role: crate::rules::MainPhaseCommandRole::Action,
            id: "defense".to_string(),
            name: "防禦".to_string(),
            category: WebFormationCategory::Spell,
            detail: Some(test_action_detail()),
            cards: vec![CardInstanceId::new(7), CardInstanceId::new(42)],
            star_substitution: Some(substitution),
            match_option: None,
        };
        let json = serde_json::to_value(candidate).unwrap();

        assert_eq!(json["commandRole"], "action");
        assert!(json.get("command_role").is_none());
        assert_eq!(json["starSubstitution"]["card"], 42);
        assert_eq!(json["starSubstitution"]["printedElement"], "Water");
        assert_eq!(json["starSubstitution"]["interpretedElement"], "Wood");

        let action: ApiAction = serde_json::from_value(serde_json::json!({
            "type": "performFormation",
            "player": "alice",
            "formationId": "defense",
            "cards": [7, 42],
            "starSubstitutionCard": 42
        }))
        .unwrap();
        assert!(matches!(
            action,
            ApiAction::PerformFormation {
                star_substitution_card: Some(card),
                ..
            } if card == CardInstanceId::new(42)
        ));
    }

    #[test]
    fn start_request_groups_setup_as_player_battle_record() {
        let response = handle_request_json(r#"{"action":{"type":"start"},"viewer":"alice"}"#)
            .expect("start request should succeed");
        let json: serde_json::Value =
            serde_json::from_str(&response).expect("response should be valid JSON");
        let entries = json["battleRecord"]["preparation"]["entries"]
            .as_array()
            .expect("response should contain a preparation group");

        assert!(entries.iter().any(|entry| entry["title"] == "本局規則"));
        assert_eq!(
            json["battleRecord"]["turns"],
            serde_json::json!([{
                "turnNumber": 1,
                "title": "第 1 回合・你",
                "entries": []
            }])
        );
        let record = serde_json::to_string(entries).expect("battle record should serialize");
        assert!(!record.contains("eventType"));
        assert!(!record.contains("DeckPrepared"));
        assert!(!record.contains("CardsDealt"));
    }

    #[test]
    fn battle_record_keeps_automatic_events_after_turn_started_in_the_new_turn() {
        let player = PlayerId::new("p1");
        let decisions = vec![
            RecordedDecision {
                source: RecordedDecisionSource::Command {
                    command_id: crate::domain::CommandId::new(1),
                    command: Command::ChooseInitialPouch {
                        player: player.clone(),
                        card: CardInstanceId::new(1),
                    },
                },
                events: vec![GameEvent::GamePreparationStarted {
                    player_decks: Vec::new(),
                }],
            },
            RecordedDecision {
                source: RecordedDecisionSource::Automatic,
                events: vec![
                    GameEvent::TurnStarted {
                        player: player.clone(),
                        turn_number: 1,
                    },
                    GameEvent::TurnDrawSkipped {
                        player,
                        reason: TurnDrawSkipReason::HandLimitReached,
                    },
                ],
            },
        ];
        let feed = public_decision_feed(&decisions, Viewer::Observer);
        let record = battle_record_for(
            feed,
            &GameState::from_setup(&fixture_setup(&OfficialRules::new(), None).unwrap()),
            None,
            &HashMap::new(),
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );
        assert_eq!(record.turns.len(), 1);
        assert_eq!(record.turns[0].turn_number, 1);
        assert_eq!(record.turns[0].entries[0].title, "略過抽牌");
    }

    #[test]
    fn battle_record_does_not_repeat_the_current_turn_draw_choice_notice() {
        let setup = fixture_setup(&OfficialRules::new(), None).unwrap();
        let actor = setup.players[0].id.clone();
        let other = setup.players[1].id.clone();
        let project = |source, events| {
            battle_record_for(
                PublicDecisionFeed {
                    decisions: vec![PublicDecision {
                        id: "turn-draw".to_string(),
                        turn_number: Some(1),
                        turn_player: Some(actor.clone()),
                        source,
                        events,
                    }],
                },
                &GameState::from_setup(&setup),
                Some(actor.clone()),
                &HashMap::new(),
                &HashMap::new(),
                &PlayerVocabulary::all_official(),
            )
        };
        let draw = || PublicGameEvent::CardsDrawnForTurnDiscardChoice {
            player: actor.clone(),
            drawn_cards: PublicCardRefs::Hidden { count: 3 },
            allowed_discards: PublicCardRefs::Hidden { count: 3 },
        };
        let visible_turn_draw = || PublicGameEvent::ChoiceRequested {
            choice: crate::public_view::PublicPendingChoice::Visible {
                choice_id: ChoiceId::new(1),
                player: actor.clone(),
                reason: PublicPendingChoicePresentation::TurnDrawDiscard,
                choice: PendingChoiceKind::Card {
                    cards: Vec::new(),
                    minimum: 1,
                    maximum: 1,
                    can_decline: false,
                },
            },
        };
        let hidden_turn_draw = || PublicGameEvent::ChoiceRequested {
            choice: crate::public_view::PublicPendingChoice::Hidden {
                player: actor.clone(),
                reason: PublicPendingChoicePresentation::TurnDrawDiscard,
            },
        };

        for record in [
            project(
                PublicDecisionSource::Automatic,
                vec![draw(), visible_turn_draw()],
            ),
            project(
                PublicDecisionSource::Automatic,
                vec![draw(), hidden_turn_draw()],
            ),
            project(
                PublicDecisionSource::Player {
                    player: actor.clone(),
                    kind: PlayerDecisionKind::ChangeProfession,
                },
                vec![draw(), visible_turn_draw()],
            ),
            project(
                PublicDecisionSource::Player {
                    player: actor.clone(),
                    kind: PlayerDecisionKind::ChangeProfession,
                },
                vec![draw(), hidden_turn_draw()],
            ),
        ] {
            let summary = record.turns[0].entries[0].summary.as_deref().unwrap();
            assert!(summary.contains("進行回合抽牌，抽取 3 張牌，需選擇一張捨棄。"));
            assert!(!summary.contains("接著由"));
        }

        let other_player = project(
            PublicDecisionSource::Automatic,
            vec![
                draw(),
                PublicGameEvent::ChoiceRequested {
                    choice: crate::public_view::PublicPendingChoice::Hidden {
                        player: other,
                        reason: PublicPendingChoicePresentation::TurnDrawDiscard,
                    },
                },
            ],
        );
        assert!(
            other_player.turns[0].entries[0]
                .summary
                .as_deref()
                .is_some_and(|summary| summary.ends_with("等待作出選擇。"))
        );

        let no_draw_context = project(PublicDecisionSource::Automatic, vec![hidden_turn_draw()]);
        assert_eq!(
            no_draw_context.turns[0].entries[0].summary.as_deref(),
            Some("等待作出選擇。")
        );

        let visible_generic_choice = project(
            PublicDecisionSource::Automatic,
            vec![PublicGameEvent::ChoiceRequested {
                choice: crate::public_view::PublicPendingChoice::Visible {
                    choice_id: ChoiceId::new(2),
                    player: actor.clone(),
                    reason: PublicPendingChoicePresentation::Chaos,
                    choice: PendingChoiceKind::Card {
                        cards: Vec::new(),
                        minimum: 1,
                        maximum: 1,
                        can_decline: false,
                    },
                },
            }],
        );
        assert_eq!(
            visible_generic_choice.turns[0].entries[0]
                .summary
                .as_deref(),
            Some("等待作出選擇。")
        );

        let visible_specific_choice =
            project(PublicDecisionSource::Automatic, vec![visible_turn_draw()]);
        assert_eq!(
            visible_specific_choice.turns[0].entries[0]
                .summary
                .as_deref(),
            Some("接著由你選擇一張牌捨棄。")
        );

        let consumed_by_other_choice = project(
            PublicDecisionSource::Automatic,
            vec![
                draw(),
                PublicGameEvent::ChoiceRequested {
                    choice: crate::public_view::PublicPendingChoice::Hidden {
                        player: actor.clone(),
                        reason: PublicPendingChoicePresentation::Chaos,
                    },
                },
                hidden_turn_draw(),
            ],
        );
        let summary = consumed_by_other_choice.turns[0].entries[0]
            .summary
            .as_deref()
            .unwrap();
        assert_eq!(summary.matches("等待作出選擇。").count(), 2);
        assert!(!summary.contains("接著由"));
    }

    #[test]
    fn battle_record_preserves_a_turn_boundary_at_the_end_of_a_player_command() {
        let setup = fixture_setup(&OfficialRules::new(), None).unwrap();
        let first = setup.players[0].id.clone();
        let second = setup.players[1].id.clone();
        let decisions = vec![RecordedDecision {
            source: RecordedDecisionSource::Command {
                command_id: crate::domain::CommandId::new(1),
                command: Command::PassAction {
                    player: first,
                    reason: PassActionReason::NoCardsInHand,
                },
            },
            events: vec![GameEvent::TurnStarted {
                player: second.clone(),
                turn_number: 2,
            }],
        }];

        let feed = public_decision_feed(&decisions, Viewer::Observer);
        let record = battle_record_for(
            feed,
            &GameState::from_setup(&setup),
            None,
            &HashMap::new(),
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );

        assert_eq!(record.turns.len(), 1);
        assert_eq!(record.turns[0].turn_number, 2);
        assert_eq!(
            record.turns[0].title,
            format!("第 2 回合・{}", second.as_str())
        );
        assert!(record.turns[0].entries.is_empty());
    }

    #[test]
    fn battle_record_projects_post_turn_boundary_events_as_automatic_outcomes() {
        let setup = fixture_setup(&OfficialRules::new(), None).unwrap();
        let first = setup.players[0].id.clone();
        let second = setup.players[1].id.clone();
        let decisions = vec![RecordedDecision {
            source: RecordedDecisionSource::Command {
                command_id: crate::domain::CommandId::new(1),
                command: Command::PassAction {
                    player: first,
                    reason: PassActionReason::NoCardsInHand,
                },
            },
            events: vec![
                GameEvent::TurnStarted {
                    player: second.clone(),
                    turn_number: 2,
                },
                GameEvent::TurnDrawSkipped {
                    player: second,
                    reason: TurnDrawSkipReason::HandLimitReached,
                },
            ],
        }];

        let feed = public_decision_feed(&decisions, Viewer::Observer);
        let record = battle_record_for(
            feed,
            &GameState::from_setup(&setup),
            None,
            &HashMap::new(),
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );

        assert_eq!(record.turns[0].turn_number, 2);
        assert_eq!(record.turns[0].entries[0].title, "略過抽牌");
    }

    #[test]
    fn battle_record_treats_sole_pass_as_a_reasoned_automatic_outcome() {
        let player = PlayerId::new("p1");
        let decisions = vec![RecordedDecision {
            source: RecordedDecisionSource::Command {
                command_id: crate::domain::CommandId::new(1),
                command: Command::PassAction {
                    player: player.clone(),
                    reason: PassActionReason::NoCardsInHand,
                },
            },
            events: vec![GameEvent::ActionPassed {
                player,
                reason: PassActionReason::NoCardsInHand,
            }],
        }];
        let feed = public_decision_feed(&decisions, Viewer::Observer);
        assert!(matches!(
            feed.decisions[0].source,
            PublicDecisionSource::ForcedPass
        ));
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let record = battle_record_for(
            feed,
            &GameState::from_setup(&setup),
            None,
            &HashMap::new(),
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );
        assert!(record.preparation.entries.iter().any(|entry| {
            entry
                .summary
                .as_deref()
                .is_some_and(|text| text.contains("手中沒有牌"))
        }));
    }

    #[test]
    fn battle_record_enriches_a_player_decision_with_randomness_without_changing_its_id() {
        let setup = fixture_setup(&OfficialRules::new(), None).unwrap();
        let player = setup.players[0].id.clone();
        let decisions = vec![
            RecordedDecision {
                source: RecordedDecisionSource::Automatic,
                events: vec![GameEvent::TurnStarted {
                    player: player.clone(),
                    turn_number: 1,
                }],
            },
            RecordedDecision {
                source: RecordedDecisionSource::Command {
                    command_id: crate::domain::CommandId::new(1),
                    command: Command::ChooseInitialPouch {
                        player: player.clone(),
                        card: CardInstanceId::new(1),
                    },
                },
                events: vec![GameEvent::InitialPouchChosen {
                    player: player.clone(),
                    card: CardInstanceId::new(1),
                }],
            },
            RecordedDecision {
                source: RecordedDecisionSource::Randomness {
                    answer: TrustedRandomnessAnswer {
                        request_id: "r".to_string(),
                        shuffled_order: Vec::new(),
                    },
                },
                events: vec![
                    GameEvent::RandomnessResolved {
                        request_id: "r".to_string(),
                        operation: crate::domain::RandomnessOperation::DeckShuffle {
                            deck: crate::domain::RandomnessDeck::Shared,
                        },
                        shuffled_order: Vec::new(),
                    },
                    GameEvent::HpChanged {
                        change: crate::domain::hp::test_delta(
                            setup.players[0].team.clone(),
                            20,
                            -1,
                            19,
                            -1,
                        ),
                    },
                ],
            },
        ];
        let record = battle_record_for(
            public_decision_feed(&decisions, Viewer::Player(player.clone())),
            &GameState::from_setup(&setup),
            Some(player),
            &HashMap::new(),
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );
        assert_eq!(record.turns[0].entries.len(), 1);
        assert_eq!(record.turns[0].entries[0].id, "decision-2");
        assert!(
            record.turns[0].entries[0]
                .summary
                .as_deref()
                .is_some_and(|summary| summary.contains("生命值減少 1 點，剩餘 19"))
        );
    }

    #[test]
    fn battle_record_terminal_entry_includes_outcome_and_cause_without_debug_rule_id() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let conclusion = crate::domain::GameConclusion::new(
            crate::domain::GameOutcome::Winner(setup.players[0].team.clone()),
            vec![crate::domain::GameEndCause::DirectVictory {
                rule: "internal:win".to_string(),
                team: setup.players[0].team.clone(),
            }],
        );
        let feed = PublicDecisionFeed {
            decisions: vec![PublicDecision {
                id: "decision-1".to_string(),
                turn_number: Some(1),
                turn_player: Some(setup.players[0].id.clone()),
                source: PublicDecisionSource::Automatic,
                events: vec![PublicGameEvent::Public(GameEvent::GameEnded { conclusion })],
            }],
        };
        let record = battle_record_for(
            feed,
            &GameState::from_setup(&setup),
            Some(setup.players[0].id.clone()),
            &HashMap::new(),
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );
        let terminal = record.turns[0].entries.last().unwrap();
        assert_eq!(terminal.title, "對局結束");
        let summary = terminal.summary.as_deref().unwrap();
        assert!(
            summary.contains("我方獲勝") && summary.contains("特殊勝利條件"),
            "{summary}"
        );
        assert!(!summary.contains("internal:win"));
    }

    #[test]
    fn battle_record_uses_viewer_side_labels_and_keeps_redacted_cards_redacted() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let actor = setup.players[0].id.clone();
        let observer_feed = PublicDecisionFeed {
            decisions: vec![PublicDecision {
                id: "decision-1".to_string(),
                turn_number: Some(1),
                turn_player: Some(actor.clone()),
                source: player_decision_source(&Command::PerformFormation {
                    player: actor.clone(),
                    formation_id: "defense".to_string(),
                    cards: vec![CardInstanceId::new(9)],
                    declared_targets: Vec::new(),
                }),
                events: vec![PublicGameEvent::FormationCommitted {
                    player: actor.clone(),
                    formation_id: None,
                    cards: PublicCardRefs::Hidden { count: 1 },
                }],
            }],
        };
        let state = GameState::from_setup(&setup);
        let names = HashMap::from([("defense".to_string(), "幽冥陣".to_string())]);
        let observer = battle_record_for(
            observer_feed.clone(),
            &state,
            None,
            &HashMap::from([(CardInstanceId::new(9), "金 1".to_string())]),
            &names,
            &PlayerVocabulary::all_official(),
        );
        let entry = &observer.turns[0].entries[0];
        let text = entry.summary.as_deref().unwrap();
        assert!(entry.title.contains("施展陣法") && !entry.title.contains("幽冥陣"));
        assert!(text.contains("1 張牌") && !text.contains("金 1") && !text.contains("幽冥陣"));
        let participant = battle_record_for(
            observer_feed,
            &state,
            Some(actor),
            &HashMap::new(),
            &names,
            &PlayerVocabulary::all_official(),
        );
        assert_eq!(participant.turns[0].entries[0].title, "施展陣法");
        assert_eq!(
            participant.turns[0].entries[0].summary.as_deref(),
            Some("使用 1 張牌。")
        );
    }

    #[test]
    fn battle_record_uses_typed_turn_relative_subjects_without_hiding_targets_or_other_actors() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let actor = setup.players[0].id.clone();
        let other = setup.players[1].id.clone();
        let state = GameState::from_setup(&setup);
        let skill_source = |player: PlayerId| {
            player_decision_source(&Command::UseSpiritSkill {
                player,
                skill: SpiritSkill::EvilGaze,
                selected_card: None,
                declared_level: None,
            })
        };
        let project = |source, event| {
            battle_record_for(
                PublicDecisionFeed {
                    decisions: vec![PublicDecision {
                        id: "decision-1".to_string(),
                        turn_number: Some(1),
                        turn_player: Some(actor.clone()),
                        source,
                        events: vec![PublicGameEvent::Public(event)],
                    }],
                },
                &state,
                Some(actor.clone()),
                &HashMap::new(),
                &HashMap::new(),
                &PlayerVocabulary::all_official(),
            )
        };

        let turn_actor = project(
            skill_source(actor.clone()),
            GameEvent::TimedEffectsReduced {
                source: actor.clone(),
                target: other.clone(),
                reductions: Vec::new(),
            },
        );
        assert_eq!(
            turn_actor.turns[0].entries[0].summary.as_deref(),
            Some("使 bob 的 0 個合格時效效果減少一回合或一層。")
        );

        let other_actor = project(
            skill_source(other.clone()),
            GameEvent::TimedEffectsReduced {
                source: other.clone(),
                target: actor.clone(),
                reductions: Vec::new(),
            },
        );
        assert_eq!(
            other_actor.turns[0].entries[0].summary.as_deref(),
            Some("bob使你的 0 個合格時效效果減少一回合或一層。")
        );

        let turn_actor_spirit = project(
            PublicDecisionSource::Automatic,
            GameEvent::SpiritSummoned {
                player: actor.clone(),
                previous: Some(SpiritKind::Water),
                spirit: SpiritKind::Fire,
            },
        );
        assert_eq!(
            turn_actor_spirit.turns[0].entries[0].summary.as_deref(),
            Some("以火精靈取代水精靈，靈力為 2。")
        );

        let other_actor_spirit = project(
            PublicDecisionSource::Automatic,
            GameEvent::SpiritSummoned {
                player: other.clone(),
                previous: Some(SpiritKind::Water),
                spirit: SpiritKind::Fire,
            },
        );
        assert_eq!(
            other_actor_spirit.turns[0].entries[0].summary.as_deref(),
            Some("bob以火精靈取代水精靈，靈力為 2。")
        );

        let actor_as_target = project(
            skill_source(other.clone()),
            GameEvent::HandInspected {
                viewer: other,
                target: actor.clone(),
                cards: Vec::new(),
            },
        );
        assert_eq!(
            actor_as_target.turns[0].entries[0].summary.as_deref(),
            Some("bob檢視了你的手牌。")
        );

        let automatic = project(
            PublicDecisionSource::Automatic,
            GameEvent::JianghuPoisonTicked {
                owner: actor.clone(),
                damage: 2,
                remaining_turns: 1,
                hp_change: crate::domain::hp::test_delta(
                    setup.players[0].team.clone(),
                    20,
                    -2,
                    18,
                    -2,
                ),
            },
        );
        assert_eq!(
            automatic.turns[0].entries[0].summary.as_deref(),
            Some("因中毒扣除 2 點生命，剩餘 1 回合。")
        );
    }

    #[test]
    fn battle_record_lists_cards_used_for_profession_change() {
        let rules = OfficialRules::new();
        let base = fixture_setup(&rules, None).unwrap();
        let setup = rules
            .configure_game(
                base.players,
                base.turn_order,
                vec![RuleModuleId::new(crate::domain::HERO_SCHOOLS_MODULE_ID)],
            )
            .unwrap();
        let labels = rules.card_labels(&setup).unwrap();
        let mut deck_order = rules.official_deck_order(&setup).unwrap();
        let cards = ["金 1", "金 2"].map(|label| {
            let index = deck_order
                .iter()
                .position(|card| labels.get(card).is_some_and(|name| name == label))
                .unwrap();
            deck_order.remove(index)
        });
        let mut record =
            GameRecord::start(setup.clone(), cards.into_iter().chain(deck_order).collect())
                .unwrap();
        advance_to_interactive_decision(&mut record).unwrap();
        record
            .handle(Command::ChangeProfession {
                player: setup.turn_order[0].clone(),
                profession: ProfessionId::new(crate::rules::hero::WARRIOR_ID),
                cards: cards.to_vec(),
            })
            .unwrap();

        let response = response_for(
            &record,
            Viewer::Observer,
            &labels,
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
            None,
        )
        .unwrap();
        let entry = response.battle_record.turns[0]
            .entries
            .iter()
            .find(|entry| entry.title == "由「無職業」轉職為「戰士」")
            .unwrap();
        assert_eq!(entry.summary.as_deref(), Some("使用 金 1、金 2。"));
    }

    #[test]
    fn battle_record_choice_titles_keep_chain_and_earth_rending_decisions_distinct() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let actor = setup.players[0].id.clone();
        let target = setup.players[1].id.clone();
        let pouch_card = CardInstanceId::new(7);
        let source_card = CardInstanceId::new(8);
        let labels = HashMap::from([
            (pouch_card, "土 2".to_string()),
            (source_card, "金 1".to_string()),
        ]);
        let state = GameState::from_setup(&setup);
        let feed = PublicDecisionFeed {
            decisions: vec![
                PublicDecision {
                    id: "chain".to_string(),
                    turn_number: Some(1),
                    turn_player: Some(actor.clone()),
                    source: player_decision_source(&Command::AnswerChoice {
                        player: actor.clone(),
                        choice_id: ChoiceId::new(1),
                        answer: ChoiceAnswer::Chain {
                            decision: crate::domain::ChainPouchDecision::PlaceAndTrigger {
                                pouch_owner: target.clone(),
                                pouch_card,
                                decision: SecretStrategyDecision::NoInput {
                                    source_card,
                                    strategy: SecretStrategy::GoldenCicada,
                                },
                            },
                        },
                    }),
                    events: vec![
                        PublicGameEvent::PouchPlaced {
                            owner: target.clone(),
                            card: Some(pouch_card),
                        },
                        PublicGameEvent::Public(GameEvent::PouchRevealed {
                            player: actor.clone(),
                            owner: None,
                            card: source_card,
                            strategy: SecretStrategy::GoldenCicada,
                        }),
                        crate::public_view::event_for(
                            &GameEvent::PouchConsumed {
                                owner: None,
                                card: source_card,
                            },
                            Viewer::Observer,
                        ),
                    ],
                },
                PublicDecision {
                    id: "earth".to_string(),
                    turn_number: Some(1),
                    turn_player: Some(actor.clone()),
                    source: player_decision_source(&Command::AnswerChoice {
                        player: target.clone(),
                        choice_id: ChoiceId::new(2),
                        answer: ChoiceAnswer::Environment {
                            environment: Element::Fire,
                        },
                    }),
                    events: vec![PublicGameEvent::Public(
                        GameEvent::EarthRendingEnvironmentChosen {
                            environment: Element::Fire,
                        },
                    )],
                },
            ],
        };
        let record = battle_record_for(
            feed.clone(),
            &state,
            Some(setup.players[0].id.clone()),
            &labels,
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );
        let chain_title = &record.turns[0].entries[0].title;
        assert_eq!(chain_title, "將土 2放入bob的錦囊");
        assert_eq!(record.turns[0].entries[1].title, "bob選擇火行環境");
        assert_eq!(record.turns[0].entries[1].summary, None);
        assert_eq!(record.turns[0].entries.len(), 2);
        assert_eq!(
            record.turns[0].entries[0].summary.as_deref(),
            Some("觸發「金蟬」。 捨棄了 金 1。")
        );
        let target_view = battle_record_for(
            feed,
            &state,
            Some(target.clone()),
            &labels,
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );
        assert_eq!(target_view.turns[0].entries[0].title, "將土 2放入你的錦囊");
        assert_eq!(target_view.turns[0].entries[1].title, "你選擇火行環境");
    }

    #[test]
    fn battle_record_never_reads_concealed_chain_cards_from_the_raw_command() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let actor = setup.players[0].id.clone();
        let owner = setup.players[1].id.clone();
        let raw_card = CardInstanceId::new(7);
        let feed = PublicDecisionFeed {
            decisions: vec![PublicDecision {
                id: "concealed-chain".to_string(),
                turn_number: Some(1),
                turn_player: Some(actor.clone()),
                source: player_decision_source(&Command::AnswerChoice {
                    player: actor,
                    choice_id: ChoiceId::new(1),
                    answer: ChoiceAnswer::Chain {
                        decision: crate::domain::ChainPouchDecision::PlaceAndTrigger {
                            pouch_owner: owner.clone(),
                            pouch_card: raw_card,
                            decision: crate::domain::SecretStrategyDecision::SheepStealing {
                                source_card: CardInstanceId::new(8),
                            },
                        },
                    },
                }),
                events: vec![PublicGameEvent::PouchPlaced { owner, card: None }],
            }],
        };
        let record = battle_record_for(
            feed,
            &GameState::from_setup(&setup),
            Some(setup.players[1].id.clone()),
            &HashMap::from([(raw_card, "土 2".to_string())]),
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );
        let entry = &record.turns[0].entries[0];
        assert!(entry.title.contains("作出選擇") && !entry.title.contains("土 2"));
        assert!(
            entry
                .summary
                .as_deref()
                .is_some_and(|text| !text.contains("土 2"))
        );
    }

    #[test]
    fn battle_record_merges_passive_flip_into_triggering_action_and_names_non_empty_card() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let actor = setup.players[0].id.clone();
        let owner = setup.players[1].id.clone();
        let feed = PublicDecisionFeed {
            decisions: vec![PublicDecision {
                id: "attack".to_string(),
                turn_number: Some(1),
                turn_player: Some(actor.clone()),
                source: player_decision_source(&Command::PerformFormation {
                    player: actor.clone(),
                    formation_id: "weapon".to_string(),
                    cards: Vec::new(),
                    declared_targets: Vec::new(),
                }),
                events: vec![PublicGameEvent::Public(GameEvent::PassiveFlipped {
                    owner,
                    incoming_player: actor,
                    passive_id: "defense".to_string(),
                    cards: vec![CardInstanceId::new(3)],
                    outcome: crate::domain::PassiveFlipOutcome::Applied {
                        effect_id: "defense".to_string(),
                        modifications: Vec::new(),
                    },
                })],
            }],
        };
        let record = battle_record_for(
            feed,
            &GameState::from_setup(&setup),
            None,
            &HashMap::from([(CardInstanceId::new(3), "土 3".to_string())]),
            &HashMap::from([
                ("weapon".to_string(), "武器".to_string()),
                ("defense".to_string(), "防禦".to_string()),
            ]),
            &PlayerVocabulary::all_official(),
        );
        assert_eq!(record.turns[0].entries.len(), 1);
        assert!(
            record.turns[0].entries[0]
                .summary
                .as_deref()
                .is_some_and(|text| text.contains("土 3"))
        );
    }

    #[test]
    fn battle_record_lists_all_public_passive_no_effect_grounds_but_keeps_empty_city_concise() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let actor = setup.players[0].id.clone();
        let owner = setup.players[1].id.clone();
        let source = player_decision_source(&Command::PerformFormation {
            player: actor.clone(),
            formation_id: "weapon".to_string(),
            cards: Vec::new(),
            declared_targets: Vec::new(),
        });
        let build = |passive_id: &str, grounds| PublicDecisionFeed {
            decisions: vec![PublicDecision {
                id: passive_id.to_string(),
                turn_number: Some(1),
                turn_player: Some(actor.clone()),
                source: source.clone(),
                events: vec![PublicGameEvent::Public(GameEvent::PassiveFlipped {
                    owner: owner.clone(),
                    incoming_player: actor.clone(),
                    passive_id: passive_id.to_string(),
                    cards: vec![CardInstanceId::new(1)],
                    outcome: crate::domain::PassiveFlipOutcome::NoEffect { grounds },
                })],
            }],
        };
        let names = HashMap::from([
            ("weapon".to_string(), "武器".to_string()),
            ("defense".to_string(), "防禦".to_string()),
        ]);
        let state = GameState::from_setup(&setup);
        let ineffective = battle_record_for(
            build(
                "defense",
                vec![
                    crate::domain::PassiveNoEffectGround::Sealed,
                    crate::domain::PassiveNoEffectGround::NotAnAttack,
                ],
            ),
            &state,
            None,
            &HashMap::new(),
            &names,
            &PlayerVocabulary::all_official(),
        );
        let summary = ineffective.turns[0].entries[0].summary.as_deref().unwrap();
        assert!(summary.contains("已被封印") && summary.contains("不是攻擊"));
        let empty = battle_record_for(
            build(
                "empty-city",
                vec![crate::domain::PassiveNoEffectGround::EmptyCity],
            ),
            &state,
            None,
            &HashMap::new(),
            &names,
            &PlayerVocabulary::all_official(),
        );
        assert_eq!(
            empty.turns[0].entries[0].summary.as_deref().unwrap(),
            format!("{} 的「空城」翻開。", owner.as_str())
        );
    }

    #[test]
    fn battle_record_aggregates_delayed_echo_and_keeps_status_expiry_as_its_own_outcome() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let player = setup.players[0].id.clone();
        let status = PublicDecision {
            id: "status".to_string(),
            turn_number: Some(2),
            turn_player: Some(player.clone()),
            source: PublicDecisionSource::Automatic,
            events: vec![PublicGameEvent::Public(GameEvent::StatusExpired {
                status_id: "temporary".to_string(),
                owner: StatusOwner::Player(player.clone()),
                expired_at: crate::domain::StatusExpiryTiming::TurnStart {
                    player: player.clone(),
                },
            })],
        };
        let echo = PublicDecision {
            id: "echo".to_string(),
            turn_number: Some(2),
            turn_player: Some(player.clone()),
            source: PublicDecisionSource::Automatic,
            events: vec![
                PublicGameEvent::Public(GameEvent::EchoResolutionStarted {
                    schedule: crate::domain::ScheduledEcho {
                        player: player.clone(),
                        melody_id: "echo:ringing-metal".to_string(),
                        due_turn_number: 2,
                    },
                }),
                PublicGameEvent::Public(GameEvent::HpChanged {
                    change: crate::domain::hp::test_delta(
                        setup.players[0].team.clone(),
                        20,
                        -5,
                        15,
                        -5,
                    ),
                }),
                PublicGameEvent::Public(GameEvent::EchoResolutionCompleted {
                    player,
                    melody_id: "echo:ringing-metal".to_string(),
                    due_turn_number: 2,
                }),
            ],
        };
        let record = battle_record_for(
            PublicDecisionFeed {
                decisions: vec![status, echo],
            },
            &GameState::from_setup(&setup),
            Some(setup.players[0].id.clone()),
            &HashMap::new(),
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );
        assert_eq!(record.turns[0].entries.len(), 2);
        assert_eq!(record.turns[0].entries[0].title, "狀態結束");
        assert_eq!(record.turns[0].entries[1].title, "迴響");
        assert!(
            record.turns[0].entries[1]
                .summary
                .as_deref()
                .is_some_and(|text| text.contains("減少 5 點，剩餘 15"))
        );
    }

    #[test]
    fn battle_record_preparation_keeps_each_initial_pouch_and_completion_separate() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let first = setup.players[0].id.clone();
        let second = setup.players[1].id.clone();
        let decisions = vec![
            RecordedDecision {
                source: RecordedDecisionSource::Command {
                    command_id: crate::domain::CommandId::new(1),
                    command: Command::ChooseInitialPouch {
                        player: first.clone(),
                        card: CardInstanceId::new(1),
                    },
                },
                events: vec![GameEvent::InitialPouchChosen {
                    player: first,
                    card: CardInstanceId::new(1),
                }],
            },
            RecordedDecision {
                source: RecordedDecisionSource::Command {
                    command_id: crate::domain::CommandId::new(2),
                    command: Command::ChooseInitialPouch {
                        player: second.clone(),
                        card: CardInstanceId::new(2),
                    },
                },
                events: vec![GameEvent::InitialPouchChosen {
                    player: second,
                    card: CardInstanceId::new(2),
                }],
            },
            RecordedDecision {
                source: RecordedDecisionSource::Automatic,
                events: vec![GameEvent::GamePreparationCompleted],
            },
        ];
        let record = battle_record_for(
            public_decision_feed(&decisions, Viewer::Observer),
            &GameState::from_setup(&setup),
            None,
            &HashMap::new(),
            &HashMap::new(),
            &PlayerVocabulary::all_official(),
        );
        assert_eq!(record.preparation.entries.len(), 4);
        assert_eq!(record.preparation.entries[3].title, "準備完成");
    }

    #[test]
    fn finished_game_status_uses_the_stable_web_value() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        state.status = crate::domain::GameStatus::Finished {
            conclusion: crate::domain::GameConclusion::new(
                crate::domain::GameOutcome::Winner(setup.players[0].team.clone()),
                vec![crate::domain::GameEndCause::DirectVictory {
                    rule: "test".to_string(),
                    team: setup.players[0].team.clone(),
                }],
            ),
        };
        let mut web_state = WebPublicGameState::from_public(
            crate::public_view::state_for(&state, Viewer::Player(setup.players[0].id.clone())),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        );
        let conclusion = match &state.status {
            crate::domain::GameStatus::Finished { conclusion } => conclusion.clone(),
            _ => unreachable!("finished state was just assigned"),
        };
        web_state.set_terminal_resolution(terminal_resolution_for(
            &[RecordedDecision {
                source: RecordedDecisionSource::Randomness {
                    answer: TrustedRandomnessAnswer {
                        request_id: "test-randomness".to_string(),
                        shuffled_order: Vec::new(),
                    },
                },
                events: vec![GameEvent::GameEnded { conclusion }],
            }],
            Viewer::Player(setup.players[0].id.clone()),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        ));
        let json = serde_json::to_value(web_state).expect("web state should serialize");

        assert_eq!(json["status"], "Finished");
        assert_eq!(json["winnerTeam"], setup.players[0].team.as_str());
        assert_eq!(
            json["initialHp"],
            serde_json::json!([
                { "team": setup.players[0].team.as_str(), "hp": setup.hp[0].hp },
                { "team": setup.players[1].team.as_str(), "hp": setup.hp[1].hp },
            ])
        );
        assert!(json.get("initial_hp").is_none());
        assert_eq!(json["terminalResolution"]["type"], "automatic");
        assert_eq!(json["terminalResolution"]["label"], "自動效果結算");
        assert!(json.get("terminal_resolution").is_none());
        assert_eq!(
            json["gameConclusion"],
            serde_json::json!({
                "outcome": {
                    "type": "winner",
                    "team": setup.players[0].team.as_str(),
                },
                "causes": [{
                    "type": "directVictory",
                    "rule": "test",
                    "team": setup.players[0].team.as_str(),
                }],
            })
        );
    }

    #[test]
    fn initial_pouch_selection_uses_the_exact_camel_case_public_contract() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        let alice = setup.players[0].id.clone();
        let bob = setup.players[1].id.clone();
        state.status = crate::domain::GameStatus::Preparing {
            stage: crate::domain::GamePreparationStage::InitialPouchSelection,
        };
        state.pouches.push(crate::domain::PlayerPouch {
            owner: alice.clone(),
            card: CardInstanceId::new(1),
            known_by: vec![alice],
        });

        let web_state = WebPublicGameState::from_public(
            crate::public_view::state_for(&state, Viewer::Player(bob.clone())),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        );
        let json = serde_json::to_value(web_state).unwrap();

        assert_eq!(
            json["initialPouchSelection"]["remainingPlayers"],
            serde_json::json!([bob.as_str()])
        );
        assert!(json.get("initial_pouch_selection").is_none());
        assert!(json.get("preparationPlayer").is_none());
    }

    #[test]
    fn last_completed_turn_discards_use_the_exact_camel_case_public_contract() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        let alice = setup.players[0].id.clone();
        let bob = setup.players[1].id.clone();
        let alice_card = setup.card_instances[0].instance;
        let bob_card = setup.card_instances[1].instance;
        state.turn_number = 6;
        state.current_turn_index = 0;
        state.last_turn_discard_by_player.insert(
            alice.clone(),
            crate::domain::LastTurnDiscard {
                card: alice_card,
                turn_number: 4,
            },
        );
        state.last_turn_discard_by_player.insert(
            bob.clone(),
            crate::domain::LastTurnDiscard {
                card: bob_card,
                turn_number: 5,
            },
        );

        let web_state = WebPublicGameState::from_public(
            crate::public_view::state_for(&state, Viewer::Observer),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        );
        let json = serde_json::to_value(web_state).unwrap();

        assert_eq!(
            json["lastCompletedTurnDiscards"][0]["player"],
            alice.as_str()
        );
        assert_eq!(
            json["lastCompletedTurnDiscards"][0]["card"]["id"],
            alice_card.as_u64()
        );
        assert_eq!(json["lastCompletedTurnDiscards"][0]["turnNumber"], 4);
        assert_eq!(json["lastCompletedTurnDiscards"][1]["player"], bob.as_str());
        assert_eq!(
            json["lastCompletedTurnDiscards"][1]["card"]["id"],
            bob_card.as_u64()
        );
        assert_eq!(json["lastCompletedTurnDiscards"][1]["turnNumber"], 5);
        assert!(json.get("last_completed_turn_discards").is_none());
    }

    #[test]
    fn shared_environment_is_projected_as_public_web_state() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        state.environment = Some(crate::domain::Element::Water);
        let web_state = WebPublicGameState::from_public(
            crate::public_view::state_for(&state, Viewer::Observer),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        );
        let json = serde_json::to_value(web_state).expect("web state should serialize");

        assert_eq!(json["environment"], "Water");
    }

    #[test]
    fn status_owner_and_numbered_duration_use_the_web_contract() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        state.statuses.push(crate::domain::StatusEffect {
            id: "cannot-act-alice".to_string(),
            owner: StatusOwner::Player(PlayerId::new("alice")),
            kind: "CannotAct".to_string(),
            value: None,
            duration: crate::domain::StatusDuration::Permanent,
        });
        state.statuses.push(crate::domain::StatusEffect {
            id: "cannot-act-bob".to_string(),
            owner: StatusOwner::Player(PlayerId::new("bob")),
            kind: "CannotAct".to_string(),
            value: None,
            duration: crate::domain::StatusDuration::UntilTurnEndNumber {
                player: PlayerId::new("bob"),
                turn_number: 9,
            },
        });
        let web_state = WebPublicGameState::from_public(
            crate::public_view::state_for(&state, Viewer::Player(PlayerId::new("alice"))),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        );
        let json = serde_json::to_value(web_state).expect("web state should serialize");

        assert_eq!(json["statuses"][0]["owner"]["kind"], "player");
        assert_eq!(json["statuses"][0]["owner"]["id"], "alice");
        assert_eq!(json["statuses"][0]["presentation"], "cannotAct");
        assert_eq!(json["statuses"][0]["duration"]["type"], "permanent");
        assert_eq!(
            json["statuses"][1]["duration"]["type"],
            "untilTurnEndNumber"
        );
        assert_eq!(json["statuses"][1]["duration"]["player"], "bob");
        assert_eq!(json["statuses"][1]["duration"]["turnNumber"], 9);
        assert!(json["statuses"][1]["duration"].get("turn_number").is_none());
    }

    #[test]
    fn profession_is_projected_with_inherited_ability_summary() {
        let rules = OfficialRules::new();
        let setup = rules
            .configure_game(
                vec![
                    Player {
                        id: PlayerId::new("alice"),
                        team: TeamId::new("team:alice"),
                    },
                    Player {
                        id: PlayerId::new("bob"),
                        team: TeamId::new("team:bob"),
                    },
                ],
                vec![PlayerId::new("alice"), PlayerId::new("bob")],
                vec![RuleModuleId::new(crate::domain::HERO_SCHOOLS_MODULE_ID)],
            )
            .unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        state.professions.push(crate::domain::PlayerProfession {
            player: PlayerId::new("alice"),
            profession: ProfessionId::new("hero"),
        });
        let web_state = WebPublicGameState::from_public(
            crate::public_view::state_for(&state, Viewer::Observer),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        );
        let json = serde_json::to_value(web_state).expect("web state should serialize");

        assert_eq!(json["professions"][0]["name"], "勇者");
        assert_eq!(
            json["professions"][0]["abilities"]
                .as_array()
                .unwrap()
                .len(),
            8
        );
        assert_eq!(json["professionCatalog"].as_array().unwrap().len(), 18);
        assert_eq!(json["professionCatalog"][2]["name"], "勇者");
        assert_eq!(json["professionCatalog"][2]["parentName"], "戰神");
        assert!(
            json["professionCatalog"][2]["formations"]
                .as_array()
                .is_some_and(|formations| formations
                    .iter()
                    .any(|formation| { formation["name"] == "落光斬" }))
        );
    }

    #[test]
    fn profession_catalog_is_absent_when_hero_schools_is_disabled() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let web_state = WebPublicGameState::from_public(
            crate::public_view::state_for(
                &crate::domain::GameState::from_setup(&setup),
                Viewer::Observer,
            ),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
        );
        let json = serde_json::to_value(web_state).expect("web state should serialize");

        assert_eq!(json["professionCatalog"], serde_json::json!([]));
    }

    #[test]
    fn formation_command_round_trips_exact_web_keys() {
        let json = serde_json::json!({
            "type": "performFormation",
            "player": "alice",
            "formationId": "defense",
            "cards": [1, 2],
            "starSubstitutionCard": 1,
            "matchOptionRole": "attack",
            "matchOptionCard": 2,
            "matchOptionSlots": 1,
            "trustedRandomCards": [3],
        });
        let action: ApiAction = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(action).unwrap(), json);
    }

    #[test]
    fn profession_ability_action_uses_the_web_camel_case_contract() {
        let action = WebPlayableAction::ActivateProfessionAbility {
            command_role: crate::rules::MainPhaseCommandRole::ActiveEffect,
            id: "illusion".to_string(),
            name: "幻術".to_string(),
            detail: Some(test_action_detail()),
            cards: vec![CardInstanceId::new(1), CardInstanceId::new(2)],
            target_card: Some(CardInstanceId::new(3)),
            declared_element: Some("Water".to_string()),
            declared_level: Some(4),
            input_requirement: None,
        };
        let json = serde_json::to_value(action).expect("action should serialize");

        assert_eq!(json["commandRole"], "activeEffect");
        assert!(json.get("command_role").is_none());
        assert_eq!(json["targetCard"], 3);
        assert_eq!(json["declaredElement"], "Water");
        assert_eq!(json["declaredLevel"], 4);
        assert!(json.get("target_card").is_none());

        let illusion = WebPlayableAction::ActivateProfessionAbility {
            command_role: crate::rules::MainPhaseCommandRole::ActiveEffect,
            id: "illusion".to_string(),
            name: "幻術".to_string(),
            detail: Some(test_action_detail()),
            cards: vec![CardInstanceId::new(1), CardInstanceId::new(2)],
            target_card: None,
            declared_element: None,
            declared_level: None,
            input_requirement: Some(crate::rules::ActionInputRequirement::VirtualFormationCard {
                elements: vec![
                    crate::domain::Element::Metal,
                    crate::domain::Element::Wood,
                    crate::domain::Element::Water,
                    crate::domain::Element::Fire,
                    crate::domain::Element::Earth,
                ],
                levels: vec![1, 2, 3, 4, 5],
            }),
        };
        let illusion = serde_json::to_value(illusion).unwrap();
        assert!(illusion["targetCard"].is_null());
        assert!(illusion["declaredElement"].is_null());
        assert!(illusion["declaredLevel"].is_null());
        assert_eq!(
            illusion["inputRequirement"],
            serde_json::json!({
                "type": "virtualFormationCard",
                "elements": ["Metal", "Wood", "Water", "Fire", "Earth"],
                "levels": [1, 2, 3, 4, 5],
            })
        );
        assert!(illusion.get("input_requirement").is_none());
    }

    #[test]
    fn action_without_a_contextual_supplement_serializes_null_detail() {
        let action = WebPlayableAction::ChangeProfession {
            command_role: crate::rules::MainPhaseCommandRole::Action,
            id: "hero:warrior".to_string(),
            name: "戰士".to_string(),
            detail: None,
            cards: vec![CardInstanceId::new(1)],
        };
        let json = serde_json::to_value(action).expect("action should serialize");

        assert!(json["detail"].is_null());
    }

    #[test]
    fn card_movement_summary_names_only_cards_visible_to_the_viewer() {
        let labels = HashMap::from([
            (CardInstanceId::new(7), "火 5".to_string()),
            (CardInstanceId::new(8), "水 3".to_string()),
        ]);
        let known = PublicGameEvent::CardsMoved {
            cards: PublicCardRefs::Known(vec![CardInstanceId::new(7), CardInstanceId::new(8)]),
        };
        assert_eq!(
            event_presentation(&known, &labels, &HashMap::new()).1,
            "火 5、水 3 移動到新的區域。"
        );

        let partially_known = PublicGameEvent::CardsMoved {
            cards: PublicCardRefs::PartiallyKnown {
                cards: vec![Some(CardInstanceId::new(7)), None],
            },
        };
        assert_eq!(
            event_presentation(&partially_known, &labels, &HashMap::new()).1,
            "火 5 與 1 張未公開牌移動到新的區域。"
        );

        let hidden = PublicGameEvent::CardsMoved {
            cards: PublicCardRefs::Hidden { count: 2 },
        };
        let hidden_summary = event_presentation(&hidden, &labels, &HashMap::new()).1;
        assert_eq!(hidden_summary, "有 2 張牌移動到新的區域。");
        assert!(!hidden_summary.contains("火 5"));
        assert!(!hidden_summary.contains("水 3"));
    }

    #[test]
    fn response_includes_zero_card_profession_abilities() {
        let rules = OfficialRules::new();
        let alice = PlayerId::new("alice");
        let bob = PlayerId::new("bob");
        let setup = rules
            .configure_game(
                vec![
                    Player {
                        id: alice.clone(),
                        team: TeamId::new("team:alice"),
                    },
                    Player {
                        id: bob.clone(),
                        team: TeamId::new("team:bob"),
                    },
                ],
                vec![alice.clone(), bob],
                rules.default_rule_modules(),
            )
            .unwrap();
        let deck_order = rules.official_deck_order(&setup).unwrap();
        let mut record = GameRecord::start(setup.clone(), deck_order).unwrap();
        record.fixture_state_mut().phase = Phase::ActiveEffects;
        record
            .fixture_state_mut()
            .professions
            .push(crate::domain::PlayerProfession {
                player: alice.clone(),
                profession: ProfessionId::new(crate::rules::jianghu::QI_GRANDMASTER_ID),
            });

        let response = response_for(
            &record,
            Viewer::Player(alice),
            &rules.card_labels(&setup).unwrap(),
            &card_facts_for_setup(&setup),
            &rules.formation_names(&setup).unwrap(),
            None,
        )
        .unwrap();
        let json = serde_json::to_value(response).unwrap();

        assert!(
            json["playableActions"]
                .as_array()
                .is_some_and(|actions| actions.iter().any(|action| {
                    action["type"] == "activateProfessionAbility"
                        && action["id"] == "jianghu:dancing-yang-art"
                        && action["cards"] == serde_json::json!([])
                }))
        );
    }

    #[test]
    fn typed_choice_and_randomness_actions_use_the_web_camel_case_contract() {
        let choice: ApiAction = serde_json::from_value(serde_json::json!({
            "type": "answerChoice",
            "player": "alice",
            "choiceId": 7,
            "answer": {
                "type": "formation",
                "formationId": "echo:melody"
            }
        }))
        .unwrap();
        assert_eq!(
            serde_json::to_value(&choice).unwrap(),
            serde_json::json!({
                "type": "answerChoice",
                "player": "alice",
                "choiceId": 7,
                "answer": {
                    "type": "formation",
                    "formationId": "echo:melody"
                }
            })
        );
        assert!(matches!(
            choice,
            ApiAction::AnswerChoice {
                choice_id,
                answer: ChoiceAnswer::Formation { formation_id },
                ..
            } if choice_id == ChoiceId::new(7) && formation_id == "echo:melody"
        ));

        let randomness: ApiAction = serde_json::from_value(serde_json::json!({
            "type": "resolveRandomness",
            "requestId": "shuffle-1",
            "shuffledOrder": [3, 1, 2]
        }))
        .unwrap();
        assert!(matches!(
            randomness,
            ApiAction::ResolveRandomness {
                request_id,
                shuffled_order,
            } if request_id == "shuffle-1"
                && shuffled_order == vec![
                    CardInstanceId::new(3),
                    CardInstanceId::new(1),
                    CardInstanceId::new(2),
                ]
        ));
    }

    #[test]
    fn start_request_accepts_bob_as_first_player() {
        let response = handle_request_json(
            r#"{"action":{"type":"start"},"viewer":"bob","firstPlayer":"bob"}"#,
        )
        .expect("start request should succeed");

        assert!(response.contains(r#""currentPlayer":"bob""#));
        assert!(response.contains(r#""turnOrder":["bob","alice"]"#));
    }

    #[test]
    fn start_request_shuffles_deck_by_seed_before_dealing() {
        let rules = OfficialRules::new();
        let setup = fixture_setup(&rules, None).unwrap();
        let sorted_deck = rules.official_deck_order(&setup).unwrap();
        let first_shuffle = deck_order_for_start(&rules, &setup, Some("seed-a")).unwrap();
        let same_shuffle = deck_order_for_start(&rules, &setup, Some("seed-a")).unwrap();
        let different_shuffle = deck_order_for_start(&rules, &setup, Some("seed-b")).unwrap();

        assert_ne!(first_shuffle, sorted_deck);
        assert_eq!(first_shuffle, same_shuffle);
        assert_ne!(first_shuffle, different_shuffle);
    }

    #[test]
    fn start_request_accepts_four_player_team_setup() {
        let response = handle_request_json(
            r#"{
                "action":{"type":"start"},
                "viewer":"p3",
                "deckSeed":"team-seed",
                "setup":{
                    "players":[
                        {"id":"p1","team":"team-a"},
                        {"id":"p2","team":"team-b"},
                        {"id":"p3","team":"team-a"},
                        {"id":"p4","team":"team-b"}
                    ],
                    "turnOrder":["p1","p2","p3","p4"]
                }
            }"#,
        )
        .expect("four-player start request should succeed");

        assert!(response.contains(r#""currentPlayer":"p1""#));
        assert!(response.contains(r#""turnOrder":["p1","p2","p3","p4"]"#));
        assert!(response.contains(r#""id":"p3","team":"team-a""#));
    }

    #[test]
    fn playable_action_embeds_typed_detail_without_the_shallow_contract() {
        let start = handle_request_json(r#"{"action":{"type":"start"},"viewer":"alice"}"#)
            .expect("start request should succeed");
        let start: serde_json::Value =
            serde_json::from_str(&start).expect("start response should be valid JSON");
        let first_card = start["state"]["hands"]
            .as_array()
            .and_then(|hands| {
                hands
                    .iter()
                    .find(|hand| hand["player"] == "alice")
                    .and_then(|hand| hand["cards"]["cards"].as_array())
                    .and_then(|cards| cards.first())
                    .and_then(|card| card["id"].as_u64())
            })
            .expect("alice should have a visible card");
        let request = serde_json::json!({
            "action": {
                "type": "playableActions",
                "player": "alice",
                "cards": [first_card],
            },
            "viewer": "alice",
            "record": start["record"].clone(),
        });

        let response = handle_request_json(&request.to_string())
            .expect("playable formations request should succeed");
        let response: serde_json::Value =
            serde_json::from_str(&response).expect("response should be valid JSON");
        let candidate = &response["playableActions"][0];
        assert_eq!(candidate["type"], "performFormation");
        assert_eq!(candidate["commandRole"], "action");
        assert_eq!(candidate["cards"], serde_json::json!([first_card]));
        assert!(candidate.get("summary").is_none());
        assert!(candidate.get("policy").is_none());
        assert_eq!(
            candidate["detail"]["consequences"][0]["effect"]["type"],
            "attack"
        );
        assert_eq!(
            candidate["detail"]["consequences"]
                .as_array()
                .expect("detail consequences should be an array")
                .len(),
            1
        );
    }

    #[test]
    fn action_details_are_owner_scoped_and_never_projected_to_another_player() {
        let start = handle_request_json(r#"{"action":{"type":"start"},"viewer":"alice"}"#)
            .expect("start request should succeed");
        let start: serde_json::Value = serde_json::from_str(&start).unwrap();
        let card = start["state"]["hands"]
            .as_array()
            .and_then(|hands| hands.iter().find(|hand| hand["player"] == "alice"))
            .and_then(|hand| hand["cards"]["cards"].as_array())
            .and_then(|cards| cards.first())
            .and_then(|card| card["id"].as_u64())
            .expect("alice should have one visible Card");
        let request = serde_json::json!({
            "action": { "type": "playableActions", "player": "alice", "cards": [card] },
            "viewer": "bob",
            "record": start["record"].clone(),
        });

        let response = handle_request_json(&request.to_string()).expect("request should succeed");
        let response: serde_json::Value = serde_json::from_str(&response).unwrap();
        assert_eq!(response["playableActions"], serde_json::json!([]));
    }

    #[test]
    fn pass_reason_is_returned_by_playable_actions() {
        let setup = fixture_setup(&OfficialRules::new(), None).unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        state.phase = Phase::ActiveEffects;
        let current = state.current_player().cloned().unwrap();
        state.hand_mut(&current).unwrap().clear();

        let actions = OfficialRules::new()
            .playable_actions(&state, &current, &[])
            .unwrap();
        assert_eq!(
            actions,
            vec![PlayableAction::Pass {
                reason: PassActionReason::NoCardsInHand,
            }]
        );
        let json = serde_json::to_value(web_playable_action(actions[0].clone())).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "type": "pass",
                "commandRole": "action",
                "detail": null,
                "reason": "NoCardsInHand",
            })
        );
    }

    #[test]
    fn pass_is_not_offered_while_a_formation_requirement_is_active() {
        let setup = fixture_setup(&OfficialRules::new(), None).unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        state.phase = Phase::ActiveEffects;
        let current = state.current_player().cloned().unwrap();
        state.hand_mut(&current).unwrap().clear();
        state
            .formation_requirements
            .push(crate::domain::FormationRequirement {
                player: current.clone(),
                physical_card: None,
                virtual_card: None,
                allowed_formation_scope: vec!["base".to_string()],
                applied_on_turn: state.turn_number,
            });

        assert!(
            OfficialRules::new()
                .playable_actions(&state, &current, &[])
                .unwrap()
                .iter()
                .all(|action| !matches!(action, PlayableAction::Pass { .. }))
        );
    }

    #[test]
    fn card_choice_serializes_exact_bounds_and_the_choice_id() {
        let choice = crate::public_view::PublicPendingChoice::Visible {
            choice_id: ChoiceId::new(7),
            player: PlayerId::new("alice"),
            reason: PublicPendingChoicePresentation::Chaos,
            choice: PendingChoiceKind::Card {
                cards: vec![CardInstanceId::new(1), CardInstanceId::new(2)],
                minimum: 2,
                maximum: 2,
                can_decline: false,
            },
        };
        let web_choice =
            WebPendingChoice::from_public(choice, &HashMap::new(), &HashMap::new(), &[]);
        let json = serde_json::to_value(web_choice).expect("choice should serialize");

        assert_eq!(json["visibility"], "visible");
        assert_eq!(json["choiceId"], 7);
        assert_eq!(json["reason"]["type"], "chaos");
        assert_eq!(json["choice"]["type"], "card");
        assert_eq!(json["choice"]["minimum"], 2);
        assert_eq!(json["choice"]["maximum"], 2);
    }

    #[test]
    fn sheep_choice_serializes_separate_camel_case_card_piles() {
        let choice = crate::public_view::PublicPendingChoice::Visible {
            choice_id: ChoiceId::new(8),
            player: PlayerId::new("alice"),
            reason: PublicPendingChoicePresentation::SheepStealing,
            choice: PendingChoiceKind::SheepStealing {
                source_card: CardInstanceId::new(9),
                owner: Some(PlayerId::new("alice")),
                deck_cards: vec![CardInstanceId::new(1), CardInstanceId::new(2)],
                discard_cards: vec![CardInstanceId::new(3), CardInstanceId::new(4)],
            },
        };
        let web_choice =
            WebPendingChoice::from_public(choice, &HashMap::new(), &HashMap::new(), &[]);
        let json = serde_json::to_value(web_choice).expect("choice should serialize");

        assert_eq!(json["choice"]["type"], "sheepStealing");
        assert_eq!(json["choice"]["deckCards"].as_array().unwrap().len(), 2);
        assert_eq!(json["choice"]["discardCards"].as_array().unwrap().len(), 2);
        assert!(json["choice"].get("deck_cards").is_none());
        assert!(json["choice"].get("discard_cards").is_none());
    }

    #[test]
    fn split_earth_choice_serializes_camel_case_formation_groups() {
        let choice = crate::public_view::PublicPendingChoice::Visible {
            choice_id: ChoiceId::new(9),
            player: PlayerId::new("alice"),
            reason: PublicPendingChoicePresentation::EchoSplitEarthFormation,
            choice: PendingChoiceKind::Formation {
                formations: vec!["weapon".to_string(), "echo:split-earth".to_string()],
                can_decline: false,
            },
        };
        let web_choice = WebPendingChoice::from_public(
            choice,
            &HashMap::new(),
            &HashMap::new(),
            &[RuleModuleId::new(crate::domain::ECHO_MODULE_ID)],
        );
        let json = serde_json::to_value(web_choice).expect("choice should serialize");

        assert_eq!(
            json["choice"]["formationGroups"],
            serde_json::json!([
                {
                    "ruleModuleId": null,
                    "formations": [{ "id": "weapon", "name": "武器" }]
                },
                {
                    "ruleModuleId": "echo",
                    "formations": [{ "id": "echo:split-earth", "name": "宮調‧裂土" }]
                }
            ])
        );
        assert!(json["choice"].get("formation_groups").is_none());
        assert!(
            json["choice"]["formationGroups"][0]
                .get("rule_module_id")
                .is_none()
        );
    }

    #[test]
    fn hidden_card_refs_use_plain_player_facing_copy() {
        assert_eq!(
            card_refs_summary(&PublicCardRefs::Hidden { count: 5 }, &HashMap::new()),
            "5 張牌"
        );
    }

    #[test]
    fn pending_randomness_web_contract_uses_camel_case_and_exposes_only_the_operation_kind() {
        let json = serde_json::to_value(WebPendingRandomness {
            request_id: "shuffle-1".to_string(),
            deck: "player:alice".to_string(),
            operation: "discardShuffle".to_string(),
            card_count: 3,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "requestId": "shuffle-1",
                "deck": "player:alice",
                "operation": "discardShuffle",
                "cardCount": 3
            })
        );
        assert!(json.get("currentOrder").is_none());
    }

    #[test]
    fn turn_draw_records_use_rulebook_terms() {
        let labels = HashMap::from([(CardInstanceId::new(1), "金 1".to_string())]);
        let draw = GameEvent::CardsDrawnForTurnDiscardChoice {
            player: PlayerId::new("alice"),
            drawn_cards: vec![CardInstanceId::new(1)],
            allowed_discards: vec![CardInstanceId::new(1)],
        };
        let discard = GameEvent::TurnDiscardChosen {
            player: PlayerId::new("alice"),
            discard: CardInstanceId::new(1),
        };

        assert_eq!(
            game_event_presentation(&draw, &labels, &HashMap::new()),
            (
                "回合抽牌".to_string(),
                "alice 進行回合抽牌，抽取 金 1，需選擇一張捨棄。".to_string()
            )
        );
        assert_eq!(
            game_event_presentation(&discard, &labels, &HashMap::new()),
            ("捨棄".to_string(), "alice 捨棄了 金 1。".to_string())
        );
    }

    #[test]
    fn attack_record_reports_damage_to_the_players_shield() {
        let formation_names = HashMap::from([("weapon".to_string(), "武器".to_string())]);
        let event = GameEvent::AttackResolved {
            attacker: PlayerId::new("alice"),
            target: PlayerId::new("bob"),
            formation_id: "weapon".to_string(),
            used_cards: Vec::new(),
            point_breakdown: crate::domain::AttackPointBreakdown {
                base_points: 12,
                environment_effect: crate::domain::EnvironmentAttackEffect::None,
                interaction: crate::domain::ElementInteraction::None,
                damage_transform: crate::domain::DamageTransform::NormalDamage,
                final_amount: 12,
            },
            hp_changes: Vec::new(),
            shield_change: Some(crate::domain::ShieldChangeDelta {
                player: PlayerId::new("bob"),
                old_value: 30,
                delta: -24,
                new_value: 6,
            }),
            card_moves: Vec::new(),
            elemental_context_update: None,
        };

        assert_eq!(
            game_event_presentation(&event, &HashMap::new(), &formation_names),
            (
                "攻擊結算".to_string(),
                "alice 以「武器」攻擊 bob，bob 的防護罩減少 24 點，剩餘 6。".to_string()
            )
        );
    }

    #[test]
    fn empty_city_record_only_states_that_it_flipped() {
        let event = GameEvent::PassiveFlipped {
            owner: PlayerId::new("alice"),
            incoming_player: PlayerId::new("bob"),
            passive_id: "empty-city".to_string(),
            cards: vec![CardInstanceId::new(1), CardInstanceId::new(2)],
            outcome: crate::domain::PassiveFlipOutcome::NoEffect {
                grounds: vec![crate::domain::PassiveNoEffectGround::EmptyCity],
            },
        };

        assert_eq!(
            game_event_presentation(&event, &HashMap::new(), &HashMap::new()),
            ("蓋牌翻開".to_string(), "alice 的「空城」翻開。".to_string())
        );
    }

    #[test]
    fn inspected_hand_presentation_only_lists_cards_for_the_authorized_view() {
        let labels = HashMap::from([
            (CardInstanceId::new(1), "金 1".to_string()),
            (CardInstanceId::new(2), "木 2".to_string()),
        ]);
        let known = PublicGameEvent::HandInspected {
            viewer: PlayerId::new("alice"),
            target: PlayerId::new("bob"),
            cards: PublicCardRefs::Known(vec![CardInstanceId::new(1), CardInstanceId::new(2)]),
        };
        let hidden = PublicGameEvent::HandInspected {
            viewer: PlayerId::new("alice"),
            target: PlayerId::new("bob"),
            cards: PublicCardRefs::Hidden { count: 2 },
        };

        assert!(
            event_presentation(&known, &labels, &HashMap::new())
                .1
                .contains("金 1、木 2")
        );
        let hidden_summary = event_presentation(&hidden, &labels, &HashMap::new()).1;
        assert!(hidden_summary.contains("2 張手牌"));
        assert!(!hidden_summary.contains("金 1"));
        assert!(!hidden_summary.contains("木 2"));
    }

    #[test]
    fn chaos_choice_serializes_exact_card_bounds_without_internal_resolutions() {
        let choice = PendingChoiceKind::Card {
            cards: vec![
                CardInstanceId::new(1),
                CardInstanceId::new(2),
                CardInstanceId::new(3),
            ],
            minimum: 2,
            maximum: 2,
            can_decline: false,
        };

        assert_eq!(
            serde_json::to_value(&choice).unwrap(),
            serde_json::json!({
                "type": "card",
                "cards": [1, 2, 3],
                "minimum": 2,
                "maximum": 2,
                "canDecline": false,
            })
        );
    }

    #[test]
    fn echo_public_state_uses_the_web_camel_case_contract() {
        let setup = fixture_setup(&OfficialRules::new(), None).unwrap();
        let mut state = crate::domain::GameState::from_setup(&setup);
        state.scheduled_echoes.push(crate::domain::ScheduledEcho {
            player: PlayerId::new("alice"),
            melody_id: "echo:falling-wood".to_string(),
            due_turn_number: 3,
        });
        state
            .flow_layers_by_player
            .insert(PlayerId::new("alice"), 2);
        state
            .formation_suppressions
            .push(crate::domain::FormationSuppression {
                source: PlayerId::new("alice"),
                target: PlayerId::new("bob"),
                formation_id: "weapon".to_string(),
                expires_on_turn_number: 2,
                origin: crate::domain::MelodyExecutionOrigin::FormationUse,
            });
        state
            .scheduled_plant_earth
            .push(crate::domain::ScheduledPlantEarth {
                player: PlayerId::new("alice"),
                due_turn_number: 3,
            });

        let public = crate::public_view::state_for(&state, Viewer::Observer);
        let web = WebPublicGameState::from_public(
            public,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::from([("weapon".to_string(), "兵器".to_string())]),
        );
        let json = serde_json::to_value(web).expect("Echo state should serialize");

        assert_eq!(json["scheduledEchoes"][0]["melody"], "fallingWood");
        assert_eq!(json["scheduledEchoes"][0]["dueTurnNumber"], 3);
        assert_eq!(json["flowStates"][0]["layers"], 2);
        assert_eq!(json["formationSuppressions"][0]["expiresOnTurnNumber"], 2);
        assert_eq!(json["formationSuppressions"][0]["formationName"], "兵器");
        assert_eq!(json["scheduledPlantEarth"][0]["dueTurnNumber"], 3);
        assert!(json.get("scheduled_echoes").is_none());
    }

    #[test]
    fn choice_answers_are_explicit_in_event_history() {
        let target = GameEvent::ChoiceMade {
            player: PlayerId::new("alice"),
            choice_id: ChoiceId::new(1),
            answer: ChoiceAnswer::Player {
                player: PlayerId::new("bob"),
            },
        };
        assert!(
            game_event_presentation(&target, &HashMap::new(), &HashMap::new())
                .1
                .contains("玩家 bob")
        );

        let formation = GameEvent::ChoiceMade {
            player: PlayerId::new("alice"),
            choice_id: ChoiceId::new(2),
            answer: ChoiceAnswer::Formation {
                formation_id: "echo:ringing-metal".to_string(),
            },
        };
        let names = HashMap::from([("echo:ringing-metal".to_string(), "商調‧鳴金".to_string())]);
        assert!(
            game_event_presentation(&formation, &HashMap::new(), &names)
                .1
                .contains("商調‧鳴金")
        );
    }

    #[test]
    fn player_event_summaries_never_expose_canonical_ids_or_debug_names() {
        let labels = HashMap::from([(CardInstanceId::new(42), "火 3".to_string())]);
        let formations = HashMap::from([
            ("echo:ringing-metal".to_string(), "商調‧鳴金".to_string()),
            ("echo:plant-earth".to_string(), "變宮‧植土".to_string()),
            ("taibai-star-strike".to_string(), "太白星擊".to_string()),
        ]);
        let vocabulary = PlayerVocabulary::for_modules(
            &[
                crate::domain::JIANGHU_MODULE_ID,
                crate::domain::CONFLUENCE_GENERATION_MODULE_ID,
                crate::domain::DARK_GLIMMER_MODULE_ID,
            ]
            .into_iter()
            .map(RuleModuleId::new)
            .collect::<Vec<_>>(),
        );
        let alice = PlayerId::new("alice");
        let bob = PlayerId::new("bob");
        let events = vec![
            GameEvent::ProfessionChanged {
                player: alice.clone(),
                previous: Some(ProfessionId::new(crate::rules::confluence::DAO_MAGE_ID)),
                profession: ProfessionId::new(crate::rules::confluence::DAO_SAINT_ID),
                card_moves: Vec::new(),
            },
            GameEvent::JianghuStateApplied {
                state: crate::domain::JianghuState {
                    owner: alice.clone(),
                    kind: crate::domain::JianghuStateKind::ThousandBlades,
                    remaining_turns: 1,
                    expires_on_turn: None,
                    last_resolved_turn: None,
                },
            },
            GameEvent::LimitedUseChanged {
                owner: alice.clone(),
                key: crate::rules::confluence::IMPRISONING_ARRAY_USE.to_string(),
                old_remaining: 1,
                new_remaining: 0,
                maximum: 1,
            },
            GameEvent::ProfessionChanged {
                player: alice.clone(),
                previous: Some(ProfessionId::new(crate::rules::dark::DARK_WALKER_ID)),
                profession: ProfessionId::new(crate::rules::dark::DARK_SPIRIT_ENVOY_ID),
                card_moves: Vec::new(),
            },
            GameEvent::SpiritTransformed {
                player: alice.clone(),
                previous: SpiritKind::Metal,
                spirit: SpiritKind::Evil,
                power: 2,
            },
            GameEvent::SpiritTransformed {
                player: alice.clone(),
                previous: SpiritKind::Evil,
                spirit: SpiritKind::Death,
                power: 2,
            },
            GameEvent::PouchRevealed {
                player: alice.clone(),
                owner: None,
                card: CardInstanceId::new(42),
                strategy: SecretStrategy::DarkCrossing,
            },
            GameEvent::ProfessionTransformed {
                player: alice.clone(),
                previous: Some(ProfessionId::new(crate::rules::confluence::DAO_MAGE_ID)),
                profession: ProfessionId::new(crate::rules::jianghu::LONE_WANDERER_ID),
                reason: "pouch:dark-crossing".to_string(),
            },
            GameEvent::FormationSuppressionSet {
                suppression: crate::domain::FormationSuppression {
                    source: alice.clone(),
                    target: bob,
                    formation_id: "echo:ringing-metal".to_string(),
                    expires_on_turn_number: 2,
                    origin: crate::domain::MelodyExecutionOrigin::Echo,
                },
            },
            GameEvent::PlantEarthResolutionCompleted {
                player: alice.clone(),
                due_turn_number: 2,
                melody_id: "echo:plant-earth".to_string(),
            },
            GameEvent::RingingMetalCardRevealed {
                selection: crate::domain::RingingMetalSelection {
                    player: alice.clone(),
                    card: CardInstanceId::new(42),
                    deck: crate::domain::RandomnessDeck::Shared,
                },
            },
            GameEvent::FormationRequirementFulfilled {
                player: alice.clone(),
                formation_id: "taibai-star-strike".to_string(),
                composition: crate::domain::FormationComposition {
                    physical_cards: vec![CardInstanceId::new(42)],
                    virtual_card: None,
                },
            },
        ];

        let summaries = events
            .iter()
            .map(|event| {
                game_event_presentation_with_vocabulary(event, &labels, &formations, &vocabulary).1
            })
            .collect::<Vec<_>>();
        let joined = summaries.join("\n");
        for forbidden in [
            "jianghu:",
            "confluence:",
            "dark:",
            "echo:",
            "pouch:",
            "ThousandBlades",
            "Metal",
            "Evil",
            "Death",
            "CardInstanceId",
            " 42",
            "taibai-star-strike",
        ] {
            assert!(!joined.contains(forbidden), "leaked {forbidden}: {joined}");
        }
        assert!(!summaries[0].contains("無職業"));
        assert!(summaries[0].contains("道法師") && summaries[0].contains("道法聖"));
        assert!(summaries[1].contains("千鋒"));
        assert!(summaries[2].contains("禁錮法陣"));
        assert!(summaries[4].contains("金") && summaries[4].contains("惡"));
        assert!(summaries[5].contains("惡") && summaries[5].contains("死"));
        assert!(summaries[6].contains("暗渡"));
        assert!(summaries[7].contains("暗渡"));
        assert!(summaries[8].contains("商調‧鳴金"));
        assert!(summaries[9].contains("變宮‧植土"));
        assert!(summaries[10].contains("火 3"));
        assert!(summaries[11].contains("太白星擊"));

        let (_, summary) = event_presentation_with_vocabulary(
            &PublicGameEvent::SpiritLevelInterpreted {
                player: PlayerId::new("alice"),
                skill: Some(SpiritSkill::EvilGaze),
                card: Some(CardInstanceId::new(42)),
                level: 1,
                applied_on_turn: 1,
            },
            &labels,
            &formations,
            &vocabulary,
        );
        assert!(summary.contains("火 3"));
        assert!(!summary.contains("42"));

        let (_, summary) = event_presentation_with_vocabulary(
            &PublicGameEvent::ChoiceRequested {
                choice: crate::public_view::PublicPendingChoice::Hidden {
                    player: PlayerId::new("alice"),
                    reason: PublicPendingChoicePresentation::EchoRingingMetalDeckCard,
                },
            },
            &labels,
            &formations,
            &vocabulary,
        );
        assert_eq!(summary, "等待作出選擇。");
        assert!(!summary.contains("echo:"));

        for (_, virtual_card) in [
            (3, None),
            (
                4,
                Some(crate::domain::VirtualFormationCard {
                    source_ability_id: "hero:prepared-formation".to_string(),
                    element: Element::Metal,
                    level: crate::domain::EffectiveCardLevel::new(1),
                }),
            ),
        ] {
            let (_, summary) = event_presentation_with_vocabulary(
                &PublicGameEvent::FormationRequirementFulfilled {
                    player: PlayerId::new("alice"),
                    formation_id: "taibai-star-strike".to_string(),
                    virtual_card,
                },
                &labels,
                &formations,
                &vocabulary,
            );
            assert!(summary.contains("太白星擊"));
            assert!(!summary.contains("taibai-star-strike"));
        }
    }

    #[test]
    fn player_event_unknown_name_fallbacks_are_safe_and_not_no_profession() {
        let vocabulary = PlayerVocabulary::for_modules(&[]);
        let summary = game_event_presentation_with_vocabulary(
            &GameEvent::ProfessionChanged {
                player: PlayerId::new("alice"),
                previous: Some(ProfessionId::new("future:previous")),
                profession: ProfessionId::new("future:profession"),
                card_moves: Vec::new(),
            },
            &HashMap::new(),
            &HashMap::new(),
            &vocabulary,
        )
        .1;

        assert!(summary.contains("未知職業"));
        assert!(!summary.contains("無職業"));
        assert!(!summary.contains("future:"));
    }

    #[test]
    fn player_vocabulary_covers_catalog_and_activated_profession_ability_ids() {
        let vocabulary = PlayerVocabulary::all_official();
        let catalog_ability_ids = crate::rules::profession::catalog(
            &[
                crate::domain::HERO_SCHOOLS_MODULE_ID,
                crate::domain::JIANGHU_MODULE_ID,
                crate::domain::CONFLUENCE_GENERATION_MODULE_ID,
                crate::domain::DARK_GLIMMER_MODULE_ID,
            ]
            .into_iter()
            .map(RuleModuleId::new)
            .collect::<Vec<_>>(),
        )
        .into_iter()
        .flat_map(|profession| profession.ability_ids)
        .chain([
            "shadow-cut",
            "meditation",
            "revelation",
            "illusion",
            "phantasm",
        ])
        .collect::<Vec<_>>();

        for id in catalog_ability_ids {
            assert_ne!(vocabulary.ability(id), "未知能力", "missing {id}");
        }
    }

    #[test]
    fn public_card_label_fallback_never_uses_the_card_instance_debug_value() {
        let card = WebCard::from_id(CardInstanceId::new(42), &HashMap::new(), &HashMap::new());

        assert_eq!(card.label, "一張牌");
        assert!(!card.label.contains("42"));
        assert!(!card.label.contains("CardInstanceId"));
    }

    #[test]
    fn pouch_actions_use_the_web_camel_case_contract() {
        let action: ApiAction = serde_json::from_value(serde_json::json!({
            "type": "triggerSecretStrategy",
            "player": "alice",
            "decision": {
                "type": "environment",
                "sourceCard": 7,
                "operation": { "type": "transferByDiscard", "card": 8 }
            }
        }))
        .unwrap();
        assert!(matches!(
            action,
            ApiAction::TriggerSecretStrategy {
                decision: SecretStrategyDecision::Environment {
                    source_card,
                    operation: crate::domain::SecretStrategyEnvironmentOperation::TransferByDiscard { card },
                },
                ..
            } if source_card == CardInstanceId::new(7) && card == CardInstanceId::new(8)
        ));

        let playable = serde_json::to_value(WebPlayableAction::TriggerSecretStrategy {
            command_role: crate::rules::MainPhaseCommandRole::ActiveEffect,
            option: WebSecretStrategyOption::TargetPlayer {
                source_card: CardInstanceId::new(7),
                target_players: vec![PlayerId::new("bob")],
                detail: PlayerFacingActionDetail::composed(Vec::new()),
            },
        })
        .unwrap();
        assert_eq!(
            playable,
            serde_json::json!({
                "type": "triggerSecretStrategy",
                "commandRole": "activeEffect",
                "option": {
                    "type": "targetPlayer",
                    "sourceCard": 7,
                    "targetPlayers": ["bob"],
                    "detail": { "consequences": [] }
                }
            })
        );
        assert!(playable.get("sourceCard").is_none());

        let irrelevant_input = serde_json::from_value::<ApiAction>(serde_json::json!({
            "type": "triggerSecretStrategy",
            "player": "alice",
            "decision": {
                "type": "noInput",
                "sourceCard": 7,
                "strategy": "GoldenCicada",
                "star": "Fire"
            }
        }));
        assert!(
            irrelevant_input.is_err(),
            "closed Decision must reject unrelated fields"
        );

        let legacy_direct = serde_json::from_value::<ApiAction>(serde_json::json!({
            "type": "triggerSecretStrategy",
            "player": "alice",
            "strategy": "DeceiveHeaven",
            "star": "Fire"
        }));
        assert!(
            legacy_direct.is_err(),
            "legacy optional-field action must be rejected"
        );

        let legacy_chain_answer = serde_json::from_value::<ApiAction>(serde_json::json!({
            "type": "answerChoice",
            "player": "alice",
            "choiceId": 3,
            "answer": {
                "type": "chain",
                "pouchOwner": "alice",
                "pouchCard": 7
            }
        }));
        assert!(
            legacy_chain_answer.is_err(),
            "legacy Chain option bag must be rejected"
        );

        let stale_chain = serde_json::from_value::<ApiAction>(serde_json::json!({
            "type": "performFormation",
            "player": "alice",
            "formationId": "pouch:chain",
            "cards": [1, 2, 3],
            "pouchOwner": "bob",
            "pouchCard": 7,
            "triggerCard": 8,
            "secretStrategy": "DeceiveHeaven",
            "secretStrategyStar": "Fire",
            "secretStrategyBreakStar": true,
            "secretStrategyDeckCards": [9, 10],
            "secretStrategyDiscardCards": [11, 12]
        }));
        assert!(stale_chain.is_err(), "legacy chain fields must be rejected");

        let chain: ApiAction = serde_json::from_value(serde_json::json!({
            "type": "performFormation",
            "player": "alice",
            "formationId": "pouch:chain",
            "cards": [1, 2, 3]
        }))
        .unwrap();
        assert!(matches!(
            chain,
            ApiAction::PerformFormation {
                ref formation_id,
                ref cards,
                ..
            } if formation_id == "pouch:chain" && cards == &vec![CardInstanceId::new(1), CardInstanceId::new(2), CardInstanceId::new(3)]
        ));
    }

    #[test]
    fn closed_web_presentation_mappings_cover_every_current_domain_value() {
        let statuses = [
            "CannotAct",
            "CannotDraw",
            "DivineCalculation",
            "GaleRain",
            "PouchGoldenCicada",
            "PouchWatchFire",
            "PouchLurePlayer",
            "PouchLureSpirit",
            "SpiritStoneShield",
            "JianghuFanBeyondHeaven",
            "JianghuYangAura",
            "JianghuDancingYang",
            "JianghuMeteor",
        ];
        let limited_uses = [
            "confluence:heavenly-resonance",
            "confluence:imprisoning-array",
            "confluence:tailwind",
            "confluence:void-realm",
        ];
        let echo_schedules = [
            "echo:ringing-metal",
            "echo:falling-wood",
            "echo:flowing-water",
            "echo:war-fire",
            "echo:split-earth",
            "echo:pure-fire",
        ];

        for status in statuses {
            assert_ne!(
                serde_json::to_value(WebStatusPresentation::from_kind(status)).unwrap(),
                serde_json::json!("unclassified")
            );
        }
        for key in limited_uses {
            assert_ne!(
                serde_json::to_value(WebLimitedUsePresentation::from_key(key)).unwrap(),
                serde_json::json!("unclassified")
            );
        }
        for melody in echo_schedules {
            assert_ne!(
                serde_json::to_value(WebEchoSchedulePresentation::from_id(melody)).unwrap(),
                serde_json::json!("unclassified")
            );
        }
    }
}

fn latest_rule_version() -> crate::domain::RuleVersion {
    crate::domain::RuleVersion::V5_17
}
