use crate::domain::{
    CardInstanceId, Element, GameError, GameEvent, GameResult, GameState, JIANGHU_MODULE_ID,
    JianghuState, JianghuStateKind, PendingResolution, PlayerId, ProfessionId, RandomnessDeck,
    StatusDuration, StatusEffect, StatusOwner, ValidationError,
    hp::{HpChangePlan, HpChangeRequest},
    targeting::{RulePlayerTarget, TurnOrderTargets},
};
use crate::rules::{
    AttackCategory, AttackPlanDef, BaseFormationSpec, DamageTarget, EffectDef, EffectPlan,
    FormationCategory, FormationDef, FormationEffect, FormationPattern, PointFormula, SpellPlanDef,
    formation_resolved_on_previous_turn, official_formation_registry,
};
use crate::rules::{ProfessionAbilityEffect, ProfessionChangeCandidate, SubmittedCardFacts};

pub(crate) const YANG_AURA_STATUS: &str = "JianghuYangAura";
pub(crate) const DANCING_YANG_ART: &str = "jianghu:dancing-yang-art";

pub(crate) const LONE_WANDERER_ID: &str = "jianghu:lone-wanderer";
pub(crate) const SWORDSMAN_ID: &str = "jianghu:swordsman";
pub(crate) const SWORD_SAGE_ID: &str = "jianghu:sword-sage";
pub(crate) const QI_CULTIVATOR_ID: &str = "jianghu:qi-cultivator";
pub(crate) const QI_GRANDMASTER_ID: &str = "jianghu:qi-grandmaster";
pub(crate) const INK_SEEKER_ID: &str = "jianghu:ink-seeker";
pub(crate) const BOOK_IMMORTAL_ID: &str = "jianghu:book-immortal";
pub(crate) const POISONER_ID: &str = "jianghu:poisoner";
pub(crate) const POISON_SAINT_ID: &str = "jianghu:poison-saint";

pub(crate) const THOUSAND_BLADES_SWORD_ART: &str = "jianghu:thousand-blades-sword-art";
pub(crate) const SNOW_TREADING_SWORD_ART: &str = "jianghu:snow-treading-sword-art";
pub(crate) const FLOWING_SHADOW_SWORD: &str = "jianghu:flowing-shadow-remnant-light-sword";
pub(crate) const THOUSAND_BLADES_FLYING_FEATHER: &str = "jianghu:thousand-blades-flying-feather";
pub(crate) const SNOW_TREADING_REFLECTED_MOON: &str = "jianghu:snow-treading-reflected-moon";
pub(crate) const FLOWING_SHADOW_CLOUD_BREAKING: &str =
    "jianghu:flowing-shadow-cloud-breaking-sword";
pub(crate) const WATER_DOTTING_FAN: &str = "jianghu:water-dotting-fan";
pub(crate) const WIND_RIDING_FAN: &str = "jianghu:wind-riding-fan";
pub(crate) const FAN_BEYOND_HEAVEN: &str = "jianghu:fan-beyond-heaven";
pub(crate) const POISON_DART: &str = "jianghu:poison-dart";
pub(crate) const POISON_SMOKE: &str = "jianghu:poison-smoke";
pub(crate) const THOUSAND_POISON_HAND: &str = "jianghu:thousand-poison-hand";
pub(crate) const LINGERING_FROST_HAND: &str = "jianghu:lingering-frost-hand";
pub(crate) const KING_YAMA_DECREE: &str = "jianghu:king-yama-decree";

pub(crate) fn timed_effect_reductions(
    state: &GameState,
    target: &PlayerId,
) -> Vec<crate::domain::TimedEffectReduction> {
    if !state.has_rule_module(JIANGHU_MODULE_ID) {
        return Vec::new();
    }
    let mut reductions = crate::rules::timed_effect::status_reductions(state, target, |id| {
        id.starts_with("jianghu-fan-beyond-heaven-")
            || id.starts_with("jianghu-lingering-frost-")
            || id.starts_with("jianghu-snow-treading-")
            || id.starts_with("jianghu-water-dotting-fan-")
    });
    reductions.extend(
        state
            .jianghu_states
            .iter()
            .filter(|active| active.owner == *target)
            .map(|active| {
                let (new_remaining_turns, new_expires_on_turn) =
                    if active.kind == JianghuStateKind::Poison {
                        (active.remaining_turns.saturating_sub(1), None)
                    } else {
                        (active.remaining_turns, None)
                    };
                crate::domain::TimedEffectReduction::JianghuState {
                    owner: active.owner.clone(),
                    kind: active.kind,
                    old_remaining_turns: active.remaining_turns,
                    new_remaining_turns,
                    old_expires_on_turn: active.expires_on_turn,
                    new_expires_on_turn,
                }
            }),
    );
    reductions
}

pub(crate) fn formation_specs() -> Vec<BaseFormationSpec> {
    vec![
        attack(
            THOUSAND_BLADES_SWORD_ART,
            "千鋒劍訣",
            "金行牌＋同級牌；物理攻擊，點數＝等級總和×３；進入千鋒",
            AttackCategory::Physical,
            FormationPattern::Custom("metal-and-same-level".to_string()),
            PointFormula::LevelSumTimes(3),
        ),
        attack(
            SNOW_TREADING_SWORD_ART,
            "踏雪劍訣",
            "水行牌＋同級牌；特殊攻擊，點數＝等級總和×３；進入踏雪",
            AttackCategory::Special,
            FormationPattern::Custom("water-and-same-level".to_string()),
            PointFormula::LevelSumTimes(3),
        ),
        attack(
            FLOWING_SHADOW_SWORD,
            "流影殘光劍",
            "三張不同等級牌；特殊攻擊，點數＝等級總和×３",
            AttackCategory::Special,
            FormationPattern::Custom("three-different-levels".to_string()),
            PointFormula::LevelSumTimes(3),
        ),
        attack(
            THOUSAND_BLADES_FLYING_FEATHER,
            "千鋒飛羽",
            "金金＋５級牌；物理攻擊，固定３０點",
            AttackCategory::Physical,
            FormationPattern::Custom("metal-metal-and-level-five".to_string()),
            PointFormula::Fixed(30),
        ),
        attack(
            SNOW_TREADING_REFLECTED_MOON,
            "踏雪映月",
            "水水＋５級牌；特殊攻擊，固定３０點",
            AttackCategory::Special,
            FormationPattern::Custom("water-water-and-level-five".to_string()),
            PointFormula::Fixed(30),
        ),
        attack(
            FLOWING_SHADOW_CLOUD_BREAKING,
            "流影崩雲劍",
            "１至５級牌各一張；特殊攻擊，固定８０點",
            AttackCategory::Special,
            FormationPattern::Custom("levels-one-through-five".to_string()),
            PointFormula::Fixed(80),
        ),
        attack(
            WATER_DOTTING_FAN,
            "點水扇",
            "１級牌；特殊攻擊，固定５點",
            AttackCategory::Special,
            FormationPattern::Custom("single-level-one".to_string()),
            PointFormula::Fixed(5),
        ),
        attack(
            WIND_RIDING_FAN,
            "凌風扇",
            "３級牌；特殊攻擊，固定１０點",
            AttackCategory::Special,
            FormationPattern::Custom("single-level-three".to_string()),
            PointFormula::Fixed(10),
        ),
        attack(
            FAN_BEYOND_HEAVEN,
            "天外飛扇",
            "５級牌；特殊攻擊，固定０點；上家下回合行動後扣２０",
            AttackCategory::Special,
            FormationPattern::Custom("single-level-five".to_string()),
            PointFormula::Fixed(0),
        ),
        spell(
            POISON_DART,
            "毒鏢",
            "金行牌；下家中毒１回合",
            false,
            FormationPattern::ExactElements(vec![Element::Metal]),
        ),
        spell(
            POISON_SMOKE,
            "毒煙",
            "火行牌＋木行牌；翻開時下家中毒１回合",
            true,
            FormationPattern::ExactElements(vec![Element::Fire, Element::Wood]),
        ),
        spell(
            THOUSAND_POISON_HAND,
            "千毒手",
            "三張不同行同級牌；下家扣１０並中毒２回合",
            false,
            FormationPattern::Custom("three-different-elements-same-level".to_string()),
        ),
        spell(
            LINGERING_FROST_HAND,
            "殘霜手",
            "三張水行牌；下家無法行動及抽牌１回合，並中毒２回合",
            false,
            FormationPattern::Custom("three-water".to_string()),
        ),
        spell(
            KING_YAMA_DECREE,
            "閻王令",
            "１級牌；對方生命值４０以下時直接獲勝",
            false,
            FormationPattern::Custom("single-level-one".to_string()),
        ),
    ]
}

pub(super) fn attack(
    id: &str,
    name: &str,
    rule_text: &str,
    category: AttackCategory,
    pattern: FormationPattern,
    point_formula: PointFormula,
) -> BaseFormationSpec {
    BaseFormationSpec {
        formation: FormationDef {
            id: id.to_string(),
            name: name.to_string(),
            rule_text: rule_text.to_string(),
            category: FormationCategory::Attack,
            pattern,
            effect_id: id.to_string(),
            point_formula: point_formula.clone(),
        },
        effect: EffectDef {
            id: id.to_string(),
            plan: EffectPlan::Attack(AttackPlanDef {
                category,
                point_formula,
                damage_target: DamageTarget::PreviousPlayer,
            }),
        },
    }
}

fn spell(
    id: &str,
    name: &str,
    rule_text: &str,
    passive: bool,
    pattern: FormationPattern,
) -> BaseFormationSpec {
    let plan = SpellPlanDef {
        resolver_id: id.to_string(),
        player_facing_effect: player_facing_formation_effect(id),
    };
    BaseFormationSpec {
        formation: FormationDef {
            id: id.to_string(),
            name: name.to_string(),
            rule_text: rule_text.to_string(),
            category: FormationCategory::Spell,
            pattern,
            effect_id: id.to_string(),
            point_formula: PointFormula::Fixed(0),
        },
        effect: EffectDef {
            id: id.to_string(),
            plan: if passive {
                EffectPlan::PassiveSpell(plan)
            } else {
                EffectPlan::ActiveSpell(plan)
            },
        },
    }
}

fn player_facing_formation_effect(id: &str) -> FormationEffect {
    match id {
        POISON_DART => FormationEffect::PoisonNextPlayer { duration_turns: 1 },
        POISON_SMOKE | LINGERING_FROST_HAND => FormationEffect::CoverCounter,
        THOUSAND_POISON_HAND => FormationEffect::DamageNextTeamAndPoisonNextPlayer {
            damage: 10,
            duration_turns: 2,
        },
        KING_YAMA_DECREE => FormationEffect::WinIfNextTeamHpAtMost { hp_threshold: 40 },
        _ => panic!("Jianghu formation `{id}` is missing a player-facing effect fact"),
    }
}

pub(crate) fn is_profession_formation(formation_id: &str) -> bool {
    matches!(
        formation_id,
        THOUSAND_BLADES_SWORD_ART
            | SNOW_TREADING_SWORD_ART
            | FLOWING_SHADOW_SWORD
            | THOUSAND_BLADES_FLYING_FEATHER
            | SNOW_TREADING_REFLECTED_MOON
            | FLOWING_SHADOW_CLOUD_BREAKING
            | WATER_DOTTING_FAN
            | WIND_RIDING_FAN
            | FAN_BEYOND_HEAVEN
            | POISON_DART
            | POISON_SMOKE
            | THOUSAND_POISON_HAND
            | LINGERING_FROST_HAND
            | KING_YAMA_DECREE
    )
}

pub(crate) fn can_use_profession_formation(
    enabled_modules: &[crate::domain::RuleModuleId],
    profession: Option<&ProfessionId>,
    formation_id: &str,
) -> bool {
    let Some(profession) = profession else {
        return false;
    };
    let inherits = |ancestor: &str| {
        crate::rules::profession::inherits_from(
            enabled_modules,
            profession,
            &ProfessionId::new(ancestor),
        )
    };
    match formation_id {
        THOUSAND_BLADES_SWORD_ART | SNOW_TREADING_SWORD_ART | FLOWING_SHADOW_SWORD => {
            inherits(SWORDSMAN_ID)
        }
        THOUSAND_BLADES_FLYING_FEATHER
        | SNOW_TREADING_REFLECTED_MOON
        | FLOWING_SHADOW_CLOUD_BREAKING => profession.as_str() == SWORD_SAGE_ID,
        WATER_DOTTING_FAN | WIND_RIDING_FAN => {
            matches!(profession.as_str(), INK_SEEKER_ID | BOOK_IMMORTAL_ID)
        }
        FAN_BEYOND_HEAVEN => profession.as_str() == BOOK_IMMORTAL_ID,
        POISON_DART | POISON_SMOKE | THOUSAND_POISON_HAND => inherits(POISONER_ID),
        LINGERING_FROST_HAND | KING_YAMA_DECREE => profession.as_str() == POISON_SAINT_ID,
        _ => false,
    }
}

pub(crate) fn has_state(state: &GameState, player: &PlayerId, kind: JianghuStateKind) -> bool {
    state
        .jianghu_states
        .iter()
        .any(|active| &active.owner == player && active.kind == kind)
}

pub(crate) fn team_has_poison(state: &GameState, team: &crate::domain::TeamId) -> bool {
    state.jianghu_states.iter().any(|active| {
        active.kind == JianghuStateKind::Poison
            && state
                .players
                .iter()
                .any(|player| player.id == active.owner && &player.team == team)
    })
}

pub(crate) fn player_has_poison(state: &GameState, player: &PlayerId) -> bool {
    state
        .jianghu_states
        .iter()
        .any(|active| active.kind == JianghuStateKind::Poison && active.owner == *player)
}

pub(crate) fn ignores_other_formation_effects(state: &GameState, player: &PlayerId) -> bool {
    has_state(state, player, JianghuStateKind::SnowTreading)
}

pub(crate) fn modify_attack_points(
    state: &GameState,
    player: &PlayerId,
    formation_id: &str,
    formula: &PointFormula,
    cards: &[CardInstanceId],
    points: i32,
) -> i32 {
    let abilities = crate::rules::profession::ability_ids_in_effect(state, player);
    let points = if formation_id == "five-streams-unite"
        && (abilities.contains(&"jianghu:pure-yang-force")
            || abilities.contains(&"jianghu:extreme-yang-force"))
    {
        points + 15
    } else {
        points
    };
    if formation_id != THOUSAND_BLADES_SWORD_ART
        && !has_state(state, player, JianghuStateKind::ThousandBlades)
    {
        return points;
    }
    let raised = cards
        .iter()
        .filter_map(|card| state.card_level_for(player, *card))
        .filter(|level| *level < 5)
        .count() as i32;
    match formula {
        PointFormula::LevelPlus(_) => points + raised.min(1),
        PointFormula::LevelSumTimes(multiplier) => points + raised * *multiplier as i32,
        PointFormula::ElementProductTimes {
            element,
            multiplier,
        } => {
            let matching_raised = cards
                .iter()
                .filter(|card| {
                    state
                        .effective_card_facts(player, **card)
                        .is_some_and(|facts| facts.element == *element && facts.level < 5)
                })
                .count() as i32;
            points + matching_raised * *multiplier as i32
        }
        PointFormula::Fixed(_) | PointFormula::TargetHandCountTimes(_) => points,
    }
}

pub(crate) fn halves_incoming_damage(
    state: &GameState,
    player: &PlayerId,
    category: &AttackCategory,
) -> bool {
    if crate::rules::pouch::profession_is_suppressed(state, player)
        || !matches!(
            category,
            AttackCategory::Elemental(Element::Wood | Element::Fire)
        )
    {
        return false;
    }
    state.statuses.iter().any(|status| {
        status.owner == StatusOwner::Player(player.clone()) && status.kind == YANG_AURA_STATUS
    })
}

pub(crate) fn extreme_yang_applies(
    state: &GameState,
    player: &PlayerId,
    formation_id: &str,
) -> bool {
    formation_id == "five-streams-unite"
        && crate::rules::profession::ability_ids_in_effect(state, player)
            .contains(&"jianghu:extreme-yang-force")
}

pub(crate) fn post_attack_events(
    state: &GameState,
    player: &PlayerId,
    formation_id: &str,
    used_cards: &[CardInstanceId],
    hp: &mut HpChangePlan,
) -> GameResult<Vec<GameEvent>> {
    let mut events = Vec::new();
    if formation_id == THOUSAND_BLADES_SWORD_ART {
        events.push(state_applied_event(
            state,
            player,
            JianghuStateKind::ThousandBlades,
            0,
        )?);
    }
    if formation_id == SNOW_TREADING_SWORD_ART {
        events.push(state_applied_event(
            state,
            player,
            JianghuStateKind::SnowTreading,
            0,
        )?);
    }
    if formation_id == FLOWING_SHADOW_SWORD {
        events.push(GameEvent::CounterEffectEstablished {
            owner: player.clone(),
            effect_id: FLOWING_SHADOW_SWORD.to_string(),
        });
    }
    let thousand = has_state(state, player, JianghuStateKind::ThousandBlades);
    let snow = has_state(state, player, JianghuStateKind::SnowTreading);
    if matches!(
        formation_id,
        THOUSAND_BLADES_FLYING_FEATHER | FLOWING_SHADOW_CLOUD_BREAKING
    ) && thousand
    {
        events.push(hp_loss_to_previous_player(state, player, 20, hp)?);
    }
    if matches!(
        formation_id,
        SNOW_TREADING_REFLECTED_MOON | FLOWING_SHADOW_CLOUD_BREAKING
    ) && snow
    {
        for target in state
            .players
            .iter()
            .map(|entry| &entry.id)
            .filter(|target| *target != player)
        {
            events.extend(cannot_act_or_draw_events(
                state,
                target,
                "snow-treading",
                1,
            )?);
        }
    }
    let abilities = crate::rules::profession::ability_ids_in_effect(state, player);
    if formation_id == "five-streams-unite" && abilities.contains(&"jianghu:extreme-yang-force") {
        for target in state
            .players
            .iter()
            .map(|entry| &entry.id)
            .filter(|target| *target != player)
        {
            events.extend(
                cannot_act_or_draw_events(state, target, "extreme-yang", 1)?
                    .into_iter()
                    .filter(|event| {
                        matches!(
                            event,
                            GameEvent::StatusAdded { status } if status.kind == "CannotAct"
                        )
                    }),
            );
        }
    }
    if dancing_yang_adds_draw(state, player, formation_id, used_cards) {
        events.push(turn_draw_bonus_event(state, player));
    }
    let revised = state.rule_version == crate::domain::RuleVersion::Test;
    // 測試版的尋墨客和書仙只有青雲步一種發動能力。
    if revised
        && formation_id == WIND_RIDING_FAN
        && state.activated_profession_ability_turns.get(player) == Some(&state.turn_number)
    {
        events.push(turn_draw_bonus_event(state, player));
    }
    if !revised && is_meteor_active(state, player) {
        if formation_id == WIND_RIDING_FAN {
            events.push(turn_draw_bonus_event(state, player));
        }
        if formation_id == FAN_BEYOND_HEAVEN {
            events.push(hp_loss_to_previous_player(state, player, 20, hp)?);
        }
    } else if formation_id == FAN_BEYOND_HEAVEN {
        let previous =
            TurnOrderTargets::new(state).player_target(player, RulePlayerTarget::PreviousPlayer)?;
        // 觀火要在施展時檢查施術者，不能在扣血時改檢查受術者。
        if revised
            && (super::dual::protected(state, &previous)
                || matches!(
                    crate::rules::base::formation_use::formation_hp_request(
                        state,
                        player,
                        &TurnOrderTargets::new(state).team_of(&previous)?,
                        -20
                    ),
                    HpChangeRequest::Prevented(_)
                ))
        {
            return Ok(events);
        }
        let expires_on = TurnOrderTargets::new(state).nth_future_turn_for_player(&previous, 1)?;
        events.push(GameEvent::StatusAdded {
            status: StatusEffect {
                id: format!("jianghu-fan-beyond-heaven-{}", state.turn_number),
                owner: StatusOwner::Player(previous.clone()),
                kind: "JianghuFanBeyondHeaven".to_string(),
                value: Some(20),
                duration: StatusDuration::UntilTurnEndNumber {
                    player: previous,
                    turn_number: expires_on,
                },
            },
        });
    }
    if formation_id == WATER_DOTTING_FAN {
        let previous =
            TurnOrderTargets::new(state).player_target(player, RulePlayerTarget::PreviousPlayer)?;
        let threshold = if abilities.contains(&"confluence:meteor-water")
            || (!revised && is_meteor_active(state, player))
        {
            3
        } else {
            4
        };
        if !super::dual::protected(state, &previous)
            && formation_resolved_on_previous_turn(state, &previous)
                .and_then(|last| {
                    super::formation_card_count(state, &last.formation_id, last.used_cards.len())
                })
                .is_some_and(|count| count >= threshold)
        {
            events.extend(cannot_act_or_draw_events(
                state,
                &previous,
                "water-dotting-fan",
                1,
            )?);
        }
    }
    Ok(events)
}

pub(crate) fn shorten_enemy_status(state: &GameState, mut status: StatusEffect) -> StatusEffect {
    let StatusOwner::Player(owner) = &status.owner else {
        return status;
    };
    let Some(current) = state.current_player() else {
        return status;
    };
    let targets = TurnOrderTargets::new(state);
    if current == owner
        || (state.rule_version == crate::domain::RuleVersion::Test
            && targets.team_of(current).ok() == targets.team_of(owner).ok())
    {
        return status;
    }
    let has_righteous_spirit = crate::rules::profession::ability_ids_in_effect(state, owner)
        .contains(&"jianghu:righteous-spirit");
    if !has_righteous_spirit {
        return status;
    }
    if let StatusDuration::UntilTurnEndNumber {
        player,
        turn_number,
    } = &mut status.duration
        && let Ok(next_turn) = TurnOrderTargets::new(state).nth_future_turn_for_player(player, 1)
        && *turn_number > next_turn
    {
        *turn_number = next_turn;
    }
    status
}

pub(crate) fn active_spell_events(
    state: &GameState,
    player: &PlayerId,
    resolver_id: &str,
    hp: &mut HpChangePlan,
) -> GameResult<
    Option<(
        Vec<GameEvent>,
        Option<crate::domain::hp::FormationHpEffectOutcome>,
    )>,
> {
    let target =
        TurnOrderTargets::new(state).player_target(player, RulePlayerTarget::NextPlayer)?;
    let (events, outcome) = match resolver_id {
        POISON_DART => (vec![poison_event(state, &target, 1)], None),
        THOUSAND_POISON_HAND => {
            let mut effect = hp.begin_formation_effect();
            let events = vec![
                formation_effect_hp_loss_for_player(state, &mut effect, player, &target, 10)?,
                poison_event(state, &target, 2),
            ];
            (events, Some(effect.finish()))
        }
        LINGERING_FROST_HAND => {
            let mut events = cannot_act_or_draw_events(state, &target, "lingering-frost", 1)?;
            events.push(poison_event(state, &target, 2));
            (events, None)
        }
        KING_YAMA_DECREE => {
            let opposing_team = TurnOrderTargets::new(state).team_of(&target)?;
            let hp = state
                .hp
                .iter()
                .find(|entry| entry.team == opposing_team)
                .ok_or_else(|| {
                    GameError::Validation(ValidationError::MissingTeamHp(opposing_team.clone()))
                })?
                .hp;
            if hp > 40 {
                (Vec::new(), None)
            } else {
                (
                    vec![GameEvent::KingYamaDecreeVictoryAchieved {
                        player: player.clone(),
                        team: TurnOrderTargets::new(state).team_of(player)?,
                    }],
                    None,
                )
            }
        }
        _ => return Ok(None),
    };
    Ok(Some((events, outcome)))
}

pub(crate) fn poison_smoke_flip_events(state: &GameState, events: &[GameEvent]) -> Vec<GameEvent> {
    events
        .iter()
        .filter_map(|event| match event {
            GameEvent::PassiveFlipped {
                incoming_player,
                passive_id,
                outcome: crate::domain::PassiveFlipOutcome::Applied { .. },
                ..
            } if passive_id == POISON_SMOKE => Some(poison_event(state, incoming_player, 1)),
            _ => None,
        })
        .collect()
}

/// 規劃回合結束的單一江湖陣法效果與其立即結算的同命。
///
/// HP ledger 由 TurnEnd 的 outer resolution 持有；每個效果僅借用一個
/// Formation session，讓同命保持在 primary canonical event 的下一筆事實，
/// 且不能遞迴成新的 Formation effect。
pub(crate) fn turn_end_events(
    state: &GameState,
    hp: &mut HpChangePlan,
) -> GameResult<Option<Vec<GameEvent>>> {
    let Some(player) = state.current_player() else {
        return Ok(None);
    };
    if let Some(status) = state.statuses.iter().find(|status| {
        status.owner == StatusOwner::Player(player.clone())
            && status.kind == "JianghuFanBeyondHeaven"
            && matches!(
                status.duration,
                StatusDuration::UntilTurnEndNumber { turn_number, .. }
                    if turn_number == state.turn_number
            )
    }) {
        let team = TurnOrderTargets::new(state).team_of(player)?;
        let damage = status.value.unwrap_or(20);
        let mut effect = hp.begin_formation_effect();
        let request = if state.rule_version != crate::domain::RuleVersion::Test {
            crate::rules::base::formation_use::formation_hp_request(state, player, &team, -damage)
        } else if super::dual::protected(state, player) {
            HpChangeRequest::Prevented(-damage)
        } else {
            HpChangeRequest::By(-damage)
        };
        let hp_change = effect.plan(&team, request)?;
        let outcome = effect.finish();
        let mut sequence =
            crate::rules::formation_effect_sequence::FormationEffectSequence::new(state);
        sequence.append(
            hp,
            crate::rules::formation_effect_sequence::ResolvedFormationEffect::new(
                vec![GameEvent::JianghuDelayedDamageResolved {
                    owner: player.clone(),
                    status_id: status.id.clone(),
                    hp_change,
                }],
                outcome,
            ),
        )?;
        return Ok(Some(sequence.into_events()));
    }
    if state.phase == crate::domain::Phase::TurnDraw {
        return Ok(None);
    }
    if let Some(poison) = state.jianghu_states.iter().find(|active| {
        &active.owner == player
            && active.kind == JianghuStateKind::Poison
            && active.remaining_turns > 0
            && active.last_resolved_turn != Some(state.turn_number)
    }) {
        let previous =
            TurnOrderTargets::new(state).player_target(player, RulePlayerTarget::PreviousPlayer)?;
        let damage = poison_damage_per_turn(state.profession_for(&previous));
        let team = TurnOrderTargets::new(state).team_of(player)?;
        let mut effect = hp.begin_formation_effect();
        let hp_change = effect.plan(
            &team,
            crate::rules::base::formation_use::formation_hp_request(state, player, &team, -damage),
        )?;
        let outcome = effect.finish();
        let mut sequence =
            crate::rules::formation_effect_sequence::FormationEffectSequence::new(state);
        sequence.append(
            hp,
            crate::rules::formation_effect_sequence::ResolvedFormationEffect::new(
                vec![GameEvent::JianghuPoisonTicked {
                    owner: player.clone(),
                    damage,
                    remaining_turns: poison.remaining_turns - 1,
                    hp_change,
                }],
                outcome,
            ),
        )?;
        return Ok(Some(sequence.into_events()));
    }
    if let Some(active) = state.jianghu_states.iter().find(|active| {
        &active.owner == player
            && active.kind != JianghuStateKind::Poison
            && active.expires_on_turn == Some(state.turn_number)
    }) {
        return Ok(Some(vec![GameEvent::JianghuStateExpired {
            owner: player.clone(),
            kind: active.kind,
        }]));
    }
    Ok(None)
}

pub(crate) fn poison_damage_per_turn(source: Option<&ProfessionId>) -> i32 {
    if source.is_some_and(|profession| profession.as_str() == POISON_SAINT_ID) {
        15
    } else {
        10
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActivatedAbility {
    HeavenlyYangAura,
    BlazingYangArt,
    DancingYangArt,
    AzureCloudStep,
    MeteorStep,
}

pub(crate) struct ActivatedProvider;

impl crate::rules::profession::activated::ActivatedAbilityProvider for ActivatedProvider {
    type Kind = ActivatedAbility;

    const MODULE_ID: &'static str = JIANGHU_MODULE_ID;

    #[cfg(any(debug_assertions, test))]
    fn kinds() -> &'static [Self::Kind] {
        &[
            ActivatedAbility::HeavenlyYangAura,
            ActivatedAbility::BlazingYangArt,
            ActivatedAbility::DancingYangArt,
            ActivatedAbility::AzureCloudStep,
            ActivatedAbility::MeteorStep,
        ]
    }

    fn parse(id: &str) -> Option<Self::Kind> {
        Some(match id {
            "jianghu:heavenly-yang-aura" => ActivatedAbility::HeavenlyYangAura,
            "jianghu:blazing-yang-art" => ActivatedAbility::BlazingYangArt,
            DANCING_YANG_ART => ActivatedAbility::DancingYangArt,
            "jianghu:azure-cloud-step" => ActivatedAbility::AzureCloudStep,
            "jianghu:meteor-step" => ActivatedAbility::MeteorStep,
            _ => return None,
        })
    }

    fn id(kind: Self::Kind) -> &'static str {
        match kind {
            ActivatedAbility::HeavenlyYangAura => "jianghu:heavenly-yang-aura",
            ActivatedAbility::BlazingYangArt => "jianghu:blazing-yang-art",
            ActivatedAbility::DancingYangArt => DANCING_YANG_ART,
            ActivatedAbility::AzureCloudStep => "jianghu:azure-cloud-step",
            ActivatedAbility::MeteorStep => "jianghu:meteor-step",
        }
    }

    fn catalog_id(kind: Self::Kind) -> &'static str {
        Self::id(kind)
    }

    fn offers(
        context: &crate::rules::profession::activated::OfferContext<'_>,
    ) -> GameResult<Vec<crate::rules::profession::activated::AbilityOfferPlan<Self::Kind>>> {
        use crate::rules::profession::activated::{
            AbilityOfferPlan, AbilityPresentation, CompletionContract,
        };

        let mut offers = Vec::new();
        if context.selection.is_empty() && context.has::<_, Self>(ActivatedAbility::DancingYangArt)
        {
            offers.push(AbilityOfferPlan::new(
                ActivatedAbility::DancingYangArt,
                "舞陽訣",
                CompletionContract::absent(),
                AbilityPresentation::new(ProfessionAbilityEffect::PrepareFormationDrawBonus),
            ));
        }
        if context.selection.is_empty() && context.has_catalog_id("jianghu:divine-yang-aura") {
            offers.push(AbilityOfferPlan::new(
                ActivatedAbility::HeavenlyYangAura,
                "神陽罡",
                CompletionContract::absent(),
                AbilityPresentation::new(ProfessionAbilityEffect::ApplyYangAura),
            ));
        }
        if context.selection.len() == 1 {
            let selected = context.selection.first().expect("one selected Card");
            let card = context
                .state
                .card_def(selected)
                .ok_or(GameError::Validation(
                    ValidationError::MissingCardInstanceDefinition(selected),
                ))?;
            if matches!(card.element, Element::Wood | Element::Fire) {
                if context.has::<_, Self>(ActivatedAbility::HeavenlyYangAura) {
                    offers.push(AbilityOfferPlan::new(
                        ActivatedAbility::HeavenlyYangAura,
                        "天陽罡",
                        CompletionContract::absent(),
                        AbilityPresentation::new(ProfessionAbilityEffect::ApplyYangAura),
                    ));
                }
                if context.has::<_, Self>(ActivatedAbility::BlazingYangArt) {
                    offers.push(AbilityOfferPlan::new(
                        ActivatedAbility::BlazingYangArt,
                        "烈陽訣",
                        CompletionContract::fixed_target(selected),
                        AbilityPresentation::new(
                            ProfessionAbilityEffect::PrepareCardWithLevelBonus {
                                amount: 2,
                                maximum: 5,
                            },
                        ),
                    ));
                }
            }
            if matches!(card.element, Element::Wood | Element::Water)
                && context.has::<_, Self>(ActivatedAbility::AzureCloudStep)
            {
                azure_cloud_supply_plan(context.state, context.player, context.selection.cards())?;
                offers.push(AbilityOfferPlan::new(
                    ActivatedAbility::AzureCloudStep,
                    "青雲步",
                    CompletionContract::absent(),
                    AbilityPresentation::new(ProfessionAbilityEffect::DrawTwoThenReturnOne)
                        .discards_selected_cards(),
                ));
            }
            if context.has::<_, Self>(ActivatedAbility::MeteorStep)
                && is_meteor_step_card(context.state, context.player, selected)
            {
                offers.push(AbilityOfferPlan::new(
                    ActivatedAbility::MeteorStep,
                    "流星步",
                    CompletionContract::absent(),
                    AbilityPresentation::new(ProfessionAbilityEffect::PrepareMeteorEffect)
                        .discards_selected_cards(),
                ));
            }
        }
        Ok(offers)
    }

    fn resolve(
        context: &crate::rules::profession::activated::ResolveContext<'_>,
        kind: Self::Kind,
        mut builder: crate::rules::profession::activated::AbilityPlanBuilder<'_>,
    ) -> GameResult<crate::rules::profession::activated::AbilityEffectPlan> {
        let state = context.state;
        let player = context.player;
        match kind {
            ActivatedAbility::HeavenlyYangAura => {
                builder.push_consequence(GameEvent::StatusAdded {
                    status: StatusEffect {
                        id: format!("jianghu-heavenly-yang-aura-{}", state.turn_number),
                        owner: StatusOwner::Player(player.clone()),
                        kind: YANG_AURA_STATUS.to_string(),
                        value: None,
                        duration: StatusDuration::UntilTurnStart {
                            player: player.clone(),
                        },
                    },
                })?;
            }
            ActivatedAbility::BlazingYangArt => {
                let card = context.input.target_card.expect("completion validated");
                let current = state
                    .effective_card_facts(player, card)
                    .expect("validated Card has effective facts");
                builder.set_prepared(crate::domain::PreparedProfessionAbility {
                    player: player.clone(),
                    ability_id: Self::id(kind).to_string(),
                    card,
                    element: current.element,
                    level: crate::domain::EffectiveCardLevel::new(
                        current
                            .level
                            .value()
                            .saturating_add(2)
                            .min(crate::domain::MAX_CARD_LEVEL),
                    ),
                    allowed_formation_scope: vec!["base".to_string()],
                    prepared_on_turn: state.turn_number,
                    interpretation_revision: state.card_interpretation_revision + 1,
                })?;
            }
            ActivatedAbility::DancingYangArt | ActivatedAbility::MeteorStep => {
                let ability_id = Self::id(kind);
                builder.push_consequence(GameEvent::StatusAdded {
                    status: StatusEffect {
                        id: format!("{ability_id}-{}", state.turn_number),
                        owner: StatusOwner::Player(player.clone()),
                        kind: if kind == ActivatedAbility::MeteorStep {
                            "JianghuMeteor".to_string()
                        } else {
                            "JianghuDancingYang".to_string()
                        },
                        value: None,
                        duration: StatusDuration::UntilTurnEndNumber {
                            player: player.clone(),
                            turn_number: state.turn_number,
                        },
                    },
                })?;
                if kind == ActivatedAbility::MeteorStep {
                    builder.push_consequence(GameEvent::CardsMoved {
                        card_moves: ability_card_moves(state, player, context.selection.cards())?,
                    })?;
                }
            }
            ActivatedAbility::AzureCloudStep => {
                builder.push_consequence(GameEvent::CardsMoved {
                    card_moves: ability_card_moves(state, player, context.selection.cards())?,
                })?;
                let pile = deck_kind(builder.projected_state(), player);
                if let Some(event) = crate::rules::deck_supply::request_if_needed(
                    builder.projected_state(),
                    &pile,
                    2,
                    crate::domain::DeckPlacement::Bottom,
                    format!(
                        "jianghu:azure-cloud-step:{}:{}",
                        state.turn_number,
                        player.as_str()
                    ),
                    PendingResolution::JianghuAzureCloudStepDraw,
                )? {
                    builder.set_continuation(event)?;
                } else {
                    let events = azure_cloud_draw_events(builder.projected_state(), player)?;
                    for event in events {
                        if matches!(event, GameEvent::ChoiceRequested { .. }) {
                            builder.set_continuation(event)?;
                        } else {
                            builder.push_consequence(event)?;
                        }
                    }
                }
            }
        }
        Ok(builder.finish())
    }
}

pub(crate) fn after_azure_cloud_step_randomness_events(
    state: &GameState,
) -> GameResult<Vec<GameEvent>> {
    let player = state
        .current_player()
        .cloned()
        .ok_or(GameError::Validation(ValidationError::EmptyTurnOrder))?;
    azure_cloud_draw_events(state, &player)
}

fn azure_cloud_draw_events(state: &GameState, player: &PlayerId) -> GameResult<Vec<GameEvent>> {
    let drawn_cards = state
        .deck_for(player)
        .ok_or_else(|| GameError::Validation(ValidationError::UnknownPlayer(player.clone())))?
        .iter()
        .take(2)
        .copied()
        .collect::<Vec<_>>();
    Ok(vec![
        GameEvent::CardsDrawnForProfessionChoice {
            player: player.clone(),
            ability_id: "jianghu:azure-cloud-step".to_string(),
            cards: drawn_cards.clone(),
        },
        crate::rules::pending_choice::request_event(
            state,
            crate::domain::ChoiceRequest {
                player: player.clone(),
                kind: crate::domain::PendingChoiceKind::Card {
                    maximum: 1,
                    minimum: 1,
                    cards: drawn_cards,
                    can_decline: false,
                },
                resolution: PendingResolution::JianghuAzureCloudStepReturnOne,
            },
        )?,
    ])
}

fn deck_kind(state: &GameState, player: &PlayerId) -> RandomnessDeck {
    if state.uses_personal_decks() {
        RandomnessDeck::Player(player.clone())
    } else {
        RandomnessDeck::Shared
    }
}

fn azure_cloud_supply_plan(
    state: &GameState,
    player: &PlayerId,
    cards: &[CardInstanceId],
) -> GameResult<crate::rules::deck_supply::DeckSupplyPlan> {
    let mut projected = state.clone();
    crate::rules::projection::apply_event(
        &mut projected,
        &GameEvent::CardsMoved {
            card_moves: ability_card_moves(state, player, cards)?,
        },
    );
    crate::rules::deck_supply::plan(
        &projected,
        &deck_kind(&projected, player),
        2,
        crate::domain::DeckPlacement::Bottom,
    )
}

fn ability_card_moves(
    state: &GameState,
    player: &PlayerId,
    cards: &[CardInstanceId],
) -> GameResult<Vec<crate::domain::CardMoveDelta>> {
    cards
        .iter()
        .map(|card| {
            crate::domain::discard::move_from(
                state,
                *card,
                crate::domain::CardZone::Hand(player.clone()),
            )
        })
        .collect()
}

fn is_meteor_step_card(state: &GameState, player: &PlayerId, card: CardInstanceId) -> bool {
    let Some(definition) = state.card_def(card) else {
        return false;
    };
    if definition.element == Element::Fire {
        return true;
    }
    let Some(team) = state
        .players
        .iter()
        .find(|entry| &entry.id == player)
        .map(|entry| &entry.team)
    else {
        return false;
    };
    state
        .star_for_team(team)
        .is_some_and(|star| definition.element == crate::rules::star::element(star))
}

fn is_meteor_active(state: &GameState, player: &PlayerId) -> bool {
    state.statuses.iter().any(|status| {
        status.owner == StatusOwner::Player(player.clone()) && status.kind == "JianghuMeteor"
    })
}

pub(crate) fn dancing_yang_adds_draw(
    state: &GameState,
    player: &PlayerId,
    formation_id: &str,
    used_cards: &[CardInstanceId],
) -> bool {
    if used_cards.len() < 3 || !crate::rules::pouch::has_status(state, player, "JianghuDancingYang")
    {
        return false;
    }
    let registry = official_formation_registry(state.rule_version, &state.enabled_rule_modules);
    registry.effect(formation_id).is_some_and(|effect| {
        matches!(
            &effect.plan,
            EffectPlan::Attack(AttackPlanDef {
                category: AttackCategory::Elemental(Element::Wood | Element::Fire),
                ..
            })
        )
    })
}

fn turn_draw_bonus_event(state: &GameState, player: &PlayerId) -> GameEvent {
    let old_value = state
        .turn_draw_bonus_by_player
        .get(player)
        .copied()
        .unwrap_or(0);
    GameEvent::TurnDrawBonusChanged {
        player: player.clone(),
        old_value,
        delta: 1,
        new_value: old_value + 1,
    }
}

fn state_applied_event(
    state: &GameState,
    player: &PlayerId,
    kind: JianghuStateKind,
    remaining_turns: u32,
) -> GameResult<GameEvent> {
    Ok(GameEvent::JianghuStateApplied {
        state: JianghuState {
            owner: player.clone(),
            kind,
            remaining_turns,
            expires_on_turn: (kind != JianghuStateKind::Poison)
                .then(|| TurnOrderTargets::new(state).nth_future_turn_for_player(player, 1))
                .transpose()?,
            last_resolved_turn: None,
        },
    })
}

fn poison_event(state: &GameState, player: &PlayerId, turns: u32) -> GameEvent {
    let existing = state
        .jianghu_states
        .iter()
        .find(|active| &active.owner == player && active.kind == JianghuStateKind::Poison)
        .map_or(0, |active| active.remaining_turns);
    GameEvent::JianghuStateApplied {
        state: JianghuState {
            owner: player.clone(),
            kind: JianghuStateKind::Poison,
            remaining_turns: existing + turns,
            expires_on_turn: None,
            last_resolved_turn: None,
        },
    }
}

fn hp_loss_to_previous_player(
    state: &GameState,
    player: &PlayerId,
    amount: i32,
    hp: &mut HpChangePlan,
) -> GameResult<GameEvent> {
    let target =
        TurnOrderTargets::new(state).player_target(player, RulePlayerTarget::PreviousPlayer)?;
    hp_loss_for_player(state, &target, amount, hp)
}

fn hp_loss_for_player(
    state: &GameState,
    player: &PlayerId,
    amount: i32,
    hp: &mut HpChangePlan,
) -> GameResult<GameEvent> {
    let team = TurnOrderTargets::new(state).team_of(player)?;
    Ok(GameEvent::HpChanged {
        change: hp.plan(&team, HpChangeRequest::By(-amount))?,
    })
}

/// 陣法直接傷害沿用 Formation Use 的 scoped HP session。
fn formation_effect_hp_loss_for_player(
    state: &GameState,
    effect: &mut crate::domain::hp::FormationHpEffectPlan<'_>,
    performer: &PlayerId,
    player: &PlayerId,
    amount: i32,
) -> GameResult<GameEvent> {
    let team = TurnOrderTargets::new(state).team_of(player)?;
    Ok(GameEvent::HpChanged {
        change: effect.plan(
            &team,
            crate::rules::base::formation_use::formation_hp_request(
                state, performer, &team, -amount,
            ),
        )?,
    })
}

fn cannot_act_or_draw_events(
    state: &GameState,
    player: &PlayerId,
    source: &str,
    turns: usize,
) -> GameResult<Vec<GameEvent>> {
    let expires_on = TurnOrderTargets::new(state).nth_future_turn_for_player(player, turns)?;
    Ok(["CannotAct", "CannotDraw"]
        .into_iter()
        .map(|kind| {
            let status = StatusEffect {
                id: format!(
                    "jianghu-{source}-{}-{}",
                    kind.to_ascii_lowercase(),
                    state.turn_number
                ),
                owner: StatusOwner::Player(player.clone()),
                kind: kind.to_string(),
                value: None,
                duration: StatusDuration::UntilTurnEndNumber {
                    player: player.clone(),
                    turn_number: expires_on,
                },
            };
            GameEvent::StatusAdded {
                status: shorten_enemy_status(state, status),
            }
        })
        .collect())
}

pub(crate) fn profession_catalog_entries() -> Vec<crate::rules::profession::ProfessionCatalogEntry>
{
    vec![
        entry(LONE_WANDERER_ID, "獨行客", "無／一張３級牌", &[], &[]),
        entry(
            SWORDSMAN_ID,
            "劍客",
            "目前為初行客或獨行客；金３水３",
            &[],
            &[],
        ),
        entry(
            SWORD_SAGE_ID,
            "劍尊",
            "目前為劍客；金５水５",
            &[SWORDSMAN_ID],
            &[],
        ),
        entry(
            QI_CULTIVATOR_ID,
            "煉氣者",
            "目前為初行客或獨行客；木３火３",
            &[],
            &[
                "jianghu:heavenly-yang-aura",
                "jianghu:blazing-yang-art",
                "jianghu:pure-yang-force",
            ],
        ),
        entry(
            QI_GRANDMASTER_ID,
            "氣宗",
            "目前為煉氣者；木５火５",
            &[QI_CULTIVATOR_ID],
            &[
                "jianghu:divine-yang-aura",
                DANCING_YANG_ART,
                "jianghu:extreme-yang-force",
            ],
        ),
        entry(
            INK_SEEKER_ID,
            "尋墨客",
            "目前為初行客或獨行客；兩張３級以上同行同級牌",
            &[],
            &["jianghu:azure-cloud-step"],
        ),
        entry(
            BOOK_IMMORTAL_ID,
            "書仙",
            "目前為尋墨客；兩張同行５級牌",
            &[INK_SEEKER_ID],
            &["jianghu:righteous-spirit", "jianghu:meteor-step"],
        ),
        entry(
            POISONER_ID,
            "毒師",
            "目前為初行客或獨行客；兩張不同行１級牌",
            &[],
            &[],
        ),
        entry(
            POISON_SAINT_ID,
            "毒聖",
            "目前為毒師；三張不同行１級牌",
            &[POISONER_ID],
            &["jianghu:poison-mastery"],
        ),
    ]
}

pub(crate) fn effective_ability_summaries(abilities: Vec<&'static str>) -> Vec<&'static str> {
    abilities
        .into_iter()
        .filter_map(|ability| match ability {
            "jianghu:heavenly-yang-aura" => {
                Some("天陽罡：亮出木／火行牌，一輪內受到木、火行傷害減半")
            }
            "jianghu:blazing-yang-art" => {
                Some("烈陽訣：一張木或火行手牌本回合等級＋２（最高５級），該牌限用於基礎規則陣法")
            }
            "jianghu:pure-yang-force" => Some("純陽勁：五流歸一及其複製效果點數＋１５"),
            "jianghu:divine-yang-aura" => Some("神陽罡：天陽罡不需亮牌且常駐"),
            DANCING_YANG_ART => Some("舞陽訣：木／火牌三張以上攻擊時抽牌＋１"),
            "jianghu:extreme-yang-force" => {
                Some("極陽勁：五流歸一先破上家護盾，其他玩家無法行動１回合")
            }
            "jianghu:azure-cloud-step" => {
                Some("青雲步：捨棄一張木或水，抽兩張，選一張放回牌堆頂，其餘捨棄")
            }
            "jianghu:righteous-spirit" => {
                Some("浩然正氣：敵方陣法的二回合以上持續效果縮短為一回合")
            }
            "confluence:meteor-water" => {
                Some("流星點水：點水扇改為上家上回合施展三張以上陣法即觸發")
            }
            "jianghu:meteor-step" => Some("流星步：棄火行牌或星行牌，本回合觸發流星效果"),
            "jianghu:poison-mastery" => Some("毒絕：自己造成的中毒每回合扣１５點生命"),
            _ => None,
        })
        .collect()
}

pub(crate) fn fan_specs() -> Vec<BaseFormationSpec> {
    formation_specs()
        .into_iter()
        .filter_map(|mut s| {
            s.formation.rule_text = match s.formation.id.as_str() {
                WATER_DOTTING_FAN => {
                    "１級牌，特殊攻擊５點。上家上回合施展四張以上陣法時，上家無法行動及抽牌１回合"
                }
                WIND_RIDING_FAN => "３級牌，特殊攻擊１０點。本回合發動過青雲步時，回合抽牌＋１",
                FAN_BEYOND_HEAVEN => {
                    "５級牌，特殊攻擊０點。上家下回合行動結束、抽牌前扣除２０點生命"
                }
                _ => return None,
            }
            .to_string();
            Some(s)
        })
        .collect()
}

pub(crate) fn profession_formation_summaries(
    version: crate::domain::RuleVersion,
    enabled_modules: &[crate::domain::RuleModuleId],
    id: &ProfessionId,
) -> Vec<(String, String)> {
    let specs = if version == crate::domain::RuleVersion::Test {
        if !matches!(id.as_str(), INK_SEEKER_ID | BOOK_IMMORTAL_ID) {
            return vec![];
        }
        fan_specs()
    } else {
        formation_specs()
    };
    specs
        .into_iter()
        .filter(|spec| can_use_profession_formation(enabled_modules, Some(id), &spec.formation.id))
        .map(|spec| (spec.formation.name, spec.formation.rule_text))
        .collect()
}

pub(crate) fn playable_profession_changes(
    state: &GameState,
    player: &PlayerId,
    cards: &[CardInstanceId],
) -> GameResult<Vec<ProfessionChangeCandidate>> {
    if !state.has_rule_module(JIANGHU_MODULE_ID) {
        return Ok(Vec::new());
    }
    let facts = submitted_card_facts(state, player, cards)?;
    Ok(profession_catalog_entries()
        .into_iter()
        .filter(|profession| profession_change_matches(state, player, &profession.id, &facts))
        .map(|profession| ProfessionChangeCandidate {
            profession_id: profession.id,
            profession_name: profession.name.to_string(),
            cards: cards.to_vec(),
            detail: crate::rules::PlayerFacingActionDetail::pending_composition(),
        })
        .collect())
}

pub(crate) fn validate_profession_change(
    state: &GameState,
    player: &PlayerId,
    target: &ProfessionId,
    cards: &[CardInstanceId],
) -> GameResult<()> {
    let facts = submitted_card_facts(state, player, cards)?;
    if profession_change_matches(state, player, target, &facts) {
        Ok(())
    } else {
        Err(GameError::Validation(
            ValidationError::ProfessionChangePatternMismatch {
                profession: target.clone(),
            },
        ))
    }
}

pub(crate) fn first_tier_prerequisites(target: &ProfessionId) -> &[&'static str] {
    match target.as_str() {
        SWORDSMAN_ID | QI_CULTIVATOR_ID | INK_SEEKER_ID | POISONER_ID => {
            &[crate::rules::hero::FIRST_WANDERER_ID, LONE_WANDERER_ID]
        }
        _ => &[],
    }
}

pub(super) fn profession_change_matches(
    state: &GameState,
    player: &PlayerId,
    target: &ProfessionId,
    facts: &[SubmittedCardFacts],
) -> bool {
    let current = state.profession_for(player);
    let first_or_lone = current
        .is_some_and(|profession| first_tier_prerequisites(target).contains(&profession.as_str()));
    match target.as_str() {
        LONE_WANDERER_ID => facts.len() == 1 && facts[0].level == 3,
        SWORDSMAN_ID => {
            first_or_lone && dual_element_minimums(facts, Element::Metal, 3, Element::Water, 3)
        }
        SWORD_SAGE_ID => {
            current.is_some_and(|profession| profession.as_str() == SWORDSMAN_ID)
                && dual_element_minimums(facts, Element::Metal, 5, Element::Water, 5)
        }
        QI_CULTIVATOR_ID => {
            first_or_lone && dual_element_minimums(facts, Element::Wood, 3, Element::Fire, 3)
        }
        QI_GRANDMASTER_ID => {
            current.is_some_and(|profession| profession.as_str() == QI_CULTIVATOR_ID)
                && dual_element_minimums(facts, Element::Wood, 5, Element::Fire, 5)
        }
        INK_SEEKER_ID => {
            first_or_lone
                && (state.rule_version != crate::domain::RuleVersion::Test
                    || current.is_some_and(|p| p.as_str() == super::hero::FIRST_WANDERER_ID))
                && facts.len() == 2
                && facts[0] == facts[1]
                && facts[0].level >= 3
        }
        BOOK_IMMORTAL_ID => {
            current.is_some_and(|profession| profession.as_str() == INK_SEEKER_ID)
                && facts.len() == 2
                && facts[0] == facts[1]
                && facts[0].level == 5
        }
        POISONER_ID => {
            first_or_lone
                && facts.len() == 2
                && facts.iter().all(|card| card.level == 1)
                && facts[0].element != facts[1].element
        }
        POISON_SAINT_ID => {
            current.is_some_and(|profession| profession.as_str() == POISONER_ID)
                && facts.len() == 3
                && facts.iter().all(|card| card.level == 1)
                && facts
                    .iter()
                    .map(|card| card.element)
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    == 3
        }
        _ => false,
    }
}

fn dual_element_minimums(
    facts: &[SubmittedCardFacts],
    first: Element,
    first_minimum: u32,
    second: Element,
    second_minimum: u32,
) -> bool {
    !facts.is_empty()
        && facts
            .iter()
            .all(|card| matches!(card.element, element if element == first || element == second))
        && facts
            .iter()
            .filter(|card| card.element == first)
            .map(|card| card.level)
            .sum::<u32>()
            >= first_minimum
        && facts
            .iter()
            .filter(|card| card.element == second)
            .map(|card| card.level)
            .sum::<u32>()
            >= second_minimum
}

fn submitted_card_facts(
    state: &GameState,
    player: &PlayerId,
    cards: &[CardInstanceId],
) -> GameResult<Vec<SubmittedCardFacts>> {
    let hand = state
        .hand(player)
        .ok_or_else(|| GameError::Validation(ValidationError::UnknownPlayer(player.clone())))?;
    let mut seen = std::collections::HashSet::new();
    cards
        .iter()
        .map(|card| {
            if !seen.insert(*card) {
                return Err(GameError::Validation(
                    ValidationError::DuplicateSubmittedCard(*card),
                ));
            }
            if !hand.contains(card) {
                return Err(GameError::Validation(ValidationError::CardNotInHand(*card)));
            }
            state.card_def(*card).ok_or(GameError::Validation(
                ValidationError::MissingCardInstanceDefinition(*card),
            ))?;
            let facts = state
                .effective_card_facts(player, *card)
                .expect("known Card has facts");
            Ok(SubmittedCardFacts {
                element: facts.element,
                level: facts.level,
            })
        })
        .collect()
}

fn entry(
    id: &'static str,
    name: &'static str,
    rule_text: &'static str,
    parents: &[&'static str],
    ability_ids: &[&'static str],
) -> crate::rules::profession::ProfessionCatalogEntry {
    crate::rules::profession::ProfessionCatalogEntry {
        id: ProfessionId::new(id),
        module_id: JIANGHU_MODULE_ID,
        name,
        rule_text,
        parents: parents
            .iter()
            .map(|parent| ProfessionId::new(*parent))
            .collect(),
        ability_ids: ability_ids.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_every_published_profession_and_formation() {
        let professions = profession_catalog_entries()
            .into_iter()
            .map(|entry| entry.id.as_str().to_string())
            .collect::<Vec<_>>();
        assert_eq!(
            professions,
            [
                LONE_WANDERER_ID,
                SWORDSMAN_ID,
                SWORD_SAGE_ID,
                QI_CULTIVATOR_ID,
                QI_GRANDMASTER_ID,
                INK_SEEKER_ID,
                BOOK_IMMORTAL_ID,
                POISONER_ID,
                POISON_SAINT_ID,
            ]
        );

        let formations = formation_specs()
            .into_iter()
            .map(|spec| spec.formation.id)
            .collect::<Vec<_>>();
        assert_eq!(
            formations,
            [
                THOUSAND_BLADES_SWORD_ART,
                SNOW_TREADING_SWORD_ART,
                FLOWING_SHADOW_SWORD,
                THOUSAND_BLADES_FLYING_FEATHER,
                SNOW_TREADING_REFLECTED_MOON,
                FLOWING_SHADOW_CLOUD_BREAKING,
                WATER_DOTTING_FAN,
                WIND_RIDING_FAN,
                FAN_BEYOND_HEAVEN,
                POISON_DART,
                POISON_SMOKE,
                THOUSAND_POISON_HAND,
                LINGERING_FROST_HAND,
                KING_YAMA_DECREE,
            ]
        );
    }
}
