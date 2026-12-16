import { useColorTheme } from '../../.storybook/mocks/useColorTheme'
import preview from '../../.storybook/preview'
import { onBeforeUnmount } from 'vue'
import { expect, userEvent, waitFor, within } from 'storybook/test'
import PlayerShell from '~/components/PlayerShell.vue'
import AuthLayout from '~/layouts/auth.vue'
import LoginPage from '~/pages/login.vue'
import DeckPage from '~/pages/deck.vue'
import AccountPage from '~/pages/account.vue'
import ReplaysPage from '~/pages/replays/index.vue'
import ReplayPage from '~/pages/replays/[replayId].vue'
import CompetitionPage from '~/pages/competitions/index.vue'
import CompetitionDetail from '~/pages/competitions/[id].vue'
import PrivacyPage from '~/pages/privacy.vue'
import ErrorPage from '~/error.vue'
import { deleteReplay, setupPageFixture, type PageScenario } from '../fixtures/pages'
import { navigation, type EndpointStory } from '@storybook-vue/nuxt'

const screens = { login: LoginPage, deck: DeckPage, account: AccountPage, replays: ReplaysPage, replay: ReplayPage, competition: CompetitionPage, detail: CompetitionDetail, privacy: PrivacyPage, missing: ErrorPage }
const meta = preview.meta({
  title: '頁面/完整功能頁',
  component: PlayerShell,
  args: { displayName: '小明', connectionState: 'connected', notifications: [] },
  parameters: { layout: 'fullscreen' },
})

function screen(name: keyof typeof screens, dark = false, scenario: PageScenario = 'normal') {
  const route = {
    login: '/login', deck: '/deck', account: '/account', privacy: '/privacy', missing: '/missing',
    replays: '/replays', replay: '/replays/replay-0', competition: '/competitions', detail: '/competitions/competition-a',
  }[name]
  return {
    parameters: { nuxt: { route } },
    beforeEach: (story: EndpointStory) => setupPageFixture(story, scenario),
    render: () => ({
      components: { Screen: screens[name], PlayerShell, AuthLayout },
      setup() {
        useColorTheme().setPreference(dark ? 'dark' : 'light')
        onBeforeUnmount(() => { useColorTheme().setPreference('light') })
        return { name }
      },
      template: name === 'login' ? '<AuthLayout><Screen /></AuthLayout>'
        : name === 'privacy' ? '<Screen />'
          : name === 'missing' ? '<Screen :error="{ statusCode: 404 }" />'
            : '<PlayerShell display-name="小明" connection-state="connected" :notifications="[]"><Screen /></PlayerShell>',
    }),
  }
}

export const Login = meta.story(screen('login'))
export const LoginDark = meta.story(screen('login', true))
export const Deck = meta.story(screen('deck'))
export const DeckDark = meta.story(screen('deck', true))
export const DeckError = meta.story(screen('deck', true, 'error'))
export const Account = meta.story(screen('account'))
export const AccountDark = meta.story(screen('account', true))
export const Replays = meta.story(screen('replays'))
export const ReplaysDark = meta.story(screen('replays', true))
export const ReplaysEmpty = meta.story(screen('replays', true, 'empty'))
export const ReplaysError = meta.story(screen('replays', false, 'error'))
export const Replay = meta.story(screen('replay'))
export const ReplayDark = meta.story(screen('replay', true))
export const ReplayFinished = meta.story({
  ...screen('replay', true, 'finished'),
  tags: ['conclusion'],
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(await canvas.findByRole('button', { name: '最後一步' }))
    const result = await canvas.findByRole('region', { name: '對局結算' })
    await expect(within(result).getByRole('heading', { name: '我方 勝利' })).toBeVisible()
  },
})
export const Competition = meta.story(screen('competition'))
export const CompetitionDark = meta.story(screen('competition', true))
export const CompetitionDetails = meta.story(screen('detail'))
export const CompetitionDetailsDark = meta.story(screen('detail', true))
export const Privacy = meta.story(screen('privacy'))
export const PrivacyDark = meta.story(screen('privacy', true))
export const NotFound = meta.story({
  ...screen('missing'),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('heading', { name: '此處沒有找到頁面' })).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: '返回首頁' }))
    await waitFor(() => expect(navigation).toHaveBeenCalledWith('/'))
  },
})
export const LoginError = meta.story({
  ...screen('login', true),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.type(canvas.getByRole('textbox', { name: 'Email' }), 'story@example.test')
    await userEvent.type(canvas.getByLabelText('密碼', { exact: true }), 'story-password')
    await userEvent.click(canvas.getByRole('button', { name: '登入' }))
    await waitFor(() => expect(canvas.getByRole('alert')).toBeVisible())
    await expect(canvas.getByRole('button', { name: '登入' })).toBeEnabled()
  },
})

export const DeleteReplay = meta.story({
  ...screen('replays'),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await waitFor(() => expect(canvas.getByText('青木試陣')).toBeVisible())
    const trigger = canvas.getAllByRole('button', { name: '刪除' })[0]!
    await userEvent.click(trigger)
    const dialog = within(document.body).getByRole('dialog', { name: '刪除此重播？' })
    await waitFor(() => expect(within(dialog).getByRole('button', { name: '取消' })).toHaveFocus())
    await userEvent.keyboard('{Escape}')
    await waitFor(() => expect(trigger).toHaveFocus())
    await userEvent.click(trigger)
    await userEvent.click(within(document.body).getByRole('button', { name: '刪除重播' }))
    await waitFor(() => expect(deleteReplay).toHaveBeenCalledWith('replay-0'))
    await waitFor(() => expect(canvas.getAllByRole('button', { name: '觀看' })).toHaveLength(1))
  },
})

export const DeckImport = meta.story({
  ...screen('deck'),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const trigger = await canvas.findByRole('button', { name: '匯入牌組' })
    await userEvent.click(trigger)
    const dialog = within(document.body).getByRole('dialog', { name: '匯入牌組' })
    const input = within(dialog).getByRole('textbox', { name: '牌組張數' })
    await waitFor(() => expect(input).toHaveFocus())
    await userEvent.type(input, 'abc')
    await userEvent.click(within(dialog).getByRole('button', { name: '套用' }))
    await expect(within(dialog).getByRole('alert')).toBeVisible()
    await userEvent.keyboard('{Escape}')
    await waitFor(() => expect(trigger).toHaveFocus())
  },
})
