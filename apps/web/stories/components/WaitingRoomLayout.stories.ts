import { useColorTheme } from '../../.storybook/mocks/useColorTheme'
import type { Meta, StoryObj } from '@storybook/vue3-vite'
import { onBeforeUnmount, ref } from 'vue'
import { expect, userEvent, within } from 'storybook/test'
import ComputerSeatFill from '~/components/ComputerSeatFill.vue'
import PlayerShell from '~/components/PlayerShell.vue'
import WaitingRoomLayout from '~/components/WaitingRoomLayout.vue'
import RuleModuleSettings from '~/components/RuleModuleSettings.vue'
import { allRuleModulesEnabled, ruleModuleCatalog } from '../fixtures/rule-modules'

const meta = {
  title: '房間/等待室版面',
  component: WaitingRoomLayout,
  parameters: { layout: 'fullscreen' },
} satisfies Meta<typeof WaitingRoomLayout>
export default meta
type Story = StoryObj<typeof meta>

function room(dark: boolean, fourPlayers = false, computerFill = false): Story {
  return {
    render: () => ({
      components: { PlayerShell, WaitingRoomLayout, RuleModuleSettings, ComputerSeatFill },
      setup() {
        useColorTheme().setPreference(dark ? 'dark' : 'light')
        onBeforeUnmount(() => { useColorTheme().setPreference('light') })
        return { ruleModuleCatalog, enabled: ref([...allRuleModulesEnabled]), fourPlayers, computerFill, fill: ref(false) }
      },
      template: `<PlayerShell display-name="小明" connection-state="connected" :notifications="[]">
        <main class="game-page" data-in-game="false" style="display:flex;flex:1;min-height:0">
          <div class="battle-layout" style="position:relative;flex:1;min-height:0">
            <WaitingRoomLayout>
              <template #main>
                <h2>好友切磋</h2><p>等待所有玩家準備完成，即可開始對局。</p>
                <RuleModuleSettings :catalog="ruleModuleCatalog" v-model:enabled-rule-modules="enabled" :is-owner="true" />
              </template>
              <template #side>
                <div class="waiting-members">
                  <span class="joined">小明<small>房主・已連線</small></span>
                  <span class="joined">小華<small>準備完成</small><button type="button">移除</button></span>
                  <template v-if="computerFill">
                    <span v-for="seat in 2" :key="seat" :class="{ joined: fill }">
                      第{{ seat + 2 }}席<small>{{ fill ? '開局時由電腦補位' : '等待加入' }}</small>
                    </span>
                  </template>
                  <template v-else-if="fourPlayers"><span class="joined">旅人<small>尚未準備</small><button type="button">移除</button></span><span>第四席<small>等待加入</small></span></template>
                </div>
                <ComputerSeatFill v-if="computerFill" v-model="fill" :vacancies="2" />
                <div class="result-actions"><button class="ghost-button" type="button">解散</button><button class="primary-button" type="button" :disabled="fourPlayers && !fill">開始遊戲 →</button></div>
              </template>
            </WaitingRoomLayout>
          </div>
        </main>
      </PlayerShell>`,
    }),
  }
}
export const Default = room(false)
export const Dark = room(true)
export const FourPlayers = room(false, true)
export const FourPlayersDark = room(true, true)
export const FourPlayerComputerFill: Story = {
  ...room(false, true, true),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const start = canvas.getByRole('button', { name: '開始遊戲 →' })
    const fill = canvas.getByRole('checkbox', { name: /由電腦補位/ })
    await expect(start).toBeDisabled()
    await userEvent.click(fill)
    await expect(start).toBeEnabled()
    await expect(canvas.getAllByText('開局時由電腦補位')).toHaveLength(2)
  },
}
export const FourPlayerComputerFillDark = room(true, true, true)
