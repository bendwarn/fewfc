use crate::domain::{
    CONFLUENCE_GENERATION_MODULE_ID, CardInstanceId, DARK_GLIMMER_MODULE_ID, GameState,
    HERO_SCHOOLS_MODULE_ID, JIANGHU_MODULE_ID, PlayerId, ProfessionId, RuleModuleId,
};
use std::collections::HashSet;

pub(crate) mod activated;
pub(crate) use activated::{activate, offers};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProfessionCatalogEntry {
    pub(crate) id: ProfessionId,
    pub(crate) module_id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) rule_text: &'static str,
    pub(crate) parents: Vec<ProfessionId>,
    pub(crate) ability_ids: Vec<&'static str>,
}

pub(crate) fn catalog(enabled_modules: &[RuleModuleId]) -> Vec<ProfessionCatalogEntry> {
    catalog_for_version(enabled_modules, crate::domain::RuleVersion::default())
}

pub(crate) fn catalog_for_version(
    enabled_modules: &[RuleModuleId],
    version: crate::domain::RuleVersion,
) -> Vec<ProfessionCatalogEntry> {
    let mut entries = Vec::new();
    if enabled_modules
        .iter()
        .any(|m| m.as_str() == crate::domain::SUPER_DUAL_SCHOOLS_MODULE_ID)
    {
        entries.extend(super::dual::catalog());
    }
    if enabled_modules
        .iter()
        .any(|module| module.as_str() == HERO_SCHOOLS_MODULE_ID)
    {
        entries.extend(crate::rules::hero::profession_catalog_entries());
    }
    if enabled_modules
        .iter()
        .any(|module| module.as_str() == JIANGHU_MODULE_ID)
    {
        entries.extend(crate::rules::jianghu::profession_catalog_entries());
    }
    if enabled_modules
        .iter()
        .any(|module| module.as_str() == CONFLUENCE_GENERATION_MODULE_ID)
    {
        entries.extend(crate::rules::confluence::professions_for(version));
    }
    if enabled_modules
        .iter()
        .any(|module| module.as_str() == DARK_GLIMMER_MODULE_ID)
    {
        entries.extend(crate::rules::dark::profession_catalog_entries());
    }
    entries
}

pub(crate) fn ability_ids_in_effect(state: &GameState, player: &PlayerId) -> Vec<&'static str> {
    if crate::rules::pouch::profession_is_suppressed(state, player) {
        return Vec::new();
    }
    state
        .profession_for(player)
        .map(|profession| {
            effective_ability_ids_in_catalog(
                &catalog_for_version(&state.enabled_rule_modules, state.rule_version),
                profession,
            )
        })
        .unwrap_or_default()
}

pub(crate) fn is_profession_granted_formation(formation_id: &str) -> bool {
    (formation_id != "void-reversion" && crate::rules::hero::is_profession_formation(formation_id))
        || crate::rules::jianghu::is_profession_formation(formation_id)
        || crate::rules::confluence::is_profession_formation(formation_id)
        || super::dual::owner(formation_id).is_some()
        || crate::rules::dark::is_profession_formation(formation_id)
}

pub(crate) fn playable_profession_changes(
    state: &crate::domain::GameState,
    player: &crate::domain::PlayerId,
    cards: &[crate::domain::CardInstanceId],
) -> crate::domain::GameResult<Vec<crate::rules::ProfessionChangeCandidate>> {
    if !ordinary_profession_change_is_permitted(state, player, cards) {
        return Ok(Vec::new());
    }
    let mut candidates = crate::rules::hero::playable_profession_changes(state, player, cards)?;
    candidates.extend(crate::rules::jianghu::playable_profession_changes(
        state, player, cards,
    )?);
    candidates.extend(crate::rules::confluence::playable_profession_changes(
        state, player, cards,
    )?);
    candidates.extend(crate::rules::dark::playable_profession_changes(
        state, player, cards,
    )?);
    candidates.extend(super::dual::changes(state, player, cards)?);
    Ok(candidates)
}

pub(crate) fn validate_profession_change(
    state: &crate::domain::GameState,
    player: &crate::domain::PlayerId,
    target: &ProfessionId,
    cards: &[crate::domain::CardInstanceId],
) -> crate::domain::GameResult<()> {
    if !ordinary_profession_change_is_permitted(state, player, cards) {
        return Err(crate::domain::GameError::Validation(
            crate::domain::ValidationError::ProfessionChangePatternMismatch {
                profession: target.clone(),
            },
        ));
    }
    if crate::rules::hero::profession(target).is_some()
        && !state.has_rule_module(HERO_SCHOOLS_MODULE_ID)
    {
        return Err(crate::domain::GameError::Validation(
            crate::domain::ValidationError::HeroSchoolsDisabled,
        ));
    }
    let definition = catalog_for_version(&state.enabled_rule_modules, state.rule_version)
        .into_iter()
        .find(|e| &e.id == target)
        .ok_or_else(|| {
            crate::domain::GameError::Validation(crate::domain::ValidationError::UnknownProfession(
                target.clone(),
            ))
        })?;
    match definition.module_id {
        crate::domain::SUPER_DUAL_SCHOOLS_MODULE_ID => {
            super::dual::validate_change(state, player, target, cards)
        }
        HERO_SCHOOLS_MODULE_ID => {
            crate::rules::hero::validate_profession_change(state, player, target, cards)
        }
        JIANGHU_MODULE_ID => {
            crate::rules::jianghu::validate_profession_change(state, player, target, cards)
        }
        CONFLUENCE_GENERATION_MODULE_ID => {
            crate::rules::confluence::validate_profession_change(state, player, target, cards)
        }
        DARK_GLIMMER_MODULE_ID => {
            crate::rules::dark::validate_profession_change(state, player, target, cards)
        }
        _ => Err(crate::domain::GameError::Validation(
            crate::domain::ValidationError::UnknownProfession(target.clone()),
        )),
    }
}

fn ordinary_profession_change_is_permitted(
    state: &GameState,
    player: &PlayerId,
    cards: &[CardInstanceId],
) -> bool {
    if state.prepared_profession_abilities.iter().any(|prepared| {
        &prepared.player == player
            && prepared.prepared_on_turn == state.turn_number
            && cards.contains(&prepared.card)
    }) {
        return false;
    }
    if crate::rules::pouch::profession_is_suppressed(state, player) {
        return true;
    }
    !state.profession_for(player).is_some_and(|profession| {
        inherits_from(
            &state.enabled_rule_modules,
            profession,
            &ProfessionId::new(crate::rules::dark::DARK_WALKER_ID),
        )
    })
}

pub(crate) fn effective_ability_ids(
    enabled_modules: &[RuleModuleId],
    id: &ProfessionId,
) -> Vec<&'static str> {
    effective_ability_ids_in_catalog(&catalog(enabled_modules), id)
}

pub(crate) fn progression_count(catalog: &[ProfessionCatalogEntry], id: &ProfessionId) -> usize {
    catalog
        .iter()
        .filter(|entry| {
            entry.parents.contains(id)
                || crate::rules::jianghu::first_tier_prerequisites(&entry.id).contains(&id.as_str())
                || (matches!(
                    entry.id.as_str(),
                    crate::rules::hero::IMMORTAL_ID | crate::rules::hero::SAINT_ID
                ) && crate::rules::hero::is_second_tier(id))
        })
        .count()
}

pub(crate) fn effective_ability_summaries(
    catalog: &[ProfessionCatalogEntry],
    enabled_modules: &[RuleModuleId],
    id: &ProfessionId,
) -> Vec<&'static str> {
    let mut summaries = crate::rules::hero::effective_ability_summaries(enabled_modules, id);
    summaries.extend(crate::rules::jianghu::effective_ability_summaries(
        effective_ability_ids_in_catalog(catalog, id),
    ));
    summaries.extend(crate::rules::confluence::effective_ability_summaries(
        enabled_modules,
        id,
    ));
    summaries.extend(crate::rules::dark::effective_ability_summaries(
        enabled_modules,
        id,
    ));
    summaries.extend(super::dual::summary(id));
    summaries
}

pub(crate) fn profession_formation_summaries(
    version: crate::domain::RuleVersion,
    enabled_modules: &[RuleModuleId],
    id: &ProfessionId,
) -> Vec<(String, String)> {
    profession_formations(version, enabled_modules, id)
        .into_iter()
        .map(|formation| (formation.name, formation.rule_text))
        .collect()
}

pub(crate) fn profession_formations(
    version: crate::domain::RuleVersion,
    enabled_modules: &[RuleModuleId],
    id: &ProfessionId,
) -> Vec<super::FormationDef> {
    let mut formations = crate::rules::hero::profession_formations(enabled_modules, id);
    formations.extend(crate::rules::jianghu::profession_formations(
        version,
        enabled_modules,
        id,
    ));
    formations.extend(crate::rules::confluence::profession_formations(
        enabled_modules,
        id,
    ));
    formations.extend(crate::rules::dark::profession_formations(
        enabled_modules,
        id,
    ));
    formations.extend(
        super::dual::formation_specs()
            .into_iter()
            .filter(|f| super::dual::owner(&f.formation.id) == Some(id.as_str()))
            .map(|f| f.formation),
    );
    formations
}

pub(crate) fn inherits_from(
    enabled_modules: &[RuleModuleId],
    profession: &ProfessionId,
    ancestor: &ProfessionId,
) -> bool {
    if profession == ancestor {
        return true;
    }
    let catalog = catalog(enabled_modules);
    let mut visited = HashSet::new();
    inherits_from_catalog(&catalog, profession, ancestor, &mut visited)
}

pub(crate) fn is_legendary(id: &ProfessionId) -> bool {
    crate::rules::hero::is_legendary(id)
        || matches!(
            id.as_str(),
            crate::rules::jianghu::SWORD_SAGE_ID
                | crate::rules::jianghu::QI_GRANDMASTER_ID
                | crate::rules::jianghu::BOOK_IMMORTAL_ID
                | crate::rules::jianghu::POISON_SAINT_ID
                | crate::rules::confluence::HEAVENLY_RESONATOR_ID
                | crate::rules::confluence::DAO_SAINT_ID
                | crate::rules::confluence::VOID_DESTROYER_ID
                | crate::rules::dark::SHADOW_BERSERKER_ID
        )
}

pub(crate) fn effective_ability_ids_in_catalog(
    catalog: &[ProfessionCatalogEntry],
    id: &ProfessionId,
) -> Vec<&'static str> {
    fn collect(
        catalog: &[ProfessionCatalogEntry],
        id: &ProfessionId,
        visiting: &mut HashSet<ProfessionId>,
        seen: &mut HashSet<&'static str>,
        abilities: &mut Vec<&'static str>,
    ) {
        if !visiting.insert(id.clone()) {
            return;
        }
        let Some(definition) = catalog.iter().find(|profession| &profession.id == id) else {
            visiting.remove(id);
            return;
        };
        for parent in &definition.parents {
            collect(catalog, parent, visiting, seen, abilities);
        }
        for ability in &definition.ability_ids {
            if seen.insert(*ability) {
                abilities.push(*ability);
            }
        }
        visiting.remove(id);
    }

    let mut visiting = HashSet::new();
    let mut seen = HashSet::new();
    let mut abilities = Vec::new();
    collect(catalog, id, &mut visiting, &mut seen, &mut abilities);
    abilities
}

fn inherits_from_catalog(
    catalog: &[ProfessionCatalogEntry],
    profession: &ProfessionId,
    ancestor: &ProfessionId,
    visited: &mut HashSet<ProfessionId>,
) -> bool {
    if !visited.insert(profession.clone()) {
        return false;
    }
    catalog
        .iter()
        .find(|definition| &definition.id == profession)
        .is_some_and(|definition| {
            definition.parents.iter().any(|parent| {
                parent == ancestor || inherits_from_catalog(catalog, parent, ancestor, visited)
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::RuleModuleId;

    #[test]
    fn profession_catalog_covers_all_granted_formations_for_hand_evaluation() {
        use crate::domain::RuleVersion;
        use crate::rules::{OfficialRules, official_formation_registry};
        for version in [RuleVersion::V5_16, RuleVersion::V5_17, RuleVersion::Test] {
            let modules = OfficialRules::new()
                .resolve_version_modules(version, None)
                .unwrap();
            let registered = catalog_for_version(&modules, version)
                .iter()
                .flat_map(|entry| profession_formations(version, &modules, &entry.id))
                .map(|formation| formation.id)
                .collect::<HashSet<_>>();
            for formation in official_formation_registry(version, &modules).formations() {
                if is_profession_granted_formation(&formation.id) {
                    assert!(
                        registered.contains(&formation.id),
                        "{version:?} 職業留牌評分缺少 {}",
                        formation.id
                    );
                }
            }
        }
    }

    #[test]
    fn disabled_modules_contribute_no_professions() {
        assert!(catalog(&[]).is_empty());
        assert_eq!(
            catalog(&[RuleModuleId::new(HERO_SCHOOLS_MODULE_ID)]).len(),
            18
        );
    }

    #[test]
    fn multi_parent_abilities_are_stable_and_deduplicated() {
        let catalog = vec![
            entry("left", &[], &["shared", "left"]),
            entry("right", &[], &["shared", "right"]),
            entry("child", &["left", "right"], &["child"]),
        ];

        assert_eq!(
            effective_ability_ids_in_catalog(&catalog, &ProfessionId::new("child")),
            vec!["shared", "left", "right", "child"]
        );
    }

    #[test]
    fn hero_inheritance_uses_the_composed_catalog() {
        let modules = [RuleModuleId::new(HERO_SCHOOLS_MODULE_ID)];
        assert!(inherits_from(
            &modules,
            &ProfessionId::new(crate::rules::hero::HERO_ID),
            &ProfessionId::new(crate::rules::hero::WARRIOR_ID),
        ));
        assert!(!inherits_from(
            &[],
            &ProfessionId::new(crate::rules::hero::HERO_ID),
            &ProfessionId::new(crate::rules::hero::WARRIOR_ID),
        ));
    }

    fn entry(
        id: &'static str,
        parents: &[&'static str],
        abilities: &[&'static str],
    ) -> ProfessionCatalogEntry {
        ProfessionCatalogEntry {
            id: ProfessionId::new(id),
            module_id: "test",
            name: id,
            rule_text: "",
            parents: parents
                .iter()
                .map(|parent| ProfessionId::new(*parent))
                .collect(),
            ability_ids: abilities.to_vec(),
        }
    }
}
