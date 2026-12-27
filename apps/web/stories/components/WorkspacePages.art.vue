<script setup lang="ts">
import { deleteReplay } from '../fixtures/pages'
import WorkspacePreview from './WorkspacePreview.vue'
import { navigation } from '../mocks/runtime'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'

const checkReplayFinished = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  await userEvent.click(await canvas.findByRole('button', { name: '最後一步' }))
  const result = await canvas.findByRole('region', { name: '對局結算' })
  expect(within(result).getByRole('heading', { name: '我方 勝利' })).toBeVisible()
})

const checkNotFound = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByRole('heading', { name: '此處沒有找到頁面' })).toBeVisible()
  await userEvent.click(canvas.getByRole('button', { name: '返回首頁' }))
  await waitFor(() => expect(navigation.mock.calls.at(-1)).toEqual(['/']))
})

const checkLoginError = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  await userEvent.type(canvas.getByRole('textbox', { name: 'Email' }), 'story@example.test')
  await userEvent.type(canvas.getByLabelText('密碼', { exact: true }), 'story-password')
  await userEvent.click(canvas.getByRole('button', { name: '登入' }))
  await waitFor(() => expect(canvas.getByRole('alert')).toBeVisible())
  expect(canvas.getByRole('button', { name: '登入' }).matches(':disabled')).toBe(false)
})

const checkDeleteReplay = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  await waitFor(() => expect(canvas.getByText('青木試陣')).toBeVisible())
  const trigger = canvas.getAllByRole('button', { name: '刪除' })[0]!
  await userEvent.click(trigger)
  const dialog = within(document.body).getByRole('dialog', { name: '刪除此重播？' })
  await waitFor(() => expect(document.activeElement).toBe(within(dialog).getByRole('button', { name: '取消' })))
  await userEvent.keyboard('{Escape}')
  await waitFor(() => expect(document.activeElement).toBe(trigger))
  await userEvent.click(trigger)
  await userEvent.click(within(document.body).getByRole('button', { name: '刪除重播' }))
  await waitFor(() => expect(deleteReplay.mock.calls.at(-1)).toEqual(['replay-0']))
  await waitFor(() => expect(canvas.getAllByRole('button', { name: '觀看' }).length).toBe(1))
})

const checkDeckImport = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const trigger = await canvas.findByRole('button', { name: '匯入牌組' })
  await userEvent.click(trigger)
  const dialog = within(document.body).getByRole('dialog', { name: '匯入牌組' })
  const input = within(dialog).getByRole('textbox', { name: '牌組張數' })
  await waitFor(() => expect(document.activeElement).toBe(input))
  await userEvent.type(input, 'abc')
  await userEvent.click(within(dialog).getByRole('button', { name: '套用' }))
  expect(within(dialog).getByRole('alert')).toBeVisible()
  await userEvent.keyboard('{Escape}')
  await waitFor(() => expect(document.activeElement).toBe(trigger))
})
</script>

<art title="完整功能頁" category="頁面" tags="conclusion">
  <variant name="login" default>
    <WorkspacePreview page="login" />
  </variant>
  <variant name="login-dark">
    <WorkspacePreview page="login" dark />
  </variant>
  <variant name="deck">
    <WorkspacePreview page="deck" />
  </variant>
  <variant name="deck-dark">
    <WorkspacePreview page="deck" dark />
  </variant>
  <variant name="deck-error">
    <WorkspacePreview page="deck" dark scenario="error" />
  </variant>
  <variant name="account">
    <WorkspacePreview page="account" />
  </variant>
  <variant name="account-dark">
    <WorkspacePreview page="account" dark />
  </variant>
  <variant name="replays">
    <WorkspacePreview page="replays" />
  </variant>
  <variant name="replays-dark">
    <WorkspacePreview page="replays" dark />
  </variant>
  <variant name="replays-empty">
    <WorkspacePreview page="replays" dark scenario="empty" />
  </variant>
  <variant name="replays-error">
    <WorkspacePreview page="replays" scenario="error" />
  </variant>
  <variant name="replay">
    <WorkspacePreview page="replay" />
  </variant>
  <variant name="replay-dark">
    <WorkspacePreview page="replay" dark />
  </variant>
  <variant name="replay-finished" :play="checkReplayFinished">
    <WorkspacePreview page="replay" dark scenario="finished" />
  </variant>
  <variant name="competition">
    <WorkspacePreview page="competition" />
  </variant>
  <variant name="competition-dark">
    <WorkspacePreview page="competition" dark />
  </variant>
  <variant name="competition-details">
    <WorkspacePreview page="detail" />
  </variant>
  <variant name="competition-details-dark">
    <WorkspacePreview page="detail" dark />
  </variant>
  <variant name="privacy">
    <WorkspacePreview page="privacy" />
  </variant>
  <variant name="privacy-dark">
    <WorkspacePreview page="privacy" dark />
  </variant>
  <variant name="not-found" :play="checkNotFound">
    <WorkspacePreview page="missing" />
  </variant>
  <variant name="login-error" :play="checkLoginError">
    <WorkspacePreview page="login" dark />
  </variant>
  <variant name="delete-replay" :play="checkDeleteReplay">
    <WorkspacePreview page="replays" />
  </variant>
  <variant name="deck-import" :play="checkDeckImport">
    <WorkspacePreview page="deck" />
  </variant>
</art>
