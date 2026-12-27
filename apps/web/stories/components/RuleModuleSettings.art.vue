<script setup lang="ts">
import type { RulesCatalog } from '../../app/types/fewfc'
import catalog from '../fixtures/rules-catalog.json'
import RuleModuleSettings from '../../app/components/RuleModuleSettings.vue'
import { allRuleModulesEnabled, ruleModuleCatalog } from '../fixtures/rule-modules'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'
import { fn } from '@vitest/spy'

defineArt(RuleModuleSettings)

type Props = InstanceType<typeof RuleModuleSettings>['$props']

const base = {
  catalog: ruleModuleCatalog,
  enabledRuleModules: allRuleModulesEnabled,
  isOwner: true,
  'onUpdate:enabledRuleModules': fn(),
} satisfies Props
const readOnlyForNonOwnerProps = { ...base, enabledRuleModules: ['star', 'five-directions-legend', 'hero-schools', 'spirit'], isOwner: false } satisfies Props
const superDualSchoolsProps = {
  ...base,
  catalog: (catalog as RulesCatalog).ruleModules,
  ruleVersion: '測試',
  enabledRuleModules: ['star', 'five-directions-legend', 'hero-schools', 'super-dual-schools', 'confluence-generation'],
  'onUpdate:ruleVersion': fn(),
} satisfies Props

const checkOwnerChangesDependencies = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  const spirit = canvas.getByRole('checkbox', { name: '精靈' })
  expect(spirit).toBeChecked()
  await userEvent.click(spirit)
  expect(base['onUpdate:enabledRuleModules'].mock.calls.at(-1)).toEqual([[
    'discard-retrieval', 'personal-deck', 'five-directions-legend', 'star', 'hero-schools',
  ]])
})

const checkReadOnlyForNonOwner = definePlay(async ({ canvasElement, expect }) => {
  const spirit = within(canvasElement).getByRole('checkbox', { name: '精靈' })
  expect(spirit).toBeChecked()
  expect(spirit.matches(':disabled')).toBe(true)
})

const checkSuperDualSchools = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvas.queryByRole('checkbox', { name: '江湖' })).toBe(null)
  expect(canvas.getByRole('checkbox', { name: '匯流世代' })).toBeChecked()
  const dual = canvas.getByRole('checkbox', { name: '超級雙學派' })
  expect(dual).toBeChecked()
  await userEvent.click(dual)
  const enabled = superDualSchoolsProps['onUpdate:enabledRuleModules'].mock.calls.at(-1)?.[0]
  expect(enabled).toContain('confluence-generation')
  expect(enabled).toContain('hero-schools')
  expect(enabled).not.toContain('super-dual-schools')
  await userEvent.click(canvas.getByText('選擇規則版本'))
  expect(canvas.getByRole('radio', { name: '測試' })).toBeChecked()
  await userEvent.click(canvas.getByRole('radio', { name: '5.17' }))
  expect(superDualSchoolsProps['onUpdate:ruleVersion'].mock.calls.at(-1)).toEqual(['5.17'])
})
</script>

<art title="規則模組" category="遊戲設定">
  <variant name="owner-changes-dependencies" default :play="checkOwnerChangesDependencies">
    <RuleModuleSettings v-bind="base" />
  </variant>
  <variant name="read-only-for-non-owner" :play="checkReadOnlyForNonOwner">
    <RuleModuleSettings v-bind="readOnlyForNonOwnerProps" />
  </variant>
  <variant name="super-dual-schools" :play="checkSuperDualSchools">
    <RuleModuleSettings v-bind="superDualSchoolsProps" />
  </variant>
</art>
