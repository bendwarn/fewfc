<template>
  <section class="notification-panel" aria-label="房間通知">
    <div class="notification-heading">
      <h2>房間通知</h2>
      <button v-if="items.length" type="button" @click="emit('clear', items.map(item => item.id))">全部清除</button>
    </div>
    <ul v-if="items.length">
      <li v-for="(item, index) in items" :key="item.id">
        <p v-if="isTransientPlayerNotification(item)" :id="`${uid}-message-${index}`" role="status">{{ item.message }}</p>
        <button v-else class="notification-entry" type="button" :disabled="item.gameId === currentGameId" @click="emit('enter', item.gameId)">
          <strong :id="`${uid}-message-${index}`">{{ item.message }}</strong>
          <time :datetime="item.createdAt">{{ notificationTime.format(new Date(item.createdAt)) }}</time>
          <span v-if="item.gameId === currentGameId">目前房間</span>
          <span v-else>進入房間 <span aria-hidden="true">→</span></span>
        </button>
        <button
          class="notification-clear"
          type="button"
          aria-label="清除這則通知"
          title="清除這則通知"
          :aria-describedby="`${uid}-message-${index}`"
          @click="clearItem(item.id, $event)"
        >×</button>
      </li>
    </ul>
    <p v-else>目前沒有通知</p>
    <div v-if="browserPermission" class="notification-preference">
      <button v-if="browserPermission === 'default'" type="button" @click="emit('requestPermission')">開啟瀏覽器通知</button>
      <span v-else-if="browserPermission === 'granted'">已開啟瀏覽器通知</span>
      <span v-else-if="browserPermission === 'denied'">通知已遭封鎖，可在瀏覽器的網站設定中開啟。</span>
      <span v-else-if="browserPermission === 'unsupported'">此環境不支援瀏覽器通知</span>
      <span v-else>瀏覽器通知暫時無法使用</span>
    </div>
  </section>
</template>

<script setup lang="ts">
import { useId } from 'vue'
import type { PlayerNotification } from '#shared/game-room'
import type { BrowserNotificationState } from '~/composables/useBrowserNotifications'
import { isTransientPlayerNotification } from '~/lib/player-notifications'

defineProps<{
  items: readonly PlayerNotification[]
  currentGameId?: string
  browserPermission?: BrowserNotificationState
}>()
const emit = defineEmits<{ enter: [gameId: string]; clear: [ids: string[]]; requestPermission: [] }>()
const uid = useId()
const notificationTime = new Intl.DateTimeFormat('zh-TW', {
  month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false,
})

function clearItem(id: string, event: MouseEvent) {
  const row = (event.currentTarget as HTMLElement).closest('li')
  const adjacent = row?.nextElementSibling ?? row?.previousElementSibling
  adjacent?.querySelector<HTMLButtonElement>('.notification-clear')?.focus()
  emit('clear', [id])
}
</script>
