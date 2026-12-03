use super::{
    Candidate, Decision, HandCountCurve,
    belief::Belief,
    commands,
    knowledge::HandKnowledge,
    rollout::{SimulationRng, public_seed},
    scoring::{DamageProgress, position_scorer},
    search::{Plan, is_fire_preparation},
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
const PAIRED_WORLDS: usize = 2;
const EXTRA_ROLLOUTS: usize = 1;
const MAX_COMMANDS: usize = 16;
const MAX_AUTOMATIC_STEPS: usize = 24;
const WIN: i32 = 1_000;

pub(super) struct SearchResult {
    pub plan: usize,
    pub rollouts: usize,
    pub gain: i32,
}

#[derive(Default)]
struct Edge {
    visits: u32,
    total: i32,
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
    curve: HandCountCurve,
    first_turn: u64,
    initial: i32,
    damage_progress: DamageProgress<'a>,
    nodes: HashMap<InformationSet, Node>,
}

pub(super) fn choose(
    rules: &OfficialRules,
    state: &GameState,
    decision: &Decision,
    memories: &[HandKnowledge],
    curve: HandCountCurve,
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
        if branches
            .iter()
            .any(|(_, candidate)| group(&candidate.command) == group(command))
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
    let initial = position_scorer(state, decision, &memories[root], curve, true);
    let mut search = Search {
        rules,
        player: &decision.player,
        team,
        curve,
        first_turn: state.turn_number,
        initial: initial.position_value(),
        damage_progress: initial.damage_progress(),
        nodes: HashMap::new(),
    };
    let mut results = (0..branches.len())
        .map(|_| std::array::from_fn::<_, PAIRED_WORLDS, _>(|_| Edge::default()))
        .collect::<Vec<_>>();
    let seed = public_seed(decision);
    for sample in 0..PAIRED_WORLDS {
        let mut rng = SimulationRng(seed.wrapping_add(sample as u64));
        let Some(world) = belief.sample(&mut rng) else {
            continue;
        };
        // 各根分支對照相同未知牌與亂數起點。
        for (outcomes, (plan, candidate)) in results.iter_mut().zip(&branches) {
            if let Some(reward) = search.play(
                world.clone(),
                candidate,
                &plans[*plan],
                rng,
                memories.to_vec(),
            ) {
                outcomes[sample].update(reward);
            }
        }
    }
    if results[0].iter().all(|edge| edge.visits == 0) {
        return None;
    }
    for index in 0..EXTRA_ROLLOUTS {
        let sample = index % PAIRED_WORLDS;
        let visits = results.iter().map(|outcomes| outcomes[sample].visits).sum();
        let Some(branch) = (0..results.len())
            .filter(|&i| results[i][sample].visits != 0)
            .max_by(|&a, &b| {
                results[a][sample]
                    .priority(1.0, visits)
                    .total_cmp(&results[b][sample].priority(1.0, visits))
            })
        else {
            continue;
        };
        let mut rng = SimulationRng(seed.wrapping_add(sample as u64));
        if let Some(world) = belief.sample(&mut rng)
            && let Some(reward) = search.play(
                world,
                branches[branch].1,
                &plans[branches[branch].0],
                rng,
                memories.to_vec(),
            )
        {
            results[branch][sample].update(reward);
        }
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
    let (best, gain) = (1..results.len())
        .filter_map(|branch| {
            let mut delta = 0.0;
            let mut paired = 0;
            let mut all_improved = true;
            for (base, other) in results[0].iter().zip(&results[branch]) {
                if base.visits > 0 && other.visits > 0 {
                    let difference = other.average() - base.average();
                    delta += difference;
                    paired += 1;
                    all_improved &= difference > 0.0;
                }
            }
            // 同一單張攻擊打在防護罩上時，樣本必須一致支持才值得換掉較珍貴的牌。
            if !all_improved
                && attacks_shield
                && matches!((&branches[0].1.command, &branches[branch].1.command),
                    (Command::PerformFormation { formation_id: first, cards: a, .. },
                     Command::PerformFormation { formation_id: other, cards: b, .. })
                        if first == other && a.len() == 1 && b.len() == 1)
            {
                return None;
            }
            // 保留一份局面估值作為對照，避免單一樣本的小幅差距蓋過已知牌面的代價。
            let margin = plans[branches[branch].0].estimate - plans[branches[0].0].estimate;
            let prior = margin.clamp(-WIN / 2, WIN / 2);
            (paired > 0).then(|| (branch, (delta + f64::from(prior)) / f64::from(paired + 1)))
        })
        .filter(|&(_, gain)| gain > 4.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0, 0.0));
    Some(SearchResult {
        plan: branches[best].0,
        rollouts: results
            .iter()
            .flatten()
            .map(|edge| edge.visits as usize)
            .sum(),
        gain: gain.round() as i32,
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
    ) -> Option<i32> {
        let events = execute(self.rules, &state, first, &mut rng)?;
        observe(&mut state, &mut memories, events);
        let mut budget = MAX_COMMANDS;
        if plan.complete && plan.commands.iter().any(is_fire_preparation) {
            // 火靈改牌與接續陣法一起評估。暗牌打斷時，從實際局面繼續搜尋。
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
        let mut completed_next_action = false;
        for _ in 0..budget {
            if self.advance(&mut state, &mut memories, &mut rng).is_none()
                || matches!(state.status, GameStatus::Finished { .. })
                || (completed_next_action && state.pending_choice.is_none())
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
                let decision = commands::decision_for_rollout(&state, &actor).ok()?;
                let scoring = position_scorer(&state, &decision, &memories[seat], self.curve, true);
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
            completed_next_action |= actor == *self.player
                && state.turn_number > self.first_turn
                && candidate.role == Some(MainPhaseCommandRole::Action);
            observe(&mut state, &mut memories, events);
            trace.push((key, branch));
        }
        let root = state
            .turn_order
            .iter()
            .position(|player| player == self.player)?;
        let reward = match &state.status {
            GameStatus::Finished { conclusion } => match &conclusion.outcome {
                GameOutcome::Winner(team) if team == self.team => WIN,
                GameOutcome::Winner(_) => -WIN,
                GameOutcome::Draw => 0,
            },
            _ => (position(&state, self.player, &memories[root], self.curve) - self.initial
                + self.damage_progress.score(&state))
            .clamp(-WIN / 2, WIN / 2),
        };
        for (key, branch) in trace {
            self.nodes.get_mut(&key)?.edges[branch].update(reward);
        }
        Some(reward)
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

fn position(
    state: &GameState,
    player: &PlayerId,
    knowledge: &HandKnowledge,
    curve: HandCountCurve,
) -> i32 {
    let decision = Decision {
        player: player.clone(),
        view: state_for(state, Viewer::Player(player.clone())),
        candidates: Vec::new(),
    };
    position_scorer(state, &decision, knowledge, curve, true).position_value()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{CardInstanceId, GameSetup};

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
