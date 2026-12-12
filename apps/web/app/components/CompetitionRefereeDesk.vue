<template>
  <section v-if="desk || error || pending" class="panel referee-desk" aria-labelledby="referee-title">
    <header class="line">
      <h2 id="referee-title">裁判席</h2>
      <button type="button" class="ghost-button" :disabled="locked" @click="refresh">更新裁判席</button>
    </header>
    <p v-if="notice" role="status">{{ notice }}</p>
    <p v-if="error" role="alert">{{ error }}</p>
    <button v-if="pending && !sending" type="button" class="secondary-button" :disabled="busy" @click="send">
      以同一命令重試
    </button>

    <template v-if="desk">
      <div v-if="organizerId === sessionUserId" class="block">
        <p v-if="!desk.refereeIds.length">由你擔任裁判。指定其他裁判後，你仍可管理賽事。</p>
        <template v-else>
          <p>由指定裁判執法。撤銷最後一位後，由你接任。</p>
          <div v-for="id in desk.refereeIds" :key="id" class="line">
            <span>{{ id }}</span>
            <button type="button" class="ghost-button" :disabled="locked" @click="assign(id, true)">撤銷指定</button>
          </div>
        </template>
        <form class="line" @submit.prevent="assign(target, false)">
          <label>裁判使用者 ID
            <input v-model.trim="target" class="text-input" required autocomplete="off" :disabled="locked">
          </label>
          <button type="submit" class="secondary-button"
            :disabled="locked || !target || target === organizerId || desk.refereeIds.includes(target)">指定裁判</button>
        </form>
      </div>

      <template v-if="canReferee">
        <p v-if="!desk.matches.length">目前沒有可執法的交手。自己參賽的交手須由其他裁判執法。</p>
        <template v-else>
          <label>執法交手
            <select v-model="matchId" class="text-input" :disabled="locked" @change="chooseMatch">
              <option value="">選擇交手</option>
              <option v-for="item in desk.matches" :key="item.matchId" :value="item.matchId">
                {{ item.matchId }} · {{ item.teams.join(' 對 ') }} · 第 {{ item.gameNumber }} 局
              </option>
            </select>
          </label>
          <template v-if="match && sample">
            <p role="status">{{ phase }}</p>
            <div class="clocks">
              <div v-for="team in sample.clock.teams" :key="team.team" class="team">
                <strong>{{ team.team }}</strong>
                <span>主時間 {{ formatCompetitionClockTime(team.mainTimeRemainingMs) }}</span>
                <span>{{ team.byoyomiActive ? '讀秒剩餘' : '讀秒額度' }} {{ formatCompetitionClockTime(team.byoyomiTimeRemainingMs) }}</span>
              </div>
            </div>
            <label>裁判理由
              <input v-model.trim="reason" class="text-input" :disabled="locked" required autocomplete="off">
            </label>
            <div class="line">
              <button v-if="!sample.clock.paused" type="button" class="primary-button"
                :disabled="!canPause" @click="rule('pause')">暫停時計</button>
              <button v-else type="button" class="primary-button" :disabled="!canResume" @click="rule('resume')">恢復時計</button>
            </div>
            <fieldset v-if="sample.clock.paused && match.pauseConfirmed" class="block" :disabled="locked">
              <legend>判棄權</legend>
              <label>棄權隊伍
                <select v-model="loserId" class="text-input" @change="confirmed = false">
                  <option value="">選擇棄權隊伍</option>
                  <option v-for="id in match.teams" :key="id" :value="id">{{ id }}</option>
                </select>
              </label>
              <label v-if="loserId" class="confirm">
                <input v-model="confirmed" type="checkbox">
                確認判 {{ loserId }} 棄權，由 {{ match.teams.find(id => id !== loserId) }} 勝出並結算交手
              </label>
              <button type="button" class="secondary-button" :disabled="!canForfeit" @click="rule('forfeit')">確認判棄權</button>
            </fieldset>
          </template>
        </template>
      </template>

      <details v-if="desk.history.length">
        <summary>近期裁判紀錄</summary>
        <ol>
          <li v-for="entry in desk.history" :key="entry.sequence">
            <strong>{{ labels[entry.operation] }}</strong> · {{ entry.matchId }} · {{ entry.actorUserId }}
            <span v-if="entry.result"> · {{ entry.result.loserId }} 棄權，{{ entry.result.winnerId }} 勝出</span>
            <div>{{ new Date(entry.trustedTimeMs).toLocaleString('zh-TW') }} · {{ entry.reason }}</div>
          </li>
        </ol>
      </details>
    </template>
  </section>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import {
  isCompetitionForfeitValue, isCompetitionRefereeDesk,
  type CompetitionRefereeDesk, type CompetitionRoomMatchClockReadValue,
} from '../../shared/competition-room'
import { formatCompetitionClockTime, parseCompetitionClockResponse } from '../lib/competition-clock'
import { apiErrorStatus } from '../lib/competition-registration'
import { presentApiError } from '../lib/api-error-presentation'

const props = defineProps<{ competitionId: string; sessionUserId: string; organizerId: string; busy: boolean }>()
const emit = defineEmits<{ changed: []; clockChanged: [] }>()
const labels = { clockPause: '暫停時計', clockResume: '恢復時計', forfeitMatch: '判棄權' }
const desk = shallowRef<CompetitionRefereeDesk | null>(null)
const sample = shallowRef<CompetitionRoomMatchClockReadValue | null>(null)
const target = ref('')
const matchId = ref('')
const loserId = ref('')
const reason = ref('')
const confirmed = ref(false)
const loading = ref(false)
const sending = ref(false)
const error = ref('')
const notice = ref('')
const base = computed(() => `/api/competitions/${encodeURIComponent(props.competitionId)}`)
const canReferee = computed(() => desk.value && (desk.value.refereeIds.length
  ? desk.value.refereeIds.includes(props.sessionUserId) : props.sessionUserId === props.organizerId))
const match = computed(() => desk.value?.matches.find(item => item.matchId === matchId.value))
const phase = computed(() => {
  const clock = sample.value?.clock
  if (clock?.awaitingAuthority) return '等候伺服器確認，暫時無法操作。'
  if (clock?.paused) return match.value?.pauseConfirmed ? '已暫停，遊戲房已確認。' : '等候遊戲房確認暫停，請更新裁判席。'
  return clock?.running ? '計時中，顯示最近一次伺服器取樣。' : '目前沒有正在扣時的時計。'
})
type Ruling = 'pause' | 'resume' | 'forfeit'
type Intent = { commandId: string } & (
  | { action: 'assign' | 'revoke'; targetUserId: string; expectedRevision: number }
  | { action: Ruling; matchId: string; expectedMatchRevision: number; reason: string; loserId: string }
)
const pending = shallowRef<Intent | null>(null)
const locked = computed(() => props.busy || loading.value || sending.value || Boolean(pending.value))
const canRule = computed(() => !locked.value && canReferee.value && match.value && sample.value
  && !sample.value.clock.awaitingAuthority && reason.value.length > 0)
const canPause = computed(() => canRule.value && Boolean(sample.value?.clock.running))
const canResume = computed(() => canRule.value && Boolean(sample.value?.clock.paused) && match.value?.pauseConfirmed)
const canForfeit = computed(() => canResume.value && confirmed.value && match.value?.teams.includes(loserId.value))
const controller = new AbortController()
const signal = controller.signal
let timer: ReturnType<typeof setTimeout> | undefined
let sequence = 0

function resetDraft() {
  reason.value = ''
  loserId.value = ''
  confirmed.value = false
}

function stopSampling() {
  clearTimeout(timer)
  sequence++
}

async function refresh() {
  stopSampling()
  loading.value = true
  sample.value = null
  error.value = ''
  try {
    const { desk: data } = await $fetch<{ desk: unknown }>(base.value + '/referees', { signal, retry: 0 })
    if (signal.aborted) return
    if (data !== null && (!isCompetitionRefereeDesk(data) || data.competitionId !== props.competitionId
      || data.organizerId !== props.organizerId
      || (data.organizerId !== props.sessionUserId && !data.refereeIds.includes(props.sessionUserId)))) throw new Error()
    const previous = match.value
    const updateReviews = desk.value !== null && desk.value.matches.some(item =>
      data?.matches.find(next => next.matchId === item.matchId)?.pauseConfirmed !== item.pauseConfirmed)
    desk.value = data
    if (updateReviews) emit('clockChanged')
    if (!match.value || previous?.gameId !== match.value.gameId || previous.matchRevision !== match.value.matchRevision) {
      matchId.value = data?.matches.length === 1 ? data.matches[0]!.matchId : ''
      resetDraft()
    }
    await readClock()
  } catch {
    desk.value = null
    error.value = '無法取得裁判權限，請更新裁判席。'
  } finally {
    loading.value = false
  }
}

async function chooseMatch() {
  resetDraft()
  error.value = ''
  notice.value = ''
  sample.value = null
  await readClock()
}

async function readClock() {
  stopSampling()
  const selected = match.value
  const token = sequence
  if (!selected || signal.aborted || !canReferee.value) return
  try {
    const raw: unknown = await $fetch(`${base.value}/matches/${encodeURIComponent(selected.matchId)}/clock`, { signal, retry: 0 })
    if (token !== sequence) return
    const next = parseCompetitionClockResponse(raw, { ...selected, competitionId: props.competitionId, sessionUserId: props.sessionUserId })
    if (!next.game || next.clock.teams.some((team, i) => selected.teams[i] !== team.team)
      || (next.clock.paused && next.matchRevision !== selected.matchRevision)) throw new Error()
    sample.value = next
    if (next.clock.running && !next.clock.awaitingAuthority) {
      timer = setTimeout(() => { void readClock() }, 2000)
    }
  } catch {
    if (token !== sequence) return
    sample.value = null
    error.value = '無法確認目前交手或時計，請更新裁判席。'
  }
}

function assign(id: string, revoke: boolean) {
  if (locked.value || !desk.value || props.sessionUserId !== props.organizerId || !id || id === props.organizerId) return
  pending.value = { commandId: crypto.randomUUID(), targetUserId: id, expectedRevision: desk.value.revision,
    action: revoke ? 'revoke' : 'assign' }
  void send()
}

function rule(action: Ruling) {
  if (!sample.value || !match.value || !(action === 'pause' ? canPause.value
    : action === 'resume' ? canResume.value : canForfeit.value)) return
  pending.value = { action, commandId: crypto.randomUUID(), matchId: match.value.matchId,
    expectedMatchRevision: sample.value.matchRevision, loserId: loserId.value, reason: reason.value }
  void send()
}

async function send() {
  const command = pending.value
  if (!command || sending.value || props.busy) return
  stopSampling()
  sending.value = true
  error.value = ''
  notice.value = ''
  const { action, commandId } = command
  try {
    if ('targetUserId' in command) {
      const { targetUserId, expectedRevision } = command
      const revoke = action === 'revoke'
      const ack = await $fetch<{ competitionId: string; targetUserId: string; active: boolean; revision: number }>(
        base.value + '/referees' + (revoke ? '/' + encodeURIComponent(targetUserId) : ''), {
          method: revoke ? 'DELETE' : 'POST', retry: 0, signal,
          body: { commandId, expectedRevision, ...(revoke ? {} : { targetUserId }) },
        })
      if (ack.competitionId !== props.competitionId || ack.targetUserId !== targetUserId
        || ack.revision !== expectedRevision + 1 || ack.active !== !revoke) throw new Error()
      target.value = ''
    } else {
      const { matchId, expectedMatchRevision, loserId, reason } = command
      const ack = await $fetch<Record<string, unknown>>(
        `${base.value}/matches/${encodeURIComponent(matchId)}/${action === 'forfeit' ? 'forfeit' : 'clock-control'}`, {
          method: 'POST', retry: 0, signal,
          body: { commandId, expectedMatchRevision, reason, ...(action === 'forfeit' ? { loserId } : { action }) },
        })
      if (ack.competitionId !== props.competitionId || ack.matchId !== matchId || ack.commandId !== commandId
        || ack.matchRevision !== expectedMatchRevision + 1 || (action === 'forfeit'
          ? !isCompetitionForfeitValue(ack) || ack.result.loserId !== loserId : ack.action !== action)) throw new Error()
      resetDraft()
      notice.value = action === 'forfeit' ? '已判棄權，賽程已更新。' : '時計命令已受理。'
    }
    if (signal.aborted) return
    pending.value = null
    if (action === 'pause' || action === 'resume') await refresh()
    else emit('changed')
  } catch (cause) {
    if (signal.aborted) return
    const status = apiErrorStatus(cause)
    if (status && [400, 401, 403, 404, 409, 422].includes(status)) {
      pending.value = null
      resetDraft()
      await refresh()
      error.value = presentApiError(cause, '操作遭拒，請重新核對權限與交手狀態。')
    } else {
      error.value = '尚未確認操作結果，請以同一命令重試。'
    }
  } finally {
    sending.value = false
  }
}

onMounted(refresh)
onBeforeUnmount(() => {
  stopSampling()
  controller.abort()
})
</script>

<style scoped>
.referee-desk, .block, label, .team { display: grid; gap: .75rem; min-width: 0; overflow-wrap: anywhere; }
.referee-desk > *, .referee-desk p { margin: 0; }
.line, .confirm { display: flex; gap: .75rem; flex-wrap: wrap; align-items: center; justify-content: space-between; }
form.line { align-items: end; }
.line label { flex: 1 1 15rem; }
.confirm { justify-content: start; }
.text-input { width: 100%; min-width: 0; min-height: 44px; padding: .625rem; border-radius: 12px;
  border: 1px solid var(--ui-glass-stroke); color: var(--app-text); background: var(--app-input); }
.clocks { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .75rem; }
.team, fieldset { padding: .875rem; border: 1px solid var(--ui-glass-stroke); border-radius: 16px; }
.team { font-variant-numeric: tabular-nums; align-content: start; gap: .25rem; }
summary { cursor: pointer; }
li { margin-block: .625rem; }
[role=alert] { color: var(--app-danger); }
</style>
