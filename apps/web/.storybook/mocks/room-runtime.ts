import { computed, ref } from 'vue'
import type { GameRoomResponse, OnlineGameAction } from '../../shared/game-room'
import type { PlayableAction } from '../../app/types/fewfc'

let response: GameRoomResponse
let actions: PlayableAction[] = []
let releaseQuery: (() => void) | undefined
export const roomCommands: OnlineGameAction[] = []
export const roomQueryMode = ref<'normal' | 'pending' | 'error'>('normal')

// 只替換傳輸邊界；房間頁與 useGameRoom 的選牌、草稿、提示及事件處理使用正式實作。
export function configureRoom(value: GameRoomResponse, offeredActions: PlayableAction[] = []) {
  releaseRoomQuery()
  response = value
  actions = offeredActions
  roomCommands.length = 0
  roomQueryMode.value = 'normal'
}

export function releaseRoomQuery() {
  releaseQuery?.()
  releaseQuery = undefined
}

export function useRealtimeSocket<O extends { [Name in keyof O]: { input: unknown; output: unknown } }>(_onMessage: (value: unknown, reconnected: boolean) => void) {
  return {
    connectionState: computed(() => 'connected' as const),
    connect() {},
    close() {},
    async request<K extends keyof O & string>(operation: K, input: O[K]['input']): Promise<O[K]['output']> {
      if (operation === 'enter' || operation === 'state') return structuredClone(response) as O[K]['output']
      if (operation !== 'command') throw new Error(`房間故事未設定操作：${String(operation)}`)
      const action = (input as { action: OnlineGameAction }).action
      roomCommands.push(structuredClone(action))
      if (action.type === 'playableActions') {
        if (roomQueryMode.value === 'pending') await new Promise<void>(resolve => { releaseQuery = resolve })
        if (roomQueryMode.value === 'error') throw new Error('query failed')
        return { playableActions: action.cards.length ? actions : response.playableActions } as O[K]['output']
      }
      throw new Error(`房間故事未設定命令回應：${action.type}`)
    },
  }
}
