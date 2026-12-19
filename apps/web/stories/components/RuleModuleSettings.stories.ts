import type { RulesCatalog } from '~/types/fewfc'
import catalog from '../fixtures/rules-catalog.json'
import preview from '../../.storybook/preview'
import { expect, fn, userEvent, within } from 'storybook/test'
import RuleModuleSettings from '~/components/RuleModuleSettings.vue'
import { allRuleModulesEnabled, ruleModuleCatalog } from '../fixtures/rule-modules'

const meta = preview.meta({
  title: '遊戲設定/規則模組',
  component: RuleModuleSettings,
  args: {
    catalog: ruleModuleCatalog,
    enabledRuleModules: allRuleModulesEnabled,
    isOwner: true,
    'onUpdate:enabledRuleModules': fn(),
  },
})

export const OwnerChangesDependencies = meta.story({
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const spirit = canvas.getByRole('checkbox', { name: '精靈' })
    await expect(spirit).toBeChecked()
    await userEvent.click(spirit)
    await expect(args['onUpdate:enabledRuleModules']).toHaveBeenCalledWith([
      'discard-retrieval', 'personal-deck', 'five-directions-legend', 'star', 'hero-schools',
    ])
  },
})

export const ReadOnlyForNonOwner = meta.story({
  args: { enabledRuleModules: ['star', 'five-directions-legend', 'hero-schools', 'spirit'], isOwner: false },
  play: async ({ canvasElement }) => {
    const spirit = within(canvasElement).getByRole('checkbox', { name: '精靈' })
    await expect(spirit).toBeChecked()
    await expect(spirit).toBeDisabled()
  },
})

export const SuperDualSchools = meta.story({
  args: {
    catalog: (catalog as RulesCatalog).ruleModules,
    ruleVersion: '測試',
    enabledRuleModules: ['star', 'five-directions-legend', 'hero-schools', 'super-dual-schools', 'confluence-generation'],
    'onUpdate:ruleVersion': fn(),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.queryByRole('checkbox', { name: '江湖' })).toBeNull()
    await expect(canvas.getByRole('checkbox', { name: '匯流世代' })).toBeChecked()
    const dual = canvas.getByRole('checkbox', { name: '超級雙學派' })
    await expect(dual).toBeChecked()
    await userEvent.click(dual)
    await expect(args['onUpdate:enabledRuleModules']).toHaveBeenCalledWith(
      expect.arrayContaining(['confluence-generation', 'hero-schools']),
    )
    await expect(args['onUpdate:enabledRuleModules']).not.toHaveBeenCalledWith(
      expect.arrayContaining(['super-dual-schools']),
    )
    await userEvent.click(canvas.getByText('選擇規則版本'))
    await expect(canvas.getByRole('radio', { name: '測試' })).toBeChecked()
    await userEvent.click(canvas.getByRole('radio', { name: '5.17' }))
    await expect(args['onUpdate:ruleVersion']).toHaveBeenCalledWith('5.17')
  },
})
