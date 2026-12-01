use fewfc::application::{
    GameRecord,
    computer_player::{HandCountCurve, choose_record_candidate},
};
use fewfc::domain::{
    Command, GameEvent, GameOutcome, GamePreparationStage, GameState, GameStatus, Phase, Player,
    PlayerId, RuleModuleId, RuleVersion, TeamId, TrustedRandomnessAnswer,
};
use fewfc::infrastructure::SeededDeckPreparation;
use fewfc::public_view::{PublicGameEvent, Viewer, event_for};
use fewfc::rules::OfficialRules;
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};

use super::{Check, monitor::Progress, trusted_command::trusted_command};

const DECISION_LIMIT: usize = 1_000;

pub(super) struct ResultOfDuel {
    pub score: i32,
    pub turns: u64,
    pub hp_margin: i32,
    pub activity: String,
}

#[derive(Default)]
struct SeatActivity {
    formations: usize,
    cards_played: usize,
    passes: usize,
    consecutive_passes: usize,
}

pub(super) fn run(
    seed: u64,
    tuned_first: bool,
    curve: HandCountCurve,
    modules: &[RuleModuleId],
    mut report: impl FnMut(Progress) -> Check<()>,
) -> Check<ResultOfDuel> {
    let mut seeds = StdRng::seed_from_u64(seed);
    let mut shuffle = StdRng::seed_from_u64(seeds.random());
    let seats = ["first", "second"].map(PlayerId::new);
    let players = seats
        .iter()
        .map(|id| Player {
            id: id.clone(),
            team: TeamId::new(id.as_str()),
        })
        .collect();
    let tuned = &seats[usize::from(!tuned_first)];
    let team = TeamId::new(tuned.as_str());
    // 同一組種子固定座位、牌組與亂數起點，只交換策略。
    let setup = check(OfficialRules::new().configure_versioned_game_with_decks(
        RuleVersion::V5_17,
        players,
        seats.to_vec(),
        modules.to_vec(),
        Vec::new(),
    ))?;
    let mut record = check(GameRecord::start_with_deck_preparation(
        setup,
        &mut SeededDeckPreparation::new(seeds.random()),
    ))?;
    let mut activity = [SeatActivity::default(), SeatActivity::default()];
    advance(&mut record, &mut report)?;

    for step in 0..=DECISION_LIMIT {
        let state = record.state();
        if let GameStatus::Finished { conclusion } = &state.status {
            report(Progress::Waiting(format!("驗證重播 {}", board(state))))?;
            if record
                .events()
                .iter()
                .filter(|event| matches!(event, GameEvent::GameEnded { .. }))
                .count()
                != 1
                || check(record.verify_replay())? != *state
            {
                return Err("終局事件或重播局面不一致".into());
            }
            return Ok(ResultOfDuel {
                score: match &conclusion.outcome {
                    GameOutcome::Winner(winner) if winner == &team => 1,
                    GameOutcome::Winner(_) => -1,
                    GameOutcome::Draw => 0,
                },
                turns: state.turn_number,
                hp_margin: state
                    .hp
                    .iter()
                    .map(|entry| {
                        if entry.team == team {
                            entry.hp
                        } else {
                            -entry.hp
                        }
                    })
                    .sum(),
                activity: activity_line(&seats, &activity),
            });
        }
        if step == DECISION_LIMIT {
            break;
        }
        if let Some(request) = &state.pending_randomness {
            report(Progress::Waiting(format!(
                "第 {step} 步 洗牌 {}",
                board(state)
            )))?;
            let mut shuffled_order = request.current_order.clone();
            shuffled_order.shuffle(&mut shuffle);
            check(record.resolve_randomness(TrustedRandomnessAnswer {
                request_id: request.request_id.clone(),
                shuffled_order,
            }))?;
            report(Progress::Applied(format!(
                "第 {step} 步 規則已完成洗牌 {}",
                board(record.state())
            )))?;
        } else {
            let (player, purpose) = decision_player(state)?;
            let player = player.clone();
            let policy = if &player == tuned {
                curve
            } else {
                HandCountCurve::Linear
            };
            report(Progress::Waiting(format!(
                "第 {step} 步 {} ({policy:?}) {purpose} {}",
                player.as_str(),
                board(state),
            )))?;
            let selected = choose_record_candidate(&record, &player, policy)?;
            let command = trusted_command(record.state(), &selected, &mut shuffle)?;
            let batch = check(record.apply(command))?;
            let seat = usize::from(player == seats[1]);
            let action = describe_action(&selected.command, batch.events(), &mut activity[seat]);
            report(Progress::Applied(format!(
                "第 {step} 步 {} ({policy:?}) {action} {} {}",
                player.as_str(),
                board(record.state()),
                activity_line(&seats, &activity),
            )))?;
        }
        advance(&mut record, &mut report)?;
    }
    Err(format!(
        "超過 {DECISION_LIMIT} 步仍未終局 {}",
        board(record.state())
    ))
}

fn advance(record: &mut GameRecord, report: &mut impl FnMut(Progress) -> Check<()>) -> Check<()> {
    report(Progress::Waiting(format!(
        "推進規則 {}",
        board(record.state())
    )))?;
    check(record.advance_until_decision())?;
    Ok(())
}

fn check<T>(result: Result<T, impl std::fmt::Debug>) -> Check<T> {
    result.map_err(|error| format!("{error:?}"))
}

fn decision_player(state: &GameState) -> Check<(&PlayerId, &'static str)> {
    if state.status
        == (GameStatus::Preparing {
            stage: GamePreparationStage::InitialPouchSelection,
        })
    {
        let player = state
            .turn_order
            .iter()
            .find(|player| state.pouch_for(player).is_none())
            .ok_or("缺少尚未選擇錦囊的玩家")?;
        return Ok((player, "選擇初始錦囊"));
    }
    if let Some(choice) = &state.pending_choice {
        return Ok((&choice.player, "回答待選擇"));
    }
    if state.phase == Phase::ActiveEffects
        && let Some(player) = state.current_player()
    {
        return Ok((player, "搜尋出牌"));
    }
    Err(format!("缺少可處理的玩家決策 {}", board(state)))
}

fn describe_action(command: &Command, events: &[GameEvent], activity: &mut SeatActivity) -> String {
    match command {
        Command::PerformFormation { cards, .. }
        | Command::PerformFormationWithTrustedRandomness { cards, .. } => {
            activity.formations += 1;
            activity.cards_played += cards.len();
            activity.consecutive_passes = 0;
            let public_name = events.iter().find_map(|event| {
                if !matches!(event, GameEvent::FormationCommitted { .. }) {
                    return None;
                }
                if let PublicGameEvent::FormationCommitted { formation_id, .. } =
                    event_for(event, Viewer::Observer)
                {
                    formation_id
                } else {
                    None
                }
            });
            format!(
                "{}（{} 張）",
                public_name.as_deref().unwrap_or("蓋牌"),
                cards.len()
            )
        }
        Command::PassAction { reason, .. } => {
            activity.passes += 1;
            activity.consecutive_passes += 1;
            format!(
                "略過行動 {reason:?}（連續 {} 次）",
                activity.consecutive_passes
            )
        }
        Command::ChangeProfession {
            profession, cards, ..
        } => {
            activity.cards_played += cards.len();
            activity.consecutive_passes = 0;
            format!("轉職 {}（{} 張）", profession.as_str(), cards.len())
        }
        Command::ChooseInitialPouch { .. } => "已選初始錦囊".into(),
        Command::TriggerSecretStrategy { decision, .. } => {
            format!("觸發錦囊 {:?}", decision.strategy())
        }
        Command::ActivateProfessionAbility { ability_id, .. } => {
            format!("發動職業能力 {ability_id}")
        }
        Command::UseSpiritSkill { skill, .. }
        | Command::UseSpiritSkillWithTrustedRandomness { skill, .. } => format!("靈技 {skill:?}"),
        Command::AnswerChoice { .. } => "已回答待選擇".into(),
        Command::RetrievePreviousTurnDiscard { .. } => "回收棄牌".into(),
    }
}

fn activity_line(seats: &[PlayerId; 2], activity: &[SeatActivity; 2]) -> String {
    seats
        .iter()
        .zip(activity)
        .map(|(seat, entry)| {
            format!(
                "{} 出牌={} 陣形={} 略過={}",
                seat.as_str(),
                entry.cards_played,
                entry.formations,
                entry.passes,
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn board(state: &GameState) -> String {
    let current = state.current_player().map_or("-", PlayerId::as_str);
    let seats = state
        .players
        .iter()
        .map(|seat| {
            let hp = state
                .hp
                .iter()
                .find(|entry| entry.team == seat.team)
                .map_or(0, |entry| entry.hp);
            let hand = state.hand(&seat.id).map_or(0, <[_]>::len);
            let shield = state.shield(&seat.id).unwrap_or(0);
            format!("{} 生命={hp} 手牌={hand} 防護罩={shield}", seat.id.as_str())
        })
        .collect::<Vec<_>>()
        .join(" | ");
    format!(
        "回合={} 目前={current} 階段={:?} | {seats}",
        state.turn_number, state.phase
    )
}
