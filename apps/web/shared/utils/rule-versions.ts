import type { RuleModuleSpec } from '../../app/types/fewfc'

export const RULE_VERSIONS = ['5.17', '5.16', '測試'] as const
export type RuleVersion = typeof RULE_VERSIONS[number]

export function isRuleVersion(value: unknown): value is RuleVersion {
  return RULE_VERSIONS.some(version => value === version)
}

const excluded: Record<RuleVersion, readonly string[]> = {
  '5.16': ['totem-formation', 'super-dual-schools'],
  '5.17': ['echo', 'tribulation', 'super-dual-schools'],
  '測試': ['echo', 'tribulation', 'jianghu'],
}

export function isModuleAvailable(id: string, version: RuleVersion): boolean {
  return !excluded[version].includes(id)
}

export function modulesForVersion(catalog: readonly RuleModuleSpec[], version: RuleVersion): RuleModuleSpec[] {
  return catalog.filter(module => isModuleAvailable(module.id, version))
}
