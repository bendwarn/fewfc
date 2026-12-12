import type { RuleModuleSpec } from '../../app/types/fewfc'
import { presentationForRuleModule } from './rule-modules'

export function ruleModuleLabel(id: string): string {
  return presentationForRuleModule(id).label
}

export function presentRoomRuleDifferences(
  catalog: readonly RuleModuleSpec[],
  enabledRuleModules: readonly string[],
): string {
  const enabled = new Set(enabledRuleModules)
  const disabled = new Set<string>()
  for (const { id } of catalog) {
    if (!enabled.has(id)) disabled.add(ruleModuleLabel(id))
  }
  return disabled.size ? `停用：${[...disabled].join('、')}` : ''
}
