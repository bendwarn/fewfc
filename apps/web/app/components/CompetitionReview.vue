<template>
  <section v-if="error || desk?.choices.length || desk?.history.length || desk?.announcements.length"
    class="panel review" aria-labelledby="review-title">
    <header class="row">
      <h2 id="review-title">{{ desk?.completed ? '賽後更正' : '交手複核' }}</h2>
      <button type="button" class="ghost-button" :disabled="busy || !!retry" @click="load">更新複核狀態</button>
    </header>
    <p v-if="error" role="alert">{{ error }}</p>
    <button v-if="retry" class="secondary-button" type="button" :disabled="busy" @click="send(retry)">
      以同一命令重試
    </button>
    <template v-if="desk">
      <form v-for="item in desk.announcements" :key="item.stageId + item.roundNumber" @submit.prevent="announce(item)">
        <strong>{{ item.stageId }} 第 {{ item.roundNumber }} 輪需重新公告</strong>
        <p>舊房已撤銷。請另選開賽時間，預留至少五分鐘讓所有新房就緒。</p>
        <div class="row">
          <label>新開賽時間<input v-model="start" required type="datetime-local" class="text-input"></label>
          <button type="submit" class="secondary-button" :disabled="locked || !start">重新公告</button>
        </div>
      </form>
      <form v-if="desk.choices.length" @submit.prevent="preview">
        <fieldset :disabled="locked">
          <label>選擇交手
            <select v-model="target" class="text-input" required>
              <option value="">請選擇</option>
              <option v-for="item in desk.choices" :key="item.matchId" :value="item.matchId">
                {{ item.stageId }} · {{ item.matchId }} · {{ item.teams.join(' 對 ') }}
              </option>
            </select>
          </label>
          <template v-if="choice">
            <template v-if="choice.result">
              <p>原判定　{{ resultLabel(choice.result) }}</p>
              <div class="row">
                <label>更正為
                  <select v-model="kind" class="text-input">
                    <option value="win">獲勝</option><option value="draw">平手</option><option value="forfeit">對手棄權</option>
                  </select>
                </label>
                <label v-if="kind !== 'draw'">勝方
                  <select v-model="winner" class="text-input" required>
                    <option v-for="team in choice.teams" :key="team" :value="team">{{ team }}</option>
                  </select>
                </label>
                <template v-if="kind !== 'forfeit'">
                  <label>{{ kind === 'win' ? '勝方' : choice.teams[0] }} 勝局
                    <input v-model.number="first" class="text-input" type="number" min="0" max="65535" required>
                  </label>
                  <label>{{ kind === 'win' ? '敗方' : choice.teams[1] }} 勝局
                    <input v-model.number="second" class="text-input" type="number" min="0" max="65535" required>
                  </label>
                </template>
              </div>
            </template>
            <p v-else>第 {{ choice.gameNumber }} 局重賽，保留原先後手並重置時計。原局會保留。</p>
            <label>裁判理由（賽後公開）<input v-model.trim="reason" class="text-input" maxlength="512" required></label>
            <button type="submit" class="secondary-button" :disabled="!reason">預覽影響</button>
          </template>
        </fieldset>
      </form>
      <article v-if="proposal" aria-live="polite">
        <strong>確認{{ actionLabel(proposal) }}</strong>
        <p v-if="proposal.needsDecision">已有交手開打或資格未定，原賽程將保留。請先在裁判席暫停受影響交手。</p>
        <p v-else-if="proposal.impacts.length">確認後會撤銷受影響的待開局房間，須由主辦重新公告。</p>
        <p v-else-if="proposal.completed">僅更正賽果與名次，不重開賽程。</p>
        <ReviewImpacts :impacts="proposal.impacts" />
        <button type="button" class="primary-button" :disabled="locked" @click="submit">
          {{ proposal.needsDecision ? '登記待處置' : '確認執行' }}
        </button>
      </article>
      <article v-for="entry in desk.history" :key="entry.commandId">
        <strong>{{ status[entry.status] }} · {{ entry.matchId }}</strong>
        <p>{{ resultLabel(entry.previous) }} → {{ actionLabel(entry) }}</p>
        <p v-if="entry.game">原房 {{ entry.game.gameId }} → {{ entry.replacementGameId }}</p>
        <p>{{ entry.actorUserId }} · {{ new Date(entry.trustedTimeMs).toLocaleString('zh-TW') }} · {{ entry.reason }}</p>
        <ReviewImpacts :impacts="entry.impacts" />
        <template v-if="entry.status === 'needsDecision'">
          <p>未撤銷原賽程。請先在裁判席暫停已開打的交手，再處置或安排同局重賽。</p>
          <button v-if="desk.choices.some(item => item.matchId === entry.matchId)" type="button" class="secondary-button"
            :disabled="locked" @click="send({ path, body: { retain: entry.commandId } })">維持原賽程並結案</button>
        </template>
      </article>
    </template>
  </section>
</template>

<script setup lang="ts">
import { computed, defineComponent, h, onMounted, ref, shallowRef, watch } from 'vue'
import type { PropType } from 'vue'
import type { MatchResult } from '../../shared/competition'
import type { ReviewDesk, ReviewImpact, ReviewInput, ReviewPreview, ReviewResult } from '../../shared/competition-review'
import { presentApiError } from '../lib/api-error-presentation'

const props = defineProps<{ competitionId: string }>()
const emit = defineEmits<{ changed: [] }>()
const root = '/api/competitions/' + encodeURIComponent(props.competitionId)
const path = root + '/reviews'
const desk = shallowRef<ReviewDesk>()
const proposal = shallowRef<ReviewPreview>()
const busy = ref(false)
const error = ref('')
const start = ref('')
const target = ref('')
const choice = computed(() => desk.value?.choices.find(item => item.matchId === target.value))
const reason = ref('')
const winner = ref('')
const kind = ref<ReviewResult['type']>('win')
const first = ref(1)
const second = ref(0)
type Mutation = { path: string; body: Record<string, unknown> }
const retry = shallowRef<Mutation>()
const locked = computed(() => busy.value || !!retry.value)
const status = { applied: '已執行', pending: '正在確認舊房狀態', needsDecision: '待處置', retained: '已維持原賽程' }
const ReviewImpacts = defineComponent({
  props: { impacts: { type: Array as PropType<ReviewImpact[]>, required: true } },
  setup: props => () => props.impacts.map(({ before, after }) => h('details', { open: true }, [
    h('summary', before.stageId + ' · 資格與配對'),
    ...[before, after].map((stage, index) => stage ? h('div', [
      h('b', index ? '更正後' : '原賽程'),
      ...(stage.sources ?? []).map(slot => h('p', slot.sourceStageId + ' ' +
        (slot.source.type === 'uniqueStandingRank' ? '第 ' + slot.source.rank + ' 名' : '冠軍') +
        ' → 種子 ' + slot.destinationSeed + ' · ' + (slot.teamId ?? '空缺'))),
      h('p', stage.seeds.map(team => '種子 ' + team.seed + '　' + team.teamId).join('、')),
      ...stage.pairs.map(pair => h('p', pair.matchId + ' · ' + pair.teams.join(' 對 ') + (pair.started ? '（已開打）' : ''))),
    ]) : h('p', '保留原配對，待裁判處置')),
  ])),
})

function resultLabel(result: MatchResult | null) {
  if (!result) return '原局'
  if (result.type === 'win') return result.winnerId + ' 勝 ' + result.winnerGames + ' 比 ' + result.loserGames
  if (result.type === 'draw') return '平手 ' + result.firstGames + ' 比 ' + result.secondGames
  if (result.type === 'forfeit') return result.loserId + ' 棄權'
  return { doubleLoss: '雙敗', bye: '輪空', noShow: '未到場' }[result.type]
}
function actionLabel(item: ReviewPreview) {
  return item.action.type === 'rematch' ? '第 ' + item.game?.gameNumber + ' 局重賽' : resultLabel(item.action.replacement)
}

watch(choice, value => {
  winner.value = value?.teams[0] ?? ''
  reason.value = ''
  kind.value = 'win'
  first.value = value?.result?.type === 'win' ? value.result.winnerGames : 1
  second.value = value?.result?.type === 'win' ? value.result.loserGames : 0
})
watch([target, reason, kind, winner, first, second], () => { proposal.value = undefined })

async function load() {
  busy.value = true
  proposal.value = undefined
  error.value = ''
  try {
    const data = await $fetch<ReviewDesk>(path, { method: 'GET', retry: 0 })
    desk.value = data?.competitionId === props.competitionId ? data : undefined
  } catch {
    error.value = '無法更新複核狀態，請重試。'
  } finally { busy.value = false }
}
onMounted(load)
defineExpose({ refresh: () => { if (!locked.value) void load() } })

function makeInput(): ReviewInput {
  const item = choice.value!
  const winnerId = winner.value
  const loserId = item.teams.find(team => team !== winnerId)!
  const replacement: ReviewResult = kind.value === 'win'
    ? { type: 'win', winnerId, loserId, winnerGames: first.value, loserGames: second.value }
    : kind.value === 'draw' ? { type: 'draw', firstGames: first.value, secondGames: second.value }
      : { type: 'forfeit', winnerId, loserId }
  return { stageId: item.stageId, matchId: item.matchId, reason: reason.value,
    action: item.result ? { type: 'correct', replacement } : { type: 'rematch' } }
}
async function preview() {
  if (locked.value || !choice.value || !reason.value) return
  busy.value = true
  error.value = ''
  proposal.value = undefined
  try {
    proposal.value = await $fetch<ReviewPreview>(path, { method: 'POST', body: { preview: makeInput() } })
  } catch (cause) { error.value = presentApiError(cause, '無法預覽，請確認交手與比分。') }
  finally { busy.value = false }
}
function submit() {
  if (!proposal.value || !choice.value) return
  return send({ path, body: { apply: { ...makeInput(), commandId: crypto.randomUUID(), previewId: proposal.value.previewId } } })
}
function announce(item: ReviewDesk['announcements'][number]) {
  const roundStartMs = Date.parse(start.value)
  if (!Number.isSafeInteger(roundStartMs) || roundStartMs === item.oldStartMs || roundStartMs < Date.now() + 300_000) {
    error.value = '請選擇與原公告不同、至少五分鐘後的新開賽時間。'
    return
  }
  return send({
    path: root + '/stages/' + encodeURIComponent(item.stageId) + '/rounds/' + item.roundNumber + '/publication',
    body: { commandId: crypto.randomUUID(), expectedRevision: desk.value!.revision, roundStartMs, refereeAssignments: [] },
  })
}
async function send(intent: Mutation) {
  if (busy.value || (retry.value && retry.value !== intent)) return
  busy.value = true
  error.value = ''
  try {
    await $fetch(intent.path, { method: 'POST', body: intent.body })
    retry.value = undefined
    target.value = ''
    await load()
    emit('changed')
  } catch (cause) {
    const code = (cause as { statusCode?: number }).statusCode
    retry.value = code && code >= 400 && code < 500 ? undefined : intent
    proposal.value = undefined
    error.value = retry.value ? '尚未確認執行結果。' : presentApiError(cause, '操作遭拒，請更新複核狀態。')
  } finally { busy.value = false }
}
</script>

<style scoped>
.review, fieldset, form, label, article { display: grid; gap: .75rem; min-width: 0; overflow-wrap: anywhere; }
fieldset { border: 0; padding: 0; margin: 0; }
.row { display: flex; flex-wrap: wrap; align-items: end; gap: .75rem; justify-content: space-between; }
.row label { flex: 1 1 8rem; }
.text-input { min-width: 0; max-width: 100%; width: 100%; }
article { border-top: 1px solid var(--line); padding-top: .8rem; }
.review :deep(p) { margin: .2rem 0; }
</style>
