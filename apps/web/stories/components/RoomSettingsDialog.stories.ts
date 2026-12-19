import { expect, fn, userEvent, within } from 'storybook/test'
import preview from '../../.storybook/preview'
import RoomSettingsDialog from '~/components/RoomSettingsDialog.vue'

const meta = preview.meta({
  title: '房間/建立房間設定',
  component: RoomSettingsDialog,
  tags: ['autodocs'],
  args: {
    ruleVersion: '5.17',
    name: '週末友誼賽',
    mode: 'duel',
    access: 'private',
    busy: false,
  },
})

export const PrivateDuel = meta.story()
export const PublicTeamRoom = meta.story({ args: { mode: 'team', access: 'public' } })
export const TimedTeamRoom = meta.story({ args: { mode: 'team', access: 'public', operationTimeLimitSeconds: 60 } })
export const SelectTestVersion = meta.story({
  args: { 'onUpdate:ruleVersion': fn() },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement.ownerDocument.body)
    await userEvent.click(await canvas.findByText(/規則版本 5.17/))
    await userEvent.click(canvas.getByRole('radio', { name: '測試' }))
    await expect(args['onUpdate:ruleVersion']).toHaveBeenCalledWith('測試')
  },
})
export const Submitting = meta.story({ args: { busy: true } })
