import type { GameRoomMetadata } from '../../shared/game-room'
import type { BattleRecordEntry, TeamHp } from '../types/fewfc'
import { competitionWaitingMemberStatus, type CompetitionRoomMode } from './competition-ready'

type RoomRoster = Pick<GameRoomMetadata, 'gameId' | 'status' | 'members' | 'observers'>

export function waitingRoomAnnouncement(
  previous: RoomRoster | null,
  current: RoomRoster | null,
  mode: CompetitionRoomMode,
): string {
  if (!previous || !current || previous.gameId !== current.gameId || previous.status !== 'Waiting') return ''
  if (current.status === 'Active') return '對局開始'
  if (current.status !== 'Waiting' || mode.kind === 'invalid') return ''

  const changes: string[] = []
  for (const member of previous.members) {
    if (!current.members.some(next => next.userId === member.userId)) {
      changes.push(`${member.displayName} 離開席位`)
    }
  }
  for (const member of current.members) {
    const before = previous.members.find(other => other.userId === member.userId)
    const name = member.displayName
    const status = competitionWaitingMemberStatus(member, mode)
    if (!before) {
      const promoted = previous.observers.some(other => other.userId === member.userId)
      changes.push(`${name} ${promoted ? '候補入座' : '加入房間'}，${status}`)
    } else if (before.connected !== member.connected) {
      changes.push(`${name} ${member.connected ? `重新連線，${status}` : '離線'}`)
    } else if (competitionWaitingMemberStatus(before, mode) !== status) {
      changes.push(`${name} ${status}`)
    }
  }
  return changes.join('。')
}

export interface BattleStatus {
  turn: string
  task: string
  choiceId?: number
  hp: Array<TeamHp & { label: string }>
  latestEvent?: BattleRecordEntry | null
}

// 只比較玩家可見的結果。同一批狀態更新合併播報，避免把每筆事件當成一次結算。
export function battleAnnouncement(current: BattleStatus, previous?: BattleStatus): string {
  const changes: string[] = []
  if (previous) {
    const event = current.latestEvent
    const last = previous.latestEvent
    if (event && (!last || event.id !== last.id || event.title !== last.title || event.summary !== last.summary)) {
      changes.push([event.title, event.summary].filter(Boolean).join('，'))
    }
    for (const { team, hp, label } of current.hp) {
      const before = previous.hp.find(entry => entry.team === team)
      if (before && before.hp !== hp) changes.push(`${label}生命值從 ${before.hp} 變為 ${hp}`)
    }
  }
  const turnChanged = current.turn !== previous?.turn
  const taskChanged = current.task !== previous?.task || current.choiceId !== previous?.choiceId
  if (turnChanged) changes.push(current.turn)
  if (current.task && (turnChanged || taskChanged)) changes.push(current.task)
  return changes.join('。')
}
