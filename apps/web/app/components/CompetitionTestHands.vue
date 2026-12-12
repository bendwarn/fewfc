<template>
  <section class="panel test-hands-panel" aria-labelledby="test-hands-panel-title">
    <h2 id="test-hands-panel-title">測試賽事控制</h2>
    <p>請使用賽程顯示的交手 ID 設定起手牌。</p>
    <label for="test-hands-panel-match">交手 ID
      <input id="test-hands-panel-match" v-model.trim="matchId" class="text-input" autocomplete="off" :disabled="busy">
    </label>
    <div class="test-hands">
      <h3>設定起手牌</h3>
      <p>只適用共用牌庫，必須在所有玩家準備開局前設定。依回合順序每行輸入一位玩家的牌名與等級，以逗號分隔；先手 4 張，其餘玩家各 5 張。</p>
      <button type="button" class="secondary-button" :disabled="!matchId || busy" @click="readSeats">查詢發牌順序</button>
      <ol v-if="seats.length" aria-label="發牌順序">
        <li v-for="(seat, index) in seats" :key="seat.userId">{{ index === 0 ? '先手' : `第 ${index + 1} 位` }}：{{ seat.userId }}（隊伍 {{ seat.teamId }}）</li>
      </ol>
      <label for="test-starting-hands">各玩家起手牌
        <textarea id="test-starting-hands" v-model="handsText" class="text-input" rows="4" :disabled="busy" />
      </label>
      <p>範例為先手兩張火牌與後手金 3；設定雙方初始生命為 4，可透過反震和金攻擊形成和局。</p>
      <button type="button" class="secondary-button" :disabled="!matchId || !handsText.trim() || busy" @click="saveHands">設定起手牌</button>
    </div>
    <p v-if="notice" role="status">{{ notice }}</p>
    <p v-if="error" role="alert">{{ error }}</p>
  </section>
</template>

<script setup lang="ts">
import { ref, watch } from 'vue'

const props = defineProps<{ competitionId: string; sessionUserId: string }>()
const matchId = ref('')
const seats = ref<Array<{ userId: string; teamId: string }>>([])
const handsText = ref('火 4, 火 4, 金 1, 木 1\n金 3, 金 1, 木 1, 水 1, 土 1')
const busy = ref(false)
const notice = ref('')
const error = ref('')
watch(() => [props.competitionId, props.sessionUserId, matchId.value], () => { seats.value = [] })

function matchPath(competitionId: string, selectedMatchId: string) {
  return `/api/competitions/${encodeURIComponent(competitionId)}/matches/${encodeURIComponent(selectedMatchId)}`
}

async function readSeats() {
  if (busy.value || !matchId.value || !props.sessionUserId) return
  const competitionId = props.competitionId
  const sessionUserId = props.sessionUserId
  const selectedMatchId = matchId.value
  busy.value = true
  error.value = ''
  notice.value = ''
  try {
    const response = await $fetch<{ gameNumber: number; seats: Array<{ userId: string; teamId: string }> }>(
      `${matchPath(competitionId, selectedMatchId)}/test-hands`,
    )
    if (!Number.isSafeInteger(response.gameNumber) || response.gameNumber < 1
      || !Array.isArray(response.seats) || response.seats.length < 2 || response.seats.length > 4
      || response.seats.some(seat => typeof seat.userId !== 'string' || !seat.userId
        || typeof seat.teamId !== 'string' || !seat.teamId)) throw new Error('invalid seats')
    if (competitionId === props.competitionId && sessionUserId === props.sessionUserId && selectedMatchId === matchId.value) {
      seats.value = response.seats
      notice.value = `已查詢第 ${response.gameNumber} 局的發牌順序。`
    }
  } catch {
    error.value = '無法查詢發牌順序，請確認對局房間已建立及主辦身分。'
  } finally {
    busy.value = false
  }
}

async function saveHands() {
  if (busy.value || !matchId.value || !props.sessionUserId) return
  const competitionId = props.competitionId
  const sessionUserId = props.sessionUserId
  const selectedMatchId = matchId.value
  const elements: Record<string, string> = { 金: 'metal', 木: 'wood', 水: 'water', 火: 'fire', 土: 'earth' }
  const parsed = handsText.value.trim().split(/\r?\n/).map(line => line.split(/[,，]/).map(card => {
    const match = card.trim().match(/^([金木水火土])\s*([1-5])$/)
    return match ? `${elements[match[1]!]}-${match[2]}` : null
  }))
  if (parsed.some(hand => hand.some(card => card === null))) {
    error.value = '請使用「火 4」這類牌名與等級，並以逗號分隔。'
    return
  }
  const hands = parsed as string[][]
  busy.value = true
  notice.value = ''
  error.value = ''
  try {
    const result = await $fetch<{ ok: boolean }>(`${matchPath(competitionId, selectedMatchId)}/test-hands`, {
      method: 'POST', body: { hands },
    })
    if (result.ok !== true) throw new Error('invalid receipt')
    if (competitionId === props.competitionId && sessionUserId === props.sessionUserId && selectedMatchId === matchId.value) {
      notice.value = '起手牌已設定，將在此對局開始時依回合順序發牌。'
    }
  } catch {
    error.value = '無法設定起手牌。請確認對局尚未開始、使用共用牌庫，且牌數及牌名正確。'
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
@reference "../assets/css/main.css";
.test-hands-panel { @apply grid gap-4 border border-line bg-panel p-7 max-[600px]:p-4; border-radius: 24px; }
.test-hands-panel p { margin: 0; }
.test-hands-panel label { display: grid; gap: .5rem; }
.test-hands { display: grid; gap: .75rem; }
.test-hands h3 { margin: 0; }
</style>
