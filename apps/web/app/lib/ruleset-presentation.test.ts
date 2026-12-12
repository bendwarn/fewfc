import { expect, test } from 'bun:test'
import { ruleModules } from '../../stories/fixtures/rules-catalog.json'
import type { RuleModuleSpec } from '../types/fewfc'
import { presentRoomRuleDifferences, ruleModuleLabel } from '../../shared/utils/ruleset-presentation'

const catalog: RuleModuleSpec[] = [
  { id: 'star', category: 'advanced', defaultEnabled: true, dependencies: [] },
  { id: 'spirit', category: 'theme', defaultEnabled: true, dependencies: ['star'] },
  { id: 'pouch', category: 'theme', defaultEnabled: true, dependencies: ['spirit'] },
  { id: 'totem-formation', category: 'theme', defaultEnabled: true, dependencies: ['star'] },
]

test('hides all-enabled room summary and names only disabled Rule Modules', () => {
  expect(presentRoomRuleDifferences(catalog, ['star', 'spirit', 'pouch', 'totem-formation'])).toBe('')
  expect(presentRoomRuleDifferences(catalog, ['star'])).toBe('停用：精靈、錦囊、圖騰法陣')
})

test('module names omit category prefixes already supplied by the group', () => {
  expect(ruleModuleLabel('star')).toBe('星辰圖記')
  expect(ruleModuleLabel('spirit')).toBe('精靈')
  expect(ruleModuleLabel('totem-formation')).toBe('圖騰法陣')
  expect(ruleModuleLabel('future-module')).toBe('其他規則')
})

test('unknown module IDs never expose object properties or duplicate fallback labels', () => {
  for (const id of Object.getOwnPropertyNames(Object.prototype)) {
    expect(ruleModuleLabel(id)).toBe('其他規則')
  }
  const modules = ['future', 'pouch', 'constructor', 'star', 'spirit', 'new', 'pouch']
    .map((id): RuleModuleSpec => ({ id, category: 'theme', defaultEnabled: true, dependencies: [] }))
  expect(presentRoomRuleDifferences(modules, ['future', 'star'])).toBe('停用：錦囊、其他規則、精靈')
})

test('every catalog module has its own Chinese label', () => {
  for (const { id } of ruleModules) {
    const label = ruleModuleLabel(id)
    expect(label, id).toMatch(/\p{Script=Han}/u)
    expect(label, id).not.toBe('其他規則')
  }
})
