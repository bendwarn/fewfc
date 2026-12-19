<template>
  <div class="app-shell">
    <BattleHeader>
      <button class="brand" type="button" aria-label="回到大廳" @click="emit('home')">
        <img class="brand-banner" :src="'/header-banner.svg'" alt="五行戰鬥牌">
      </button>

      <nav class="header-actions" aria-label="帳號選單">
        <ThemeSelector />
        <span class="connection" :class="{ offline: connectionState !== 'connected' }">
          <i /> {{ connectionState === 'connected' ? '已連線' : '連線中' }}
        </span>
        <div ref="notificationContainer" @keydown.esc.stop.prevent="closeNotifications">
          <button
            ref="notificationTrigger"
            class="notification-trigger"
            type="button"
            title="檢視通知"
            :aria-label="`檢視通知，${retainedNotifications.length} 則`"
            :aria-expanded="notificationsOpen"
            :aria-controls="notificationsOpen ? 'player-notification-list' : undefined"
            @click="notificationsOpen = !notificationsOpen"
          >
            <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M6 9a6 6 0 0 1 12 0c0 5 2.5 6 2.5 8H3.5C3.5 15 6 14 6 9Zm4 11a2.5 2.5 0 0 0 4 0" />
            </svg>
            <span v-if="retainedNotifications.length" aria-hidden="true">{{ retainedNotifications.length }}</span>
          </button>
          <section v-if="notificationsOpen" id="player-notification-list" class="notification-panel" aria-label="房間通知">
            <h2>房間通知</h2>
            <ul v-if="transientPrompts.length || retainedNotifications.length">
              <li v-for="prompt in transientPrompts" :key="prompt.id">
                <p role="status">{{ prompt.message }}</p>
              </li>
              <li v-for="item in retainedNotifications" :key="item.id">
                <button type="button" :disabled="item.gameId === currentGameId" @click="enterRoom(item.gameId)">
                  <strong>{{ item.message }}</strong>
                  <time :datetime="item.createdAt">{{ notificationTime.format(new Date(item.createdAt)) }}</time>
                  <span v-if="item.gameId === currentGameId">目前房間</span>
                  <span v-else>進入房間 <span aria-hidden="true">→</span></span>
                </button>
              </li>
            </ul>
            <p v-else>目前沒有通知</p>
          </section>
        </div>
        <div ref="profileMenuContainer" class="profile-menu-container" @keydown.esc.stop.prevent="closeProfile">
          <button ref="profileTrigger" class="profile-button" type="button" :aria-label="`${displayName}的玩家選單`" :aria-expanded="profileOpen" aria-controls="player-profile-menu" @click="profileOpen = !profileOpen">
            <span class="profile-avatar">{{ playerInitial }}</span>
            <span>{{ displayName }}</span>
            <span aria-hidden="true">⌄</span>
          </button>
          <div v-if="profileOpen" id="player-profile-menu" class="profile-menu" aria-label="玩家功能">
            <button type="button" @click="open('/account')">帳號設定</button>
            <button type="button" @click="open('/deck')">個人牌組</button>
            <button type="button" @click="open('/replays')">重播紀錄</button>
            <button type="button" @click="signOut">登出</button>
          </div>
        </div>
      </nav>
    </BattleHeader>

    <slot />

    <aside v-if="notifications.length && !notificationsOpen" class="notification-stack" aria-label="玩家通知">
      <article v-for="notification in notifications" :key="notification.id" class="notification-item">
        <button v-if="!isTransientPlayerNotification(notification)" class="notification-main" type="button" @click="emit('openNotification', notification.gameId)">
          <strong>{{ notification.message }}</strong>
          <span>進入房間</span>
        </button>
        <div v-else class="notification-main" role="status">
          <strong>{{ notification.message }}</strong>
        </div>
        <button class="notification-dismiss" type="button" aria-label="關閉通知" @click="emit('dismiss', notification.id)">×</button>
      </article>
    </aside>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { useEventListener } from '@vueuse/core'
import type { PlayerNotification } from '#shared/game-room'
import { isTransientPlayerNotification } from '~/lib/player-notifications'
import BattleHeader from './BattleHeader.vue'
import ThemeSelector from './ThemeSelector.vue'

const props = withDefaults(defineProps<{
  displayName: string
  connectionState: string
  notifications: readonly PlayerNotification[]
  retainedNotifications?: readonly PlayerNotification[]
  currentGameId?: string
}>(), { retainedNotifications: () => [] })
const emit = defineEmits<{ home: []; navigate: [path: string]; logout: []; openNotification: [gameId: string]; dismiss: [id: string] }>()
const notificationsOpen = ref(false)
const notificationContainer = ref<HTMLElement | null>(null)
const notificationTrigger = ref<HTMLButtonElement | null>(null)
const transientPrompts = computed(() => props.notifications.filter(isTransientPlayerNotification))
const notificationTime = new Intl.DateTimeFormat('zh-TW', {
  month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false,
})
const profileOpen = ref(false)
const profileMenuContainer = ref<HTMLElement | null>(null)
const profileTrigger = ref<HTMLButtonElement | null>(null)
const playerInitial = computed(() => props.displayName.trim().charAt(0).toUpperCase() || 'A')
function open(path: string) { profileOpen.value = false; emit('navigate', path) }
function signOut() { profileOpen.value = false; emit('logout') }
function closeProfile() {
  profileOpen.value = false
  void nextTick(() => profileTrigger.value?.focus())
}
function closeNotifications() {
  notificationsOpen.value = false
  notificationTrigger.value?.focus()
}
function enterRoom(gameId: string) {
  closeNotifications()
  emit('openNotification', gameId)
}
useEventListener(['click', 'focusin'], (event) => {
  if (!(event.target instanceof Node)) return
  if (!profileMenuContainer.value?.contains(event.target)) profileOpen.value = false
  if (!notificationContainer.value?.contains(event.target)) notificationsOpen.value = false
}, { capture: true })
</script>
