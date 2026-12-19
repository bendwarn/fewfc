//! 超級雙學派。轉職條件只看目前職業，能力則同時繼承兩個學派。
use super::{
    AttackCategory, BaseFormationSpec, EffectDef, EffectPlan, FormationCategory, FormationDef,
    FormationEffect, FormationPattern, PlayerFacingActionDetail, PointFormula,
    ProfessionChangeCandidate, SpellPlanDef, SubmittedCardFacts, hero,
    profession::ProfessionCatalogEntry,
};
use crate::domain::{
    CardInstanceId, Element, GameError, GameEvent, GameResult, GameState, PlayerId, ProfessionId,
    SUPER_DUAL_SCHOOLS_MODULE_ID, StatusDuration, StatusEffect, StatusOwner, TeamId,
    ValidationError, targeting::TurnOrderTargets,
};

pub(crate) const BATTLE_MAGE: &str = "dual:battle-mage";
pub(crate) const WAR_SEEKER: &str = "dual:war-seeker";
pub(crate) const SHADOW_SEEKER: &str = "dual:shadow-seeker";
pub(crate) const ILLUSION_WALKER: &str = "dual:illusion-walker";
pub(crate) const MAGE_MESMER: &str = "dual:mage-mesmer";
pub(crate) const BACKLIGHT: &str = "dual:backlight";
pub(crate) const HALBERD: &str = "dual:divine-halberd";
pub(crate) const SPECIAL_HALBERD: &str = "dual:divine-halberd-special";
pub(crate) const SKYFALL: &str = "dual:skyfall";
pub(crate) const BIND: &str = "dual:shadow-bind";
pub(crate) const SWORD: &str = "dual:phantom-sword";
const VORTEX: &str = "dual:vortex";
pub(crate) const PROTECTION: &str = "PhantomSword";
pub(crate) const DRAW_PENALTY: &str = "SkyfallDrawPenalty";
pub(crate) const BACKLIGHT_STATUS: &str = "Backlight";

struct School {
    id: &'static str,
    name: &'static str,
    requirement: &'static str,
    routes: [(&'static str, Element); 2],
    ability: &'static str,
    summary: &'static str,
    formations: &'static [&'static str],
}

const SCHOOLS: &[School] = &[
    School {
        id: BATTLE_MAGE,
        name: "戰法師",
        requirement: "戰士以火行６，或法師以金行６轉職",
        routes: [
            (hero::WARRIOR_ID, Element::Fire),
            (hero::MAGE_ID, Element::Metal),
        ],
        ability: BACKLIGHT,
        summary: "逆光：生命值６０點以下可發動，本回合神戟光點數＋１５",
        formations: &[HALBERD, SPECIAL_HALBERD],
    },
    School {
        id: WAR_SEEKER,
        name: "戰道者",
        requirement: "尋道者以金行６，或戰士以木行６轉職",
        routes: [
            (hero::SEEKER_ID, Element::Metal),
            (hero::WARRIOR_ID, Element::Wood),
        ],
        ability: "dual:no-thought",
        summary: "無想：一張木行牌可組成防禦",
        formations: &[SKYFALL],
    },
    School {
        id: SHADOW_SEEKER,
        name: "影道者",
        requirement: "風行者以木行６，或尋道者以土行６轉職",
        routes: [
            (hero::WINDWALKER_ID, Element::Wood),
            (hero::SEEKER_ID, Element::Earth),
        ],
        ability: "dual:reverse-generation",
        summary: "逆生：生陣點數減半，無條件進位，上家扣除等量生命",
        formations: &[BIND],
    },
    School {
        id: ILLUSION_WALKER,
        name: "幻行者",
        requirement: "幻術師以土行６，或風行者以水行６轉職",
        routes: [
            (hero::MESMER_ID, Element::Earth),
            (hero::WINDWALKER_ID, Element::Water),
        ],
        ability: "dual:illusion-walk",
        summary: "幻行術：兩張以下術式無視反制效果",
        formations: &[SWORD],
    },
    School {
        id: MAGE_MESMER,
        name: "法幻士",
        requirement: "法師以水行６，或幻術師以火行６轉職",
        routes: [
            (hero::MAGE_ID, Element::Water),
            (hero::MESMER_ID, Element::Fire),
        ],
        ability: "dual:illusion-research",
        summary: "幻術法研：幻術組成的五行擊術點數改為１２點",
        formations: &[VORTEX],
    },
];

pub(crate) fn catalog() -> Vec<ProfessionCatalogEntry> {
    SCHOOLS
        .iter()
        .map(|s| ProfessionCatalogEntry {
            id: ProfessionId::new(s.id),
            module_id: SUPER_DUAL_SCHOOLS_MODULE_ID,
            name: s.name,
            rule_text: s.requirement,
            parents: s
                .routes
                .iter()
                .map(|(id, _)| ProfessionId::new(*id))
                .collect(),
            ability_ids: vec![s.ability],
        })
        .collect()
}

pub(crate) fn summary(id: &ProfessionId) -> Option<&'static str> {
    SCHOOLS
        .iter()
        .find(|s| s.id == id.as_str())
        .map(|s| s.summary)
}

pub(crate) fn owner(formation: &str) -> Option<&'static str> {
    SCHOOLS
        .iter()
        .find(|s| s.formations.contains(&formation))
        .map(|s| s.id)
}

pub(crate) const PROMOTION_LEVEL: u32 = 6;

pub(crate) fn promotion_elements(parent: &str) -> impl Iterator<Item = Element> + '_ {
    SCHOOLS
        .iter()
        .flat_map(|s| s.routes)
        .filter_map(move |(id, element)| (id == parent).then_some(element))
}

fn matches(school: &School, current: Option<&ProfessionId>, facts: &[SubmittedCardFacts]) -> bool {
    school.routes.iter().any(|(id, element)| {
        current.is_some_and(|p| p.as_str() == *id)
            && facts.iter().all(|c| c.element == *element)
            && facts.iter().map(|c| c.level).sum::<u32>() >= PROMOTION_LEVEL
    })
}

pub(crate) fn changes(
    state: &GameState,
    player: &PlayerId,
    cards: &[CardInstanceId],
) -> GameResult<Vec<ProfessionChangeCandidate>> {
    if !state.has_rule_module(SUPER_DUAL_SCHOOLS_MODULE_ID) {
        return Ok(vec![]);
    }
    let facts = hero::submitted_card_facts(state, player, cards)?;
    Ok(SCHOOLS
        .iter()
        .filter(|s| matches(s, state.profession_for(player), &facts))
        .map(|s| ProfessionChangeCandidate {
            profession_id: ProfessionId::new(s.id),
            profession_name: s.name.to_string(),
            cards: cards.to_vec(),
            detail: PlayerFacingActionDetail::pending_composition(),
        })
        .collect())
}

pub(crate) fn validate_change(
    state: &GameState,
    player: &PlayerId,
    target: &ProfessionId,
    cards: &[CardInstanceId],
) -> GameResult<()> {
    if changes(state, player, cards)?
        .iter()
        .any(|c| &c.profession_id == target)
    {
        Ok(())
    } else {
        Err(GameError::Validation(
            ValidationError::ProfessionChangePatternMismatch {
                profession: target.clone(),
            },
        ))
    }
}

pub(crate) fn formation_specs() -> Vec<BaseFormationSpec> {
    use super::jianghu::attack;
    use AttackCategory::{Physical, Special};
    let custom = |pattern: &str| FormationPattern::Custom(pattern.to_string());
    vec![
        attack(
            HALBERD,
            "神戟光（物理）",
            "四張同級牌，物理攻擊６０點，可改為特殊攻擊",
            Physical,
            custom("four-same-level"),
            PointFormula::Fixed(60),
        ),
        attack(
            SPECIAL_HALBERD,
            "神戟光（特殊）",
            "四張同級牌，特殊攻擊６０點",
            Special,
            custom("four-same-level"),
            PointFormula::Fixed(60),
        ),
        attack(
            SKYFALL,
            "天崩擊",
            "四張不同級牌，物理攻擊６０點，無視反制，本回合抽牌－１",
            Physical,
            custom("four-distinct-levels"),
            PointFormula::Fixed(60),
        ),
        BaseFormationSpec {
            formation: FormationDef {
                id: BIND.into(),
                name: "暗影縛".into(),
                rule_text:
                    "三張連續相剋牌，等級總和１０以上，下家扣除１５點生命，下回合無法行動及抽牌"
                        .into(),
                category: FormationCategory::Spell,
                pattern: custom(BIND),
                effect_id: BIND.into(),
                point_formula: PointFormula::Fixed(0),
            },
            effect: EffectDef {
                id: BIND.into(),
                plan: EffectPlan::ActiveSpell(SpellPlanDef {
                    resolver_id: BIND.into(),
                    player_facing_effect: FormationEffect::ShadowBind,
                }),
            },
        },
        attack(
            SWORD,
            "幻影劍術",
            "兩張同行同級牌，特殊攻擊２０點。直到自身下回合開始，其他玩家的攻擊傷害與陣法效果對自身生命、行動、抽牌及手牌無效",
            Special,
            custom("identical-pair"),
            PointFormula::Fixed(20),
        ),
        attack(
            VORTEX,
            "空漩彈",
            "１級牌，特殊攻擊１０點",
            Special,
            custom("single-level-one"),
            PointFormula::Fixed(10),
        ),
    ]
}

pub(crate) fn active(state: &GameState, player: &PlayerId, id: &str) -> bool {
    state.has_rule_module(SUPER_DUAL_SCHOOLS_MODULE_ID)
        && state
            .profession_for(player)
            .is_some_and(|p| p.as_str() == id)
        && !super::pouch::profession_is_suppressed(state, player)
}

pub(crate) fn can_backlight(state: &GameState, player: &PlayerId) -> bool {
    TurnOrderTargets::new(state)
        .team_of(player)
        .is_ok_and(|team| state.hp.iter().any(|h| h.team == team && h.hp <= 60))
}

pub(crate) fn status(state: &GameState, player: &PlayerId, kind: &str) -> GameEvent {
    GameEvent::StatusAdded {
        status: StatusEffect {
            id: format!("dual-{kind}-{}", state.turn_number),
            owner: StatusOwner::Player(player.clone()),
            kind: kind.to_owned(),
            value: None,
            duration: if kind == PROTECTION {
                StatusDuration::UntilTurnStart {
                    player: player.clone(),
                }
            } else {
                StatusDuration::UntilTurnEnd {
                    player: player.clone(),
                }
            },
        },
    }
}

// 幻影劍術是已施展的陣法，即使職業被破除，效果仍持續到回合開始。
pub(crate) fn protected(state: &GameState, player: &PlayerId) -> bool {
    state.has_rule_module(SUPER_DUAL_SCHOOLS_MODULE_ID)
        && super::pouch::has_status(state, player, PROTECTION)
}

pub(crate) fn protects_team(state: &GameState, caster: &PlayerId, team: &TeamId) -> bool {
    state
        .players
        .iter()
        .any(|p| &p.team == team && &p.id != caster && protected(state, &p.id))
}

pub(crate) fn spell_immunity(
    state: &GameState,
    player: &PlayerId,
    card_count: Option<usize>,
) -> bool {
    active(state, player, ILLUSION_WALKER) && card_count.is_some_and(|count| count <= 2)
}

/// 預覽與實際結算使用同一個基礎點數，再套用環境及防禦等修正。
pub(crate) fn modified_points(
    state: &GameState,
    player: &PlayerId,
    formation_id: &str,
) -> Option<u32> {
    if matches!(formation_id, HALBERD | SPECIAL_HALBERD)
        && crate::rules::pouch::has_status(state, player, BACKLIGHT_STATUS)
    {
        return Some(75);
    }
    if active(state, player, MAGE_MESMER)
        && formation_id.ends_with("-strike")
        && state.formation_requirements.iter().any(|req| {
            &req.player == player
                && req.applied_on_turn == state.turn_number
                && req
                    .virtual_card
                    .as_ref()
                    .is_some_and(|v| v.source_ability_id == "illusion")
                && req
                    .allowed_formation_scope
                    .iter()
                    .any(|f| f == formation_id)
        })
    {
        return Some(12);
    }
    None
}
