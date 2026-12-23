use super::{
    Candidate, Decision, TacticalScores, TacticalTrace, TacticalWeights,
    belief::Belief,
    commands,
    knowledge::HandKnowledge,
    rollout::{SimulationRng, public_seed},
    scoring::position_scorer,
    search::{Plan, choose_profession, is_fire_preparation},
    tactics::{TacticalBranch, TacticalWorld},
};
use crate::application::{apply_event, resolve_trusted_randomness};
use crate::domain::{
    Command, GameEvent, GameOutcome, GameState, GameStatus, Phase, PlayerId, TeamId,
    TrustedRandomnessAnswer,
};
use crate::public_view::{PublicCardRefs, Viewer, state_for};
use crate::rules::{
    ActionAttackCategory, ImmediateEffect, MainPhaseCommandRole, OfficialRules, RuleConsequence,
};
use std::collections::HashMap;

const ROOT_WIDTH: usize = 4;
const REPLY_WIDTH: usize = 3;
const INITIAL_WORLDS: usize = 2;
const MAX_WORLDS: usize = 6;
const EXTRA_FINALISTS: usize = 2;
const REPLACEMENT_GAIN: f64 = 4.0;
const MAX_COMMANDS: usize = 16;
const MAX_AUTOMATIC_STEPS: usize = 24;
const WIN: i32 = 1_000;

pub(super) struct SearchResult {
    pub plan: usize,
    pub rollouts: usize,
    pub gain: i32,
    pub avoidable_loss_worlds: usize,
    pub tactical_trace: TacticalTrace,
}

#[derive(Default)]
struct Edge {
    visits: u32,
    total: i32,
}

struct Comparison {
    branch: usize,
    gain: f64,
    pairs: usize,
    least: f64,
    most: f64,
    loss_changes: bool,
}

impl Comparison {
    fn extra_worlds(&self, gap: f64) -> usize {
        let margin = (self.gain - REPLACEMENT_GAIN).abs().min(gap);
        let close = (1.0 - margin / 6.0).max(0.0);
        let disagrees = self.least < 0.0 && self.most > 0.0;
        let disagreement = if disagrees {
            (0.5 + (self.most - self.least) / 80.0).min(1.0)
        } else {
            0.0
        };
        let loss = if self.loss_changes && (disagrees || self.gain.abs() < 2.0 * REPLACEMENT_GAIN) {
            1.0
        } else {
            0.0
        };
        let urgency = close.max(disagreement).max(loss);
        if self.least == 0.0 && self.most == 0.0 {
            0
        } else {
            (urgency * (MAX_WORLDS - INITIAL_WORLDS) as f64).ceil() as usize
        }
    }
}

impl Edge {
    fn average(&self) -> f64 {
        f64::from(self.total) / f64::from(self.visits.max(1))
    }

    fn priority(&self, player_sign: f64, visits: u32) -> f64 {
        if self.visits == 0 {
            return f64::INFINITY;
        }
        self.average() * player_sign
            + 28.0 * (f64::from(visits + 1).ln() / f64::from(self.visits)).sqrt()
    }

    fn update(&mut self, reward: i32) {
        self.visits += 1;
        self.total += reward;
    }
}

type InformationSet = Vec<u8>;

struct Node {
    candidates: Vec<Candidate>,
    edges: Vec<Edge>,
}

impl Node {
    fn select(&self, sign: f64) -> usize {
        let visits = self.edges.iter().map(|edge| edge.visits).sum();
        (0..self.edges.len())
            .max_by(|&left, &right| {
                self.edges[left]
                    .priority(sign, visits)
                    .total_cmp(&self.edges[right].priority(sign, visits))
                    .then_with(|| right.cmp(&left))
            })
            .unwrap_or(0)
    }
}

struct Search<'a> {
    rules: &'a OfficialRules,
    player: &'a PlayerId,
    team: &'a TeamId,
    first_turn: u64,
    followup_actions: usize,
    initial: TacticalScores,
    weights: TacticalWeights,
    nodes: HashMap<InformationSet, Node>,
}

pub(super) fn choose(
    rules: &OfficialRules,
    state: &GameState,
    decision: &Decision,
    memories: &[HandKnowledge],
    plans: &[Plan],
) -> Option<SearchResult> {
    let root = state
        .turn_order
        .iter()
        .position(|player| player == &decision.player)?;
    let belief = Belief::new(
        state,
        &decision.view,
        &decision.player,
        &memories[root],
        rules,
    )?;
    let initial = position_scorer(state, decision, &memories[root], true);
    let position = initial.position_value();
    let first = plans.first()?;
    let compare_professions = first
        .commands
        .iter()
        .any(|command| matches!(command, Command::ChangeProfession { .. }));
    // 轉職能競爭時，所有正收益職業都取得獨立名額。差距太大時只為必要反制加開名額，
    // 其餘轉職仍可依分數爭取原本的搜尋名額。
    let competitive = compare_professions
        || plans
            .iter()
            .take_while(|p| first.estimate - p.estimate <= super::rollout::SCORE_WINDOW)
            .any(|p| matches!(p.commands.first(), Some(Command::ChangeProfession { .. })));
    let group = |command: &Command| match command {
        Command::UseSpiritSkill { .. } => 1,
        Command::TriggerSecretStrategy { .. } => 2,
        Command::ActivateProfessionAbility { .. } | Command::RetrievePreviousTurnDiscard { .. } => {
            3
        }
        _ => 0,
    };
    let mut branches: Vec<(usize, &Candidate)> = Vec::new();
    for (plan, entry) in plans.iter().enumerate() {
        let command = entry.commands.first()?;
        // 直接轉職已按職業去重，另留一條不轉職的直接行動。
        if matches!(command, Command::ChangeProfession { .. }) {
            if plan != 0
                && (entry.estimate <= position
                    || (!competitive && !initial.targeted_change(command)))
            {
                continue;
            }
        } else if branches.iter().any(|(_, candidate)| {
            !matches!(candidate.command, Command::ChangeProfession { .. })
                && group(&candidate.command) == group(command)
        }) {
            continue;
        }
        branches.push((
            plan,
            decision
                .candidates
                .iter()
                .find(|candidate| &candidate.command == command)?,
        ));
    }
    // 先涵蓋直接行動、靈技與錦囊，再用剩餘預算比較其他行動。
    for (plan, entry) in plans.iter().enumerate() {
        if branches.len() >= ROOT_WIDTH {
            break;
        }
        let command = entry.commands.first()?;
        if branches
            .iter()
            .any(|(_, candidate)| &candidate.command == command)
        {
            continue;
        }
        branches.push((
            plan,
            decision
                .candidates
                .iter()
                .find(|candidate| &candidate.command == command)?,
        ));
    }
    if branches.len() < 2 {
        return None;
    }
    let team = &state
        .players
        .iter()
        .find(|seat| seat.id == decision.player)?
        .team;
    // 所有候選用相同的搜尋長度。比較轉職時再看己方第二次後續行動，含中間的補牌與對手回應。
    let mut search = Search {
        rules,
        player: &decision.player,
        team,
        first_turn: state.turn_number,
        followup_actions: if compare_professions { 2 } else { 1 },
        initial: initial.tactical_scores(),
        weights: initial.tactical_weights(),
        nodes: HashMap::new(),
    };
    let mut results = (0..branches.len())
        .map(|_| std::array::from_fn::<_, MAX_WORLDS, _>(|_| Edge::default()))
        .collect::<Vec<_>>();
    let mut rollouts = 0;
    let mut worlds = vec![[None; MAX_WORLDS]; branches.len()];
    let seed = public_seed(decision);
    for sample in 0..INITIAL_WORLDS {
        let mut rng = SimulationRng(seed.wrapping_add(sample as u64));
        let Some(world) = belief.sample(&mut rng) else {
            continue;
        };
        // 各根分支對照相同未知牌與亂數起點。
        for (branch, (plan, candidate)) in branches.iter().enumerate() {
            rollouts += 1;
            if let Some(world) = search.play(
                world.clone(),
                candidate,
                &plans[*plan],
                rng,
                memories.to_vec(),
            ) {
                results[branch][sample].update(world.reward);
                worlds[branch][sample] = Some(world);
            }
        }
    }
    if results[0].iter().all(|edge| edge.visits == 0) {
        return None;
    }
    let previous = &state.turn_order[(root + state.turn_order.len() - 1) % state.turn_order.len()];
    let attacks_shield = state.shield(previous).is_some_and(|shield| shield > 0)
        && branches[0].1.consequences.iter().any(|consequence| {
            matches!(
                consequence,
                RuleConsequence::ImmediateEffect {
                    effect: ImmediateEffect::Attack {
                        category: ActionAttackCategory::Physical | ActionAttackCategory::Elemental,
                        ..
                    },
                    ..
                }
            )
        });
    let compare = |branch: usize, results: &[[Edge; MAX_WORLDS]]| {
        // 同一單張攻擊打在防護罩上時，樣本必須一致支持才值得換掉較珍貴的牌。
        let requires_consensus = attacks_shield
            && matches!((&branches[0].1.command, &branches[branch].1.command),
                    (Command::PerformFormation { formation_id: first, cards: a, .. },
                     Command::PerformFormation { formation_id: other, cards: b, .. })
                        if first == other && a.len() == 1 && b.len() == 1);
        let margin = plans[branches[branch].0].estimate - plans[branches[0].0].estimate;
        paired_comparison(
            branch,
            &results[0],
            &results[branch],
            margin,
            requires_consensus,
        )
    };
    let mut compared = (1..results.len())
        .filter_map(|branch| compare(branch, &results))
        .collect::<Vec<_>>();
    compared.sort_by(|a, b| {
        b.gain
            .total_cmp(&a.gain)
            .then_with(|| b.branch.cmp(&a.branch))
    });
    if let Some(best) = compared.first().filter(|best| best.pairs == INITIAL_WORLDS) {
        let finalists = compared
            .iter()
            .take(EXTRA_FINALISTS)
            .take_while(|candidate| candidate.pairs == INITIAL_WORLDS)
            .collect::<Vec<_>>();
        let gap = finalists
            .get(1)
            .filter(|runner_up| best.gain > REPLACEMENT_GAIN && runner_up.gain > 0.0)
            .map_or(f64::INFINITY, |runner_up| best.gain - runner_up.gain);
        let extra = finalists
            .iter()
            .map(|candidate| candidate.extra_worlds(gap))
            .max()
            .unwrap_or(0);
        let finalists = std::iter::once(0)
            .chain(finalists.iter().map(|candidate| candidate.branch))
            .collect::<Vec<_>>();
        let mut accepted = false;
        for sample in INITIAL_WORLDS..INITIAL_WORLDS + extra {
            let mut rng = SimulationRng(seed.wrapping_add(sample as u64));
            let Some(world) = belief.sample(&mut rng) else {
                continue;
            };
            // 一組補充結果要涵蓋每個入圍方案，才一起加入對照。
            let rewards = finalists
                .iter()
                .map(|&branch| {
                    let (plan, candidate) = branches[branch];
                    rollouts += 1;
                    search.play(
                        world.clone(),
                        candidate,
                        &plans[plan],
                        rng,
                        memories.to_vec(),
                    )
                })
                .collect::<Option<Vec<_>>>();
            if let Some(rewards) = rewards {
                for (&branch, world) in finalists.iter().zip(rewards) {
                    results[branch][sample].update(world.reward);
                    worlds[branch][sample] = Some(world);
                }
                accepted = true;
            }
        }
        if accepted {
            compared = finalists
                .into_iter()
                .skip(1)
                .filter_map(|branch| compare(branch, &results))
                .collect();
        }
    }
    let best = compared
        .iter()
        .filter(|candidate| candidate.gain > REPLACEMENT_GAIN)
        .max_by(|a, b| {
            a.gain
                .total_cmp(&b.gain)
                .then_with(|| a.branch.cmp(&b.branch))
        })
        .map_or(0, |candidate| candidate.branch);
    let gain_for = |index| {
        if index == 0 {
            Some(0.0)
        } else {
            compare(index, &results).map(|c| c.gain)
        }
    };
    let best = if matches!(branches[best].1.command, Command::ChangeProfession { .. })
        && !worlds[best].iter().flatten().any(|w| w.scores.is_none())
    {
        // 以相同未知局面中的收益差修正職業分數。模擬中會輸的路線不參加抽選。
        let baseline = plans[branches[0].0].estimate - position;
        choose_profession(
            decision,
            best,
            &initial,
            branches
                .iter()
                .enumerate()
                .filter_map(|(index, (plan, candidate))| {
                    if !matches!(candidate.command, Command::ChangeProfession { .. })
                        || plans[*plan].estimate <= position
                        || worlds[index][..INITIAL_WORLDS].iter().any(Option::is_none)
                        || worlds[index].iter().flatten().any(|w| w.reward == -WIN)
                    {
                        return None;
                    }
                    Some((
                        index,
                        &candidate.command,
                        baseline + gain_for(index)?.round() as i32,
                    ))
                }),
        )
    } else {
        best
    };
    let gain = gain_for(best).unwrap_or_default();
    let avoidable_loss_worlds = worlds[best]
        .iter()
        .enumerate()
        .filter(|&(sample, world)| {
            world.is_some_and(|world| world.lost_before_next_action)
                && worlds.iter().any(|branch| {
                    branch[sample].is_some_and(|other| !other.lost_before_next_action)
                })
        })
        .count();
    let tactical_trace = TacticalTrace {
        weights: search.weights,
        branches: branches
            .iter()
            .enumerate()
            .map(|(index, (_, candidate))| TacticalBranch {
                command: candidate.command.clone(),
                selected: index == best,
                worlds: worlds[index].iter().copied().collect(),
                comparison_gain: gain_for(index),
            })
            .collect(),
    };
    Some(SearchResult {
        plan: branches[best].0,
        rollouts,
        gain: gain.round() as i32,
        avoidable_loss_worlds,
        tactical_trace,
    })
}

fn paired_comparison(
    branch: usize,
    baseline: &[Edge],
    challenger: &[Edge],
    margin: i32,
    requires_consensus: bool,
) -> Option<Comparison> {
    let mut total = 0.0;
    let mut pairs = 0;
    let mut least = f64::INFINITY;
    let mut most = f64::NEG_INFINITY;
    let mut loss_changes = false;
    for (base, other) in baseline.iter().zip(challenger) {
        if base.visits == 0 || other.visits == 0 {
            continue;
        }
        let (base, other) = (base.average(), other.average());
        let difference = other - base;
        least = least.min(difference);
        most = most.max(difference);
        total += difference;
        pairs += 1;
        loss_changes |= (base == -f64::from(WIN)) != (other == -f64::from(WIN));
    }
    // 將已知局面的估值差保留為一份對照。
    let prior = margin.clamp(-WIN / 2, WIN / 2);
    (pairs != 0 && (!requires_consensus || least > 0.0)).then_some(Comparison {
        branch,
        gain: (total + f64::from(prior)) / (pairs + 1) as f64,
        pairs,
        least,
        most,
        loss_changes,
    })
}

impl Search<'_> {
    fn play(
        &mut self,
        mut state: GameState,
        first: &Candidate,
        plan: &Plan,
        mut rng: SimulationRng,
        mut memories: Vec<HandKnowledge>,
    ) -> Option<TacticalWorld> {
        let events = execute(self.rules, &state, first, &mut rng)?;
        observe(&mut state, &mut memories, events);
        let mut budget = MAX_COMMANDS * self.followup_actions;
        if plan.complete
            && plan.commands.iter().any(|cmd| match cmd {
                Command::ActivateProfessionAbility { ability_id, .. }
                    if state.rule_version == crate::domain::RuleVersion::Test =>
                {
                    matches!(
                        ability_id.as_str(),
                        "illusion" | crate::rules::dual::BACKLIGHT
                    )
                }
                _ => is_fire_preparation(cmd),
            })
        {
            // 改牌、逆光與預定的接續陣法一起評估。暗牌打斷時，從實際局面繼續搜尋。
            for command in plan.commands.iter().skip(1) {
                if state.pending_choice.is_some()
                    || state.pending_randomness.is_some()
                    || state.current_player() != Some(self.player)
                    || matches!(state.status, GameStatus::Finished { .. })
                {
                    break;
                }
                let Ok(events) = self.rules.decide_command(&state, command.clone()) else {
                    break;
                };
                observe(&mut state, &mut memories, events);
                budget -= 1;
            }
        }
        let mut trace = Vec::new();
        let mut completed = 0;
        for _ in 0..budget {
            if self.advance(&mut state, &mut memories, &mut rng).is_none()
                || matches!(state.status, GameStatus::Finished { .. })
                || (completed >= self.followup_actions && state.pending_choice.is_none())
            {
                break;
            }
            let actor = state
                .pending_choice
                .as_ref()
                .map(|choice| &choice.player)
                .or_else(|| state.current_player())?
                .clone();
            let seat = state
                .turn_order
                .iter()
                .position(|player| player == &actor)?;
            let side = if state
                .players
                .iter()
                .any(|player| player.id == actor && &player.team == self.team)
            {
                1.0
            } else {
                -1.0
            };
            let key = information_set(&state, &actor, &memories[seat])?;
            if !self.nodes.contains_key(&key) {
                // 比較轉職的第一次接招時，完整檢查所有選牌，避免略過低階專屬陣法。
                let decision = if self.followup_actions > 1
                    && completed == 0
                    && actor == *self.player
                    && state.turn_number > self.first_turn
                {
                    commands::decision_for_policy(&state, &actor, false)
                } else {
                    commands::decision_for_rollout(&state, &actor)
                }
                .ok()?;
                let scoring = position_scorer(&state, &decision, &memories[seat], true);
                let mut candidates = decision
                    .candidates
                    .iter()
                    .map(|candidate| {
                        let score = scoring.candidate(candidate);
                        let score = if candidate.role == Some(MainPhaseCommandRole::ActiveEffect) {
                            scoring.opaque_effect_value(candidate, score) - 1
                        } else {
                            score
                        };
                        (score, candidate)
                    })
                    .collect::<Vec<_>>();
                candidates.sort_by_key(|(value, _)| std::cmp::Reverse(*value));
                let mut professions = std::collections::HashSet::new();
                candidates.retain(|(_, c)| match &c.command {
                    Command::ChangeProfession { profession, .. } => {
                        professions.insert(profession.clone())
                    }
                    _ => true,
                });
                let main_action = candidates
                    .iter()
                    .find(|(_, candidate)| candidate.role == Some(MainPhaseCommandRole::Action));
                let mut selected = candidates
                    .iter()
                    .take(REPLY_WIDTH)
                    .map(|(_, candidate)| (*candidate).clone())
                    .collect::<Vec<_>>();
                if let Some((_, main)) = main_action
                    && selected
                        .iter()
                        .all(|candidate| candidate.role != Some(MainPhaseCommandRole::Action))
                {
                    selected.pop();
                    selected.push((*main).clone());
                }
                let edges = (0..selected.len()).map(|_| Edge::default()).collect();
                self.nodes.insert(
                    key.clone(),
                    Node {
                        candidates: selected,
                        edges,
                    },
                );
            }
            let node = self.nodes.get(&key)?;
            let branch = node.select(side);
            let candidate = node.candidates.get(branch)?;
            let Some(events) = execute(self.rules, &state, candidate, &mut rng) else {
                break;
            };
            if actor == *self.player
                && state.turn_number > self.first_turn
                && candidate.role == Some(MainPhaseCommandRole::Action)
            {
                completed += 1;
            }
            observe(&mut state, &mut memories, events);
            trace.push((key, branch));
        }
        let root = state
            .turn_order
            .iter()
            .position(|player| player == self.player)?;
        let mut scores = None;
        let reward = match &state.status {
            GameStatus::Finished { conclusion } => match &conclusion.outcome {
                GameOutcome::Winner(team) if team == self.team => WIN,
                GameOutcome::Winner(_) => -WIN,
                GameOutcome::Draw => 0,
            },
            _ => {
                let decision = Decision {
                    player: self.player.clone(),
                    view: state_for(&state, Viewer::Player(self.player.clone())),
                    candidates: Vec::new(),
                };
                let scoring = position_scorer(&state, &decision, &memories[root], true);
                // 每項資源只保留一次局面變化，另由終局處理勝負。
                let breakdown = self.weights.delta(self.initial, scoring.tactical_scores());
                scores = Some(breakdown);
                breakdown.total().clamp(-WIN / 2, WIN / 2)
            }
        };
        for (key, branch) in trace {
            self.nodes.get_mut(&key)?.edges[branch].update(reward);
        }
        Some(TacticalWorld {
            scores,
            reward,
            lost_before_next_action: reward == -WIN && completed == 0,
        })
    }

    fn advance(
        &self,
        state: &mut GameState,
        memories: &mut [HandKnowledge],
        rng: &mut SimulationRng,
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
            } else if matches!(state.status, GameStatus::Finished { .. })
                || state.pending_choice.is_some()
                || state.phase == Phase::ActiveEffects
            {
                return Some(());
            } else {
                self.rules.advance_automatic(state).ok()?
            };
            if events.is_empty() {
                return None;
            }
            observe(state, memories, events);
        }
        None
    }
}

fn information_set(
    state: &GameState,
    actor: &PlayerId,
    memory: &HandKnowledge,
) -> Option<InformationSet> {
    let mut view = state_for(state, Viewer::Player(actor.clone()));
    for hand in &mut view.hands {
        if let PublicCardRefs::Known(cards) = &mut hand.cards {
            cards.sort_unstable();
        }
    }
    // 合併該席無法區分的局面。其他席位的暗牌或私下看過的牌不進入索引。
    serde_json::to_vec(&(actor, view, memory)).ok()
}

pub(super) fn execute(
    rules: &OfficialRules,
    state: &GameState,
    candidate: &Candidate,
    rng: &mut SimulationRng,
) -> Option<Vec<GameEvent>> {
    let command = if let Some(count) = candidate.random_hand_count {
        let next = state
            .turn_order
            .get((state.current_turn_index + 1) % state.turn_order.len())?;
        let mut cards = state.hand(next)?.to_vec();
        cards.sort_unstable();
        rng.shuffle_prefix(&mut cards, count);
        cards.truncate(count);
        candidate.with_random_hand(cards)?
    } else {
        candidate.command.clone()
    };
    rules
        .decide_command(state, command)
        .ok()
        .filter(|events| !events.is_empty())
}

fn observe(state: &mut GameState, memories: &mut [HandKnowledge], events: Vec<GameEvent>) {
    for (player, memory) in state.turn_order.iter().zip(memories) {
        memory.observe(player, &events);
    }
    for event in events {
        apply_event(state, &event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{CardInstanceId, GameSetup};

    fn samples(rewards: [i32; 2]) -> [Edge; 2] {
        rewards.map(|total| Edge { total, visits: 1 })
    }

    #[test]
    fn close_or_disagreeing_samples_get_more_worlds_than_a_clear_result() {
        let baseline = samples([12, 14]);
        for (other, expected) in [
            ([60, 70], 0),
            ([-60, -70], 0),
            ([18, 20], MAX_WORLDS - INITIAL_WORLDS),
            ([57, -21], MAX_WORLDS - INITIAL_WORLDS),
        ] {
            let comparison = paired_comparison(1, &baseline, &samples(other), 0, false).unwrap();
            assert_eq!(comparison.extra_worlds(f64::INFINITY), expected);
        }
    }

    #[test]
    fn incomplete_worlds_and_inconsistent_shield_attacks_are_not_counted() {
        let baseline = samples([10, 20]);
        let incomplete = [
            Edge {
                total: 22,
                visits: 1,
            },
            Edge::default(),
        ];
        let comparison = paired_comparison(1, &baseline, &incomplete, 0, false).unwrap();
        assert_eq!(comparison.pairs, 1);
        assert_eq!(comparison.gain, 6.0);
        assert!(paired_comparison(1, &baseline, &samples([20, 19]), 0, true).is_none());
    }

    #[test]
    fn information_sets_distinguish_remembered_cards_per_seat() {
        let a = PlayerId::new("a");
        let b = PlayerId::new("b");
        let mut state = GameState::from_setup(&GameSetup::two_player(a.clone(), b.clone(), 100));
        let secret = CardInstanceId::new(1);
        state.hand_mut(&b).unwrap().push(secret);
        state.deck.push(CardInstanceId::new(2));
        let blank = HandKnowledge::default();
        let mut memory = blank.clone();
        memory.observe(
            &a,
            &[GameEvent::HandInspected {
                viewer: a.clone(),
                target: b.clone(),
                cards: vec![secret],
            }],
        );
        let a_unaware = information_set(&state, &a, &blank).unwrap();
        let b_aware = information_set(&state, &b, &blank).unwrap();
        assert_ne!(a_unaware, information_set(&state, &a, &memory).unwrap());
        let unknown = state.deck[0];
        state.deck[0] = secret;
        state.hand_mut(&b).unwrap()[0] = unknown;
        assert_eq!(a_unaware, information_set(&state, &a, &blank).unwrap());
        assert_ne!(b_aware, information_set(&state, &b, &blank).unwrap());
    }
}
