import { isExactCompetitionJson, isJsonObject, type MatchResult, type StageQualificationMapping } from './competition'

export type ReviewResult = Extract<MatchResult, { type: 'win' | 'draw' | 'forfeit' }>
export type ReviewAction = { type: 'rematch' } | { type: 'correct'; replacement: ReviewResult }
export interface ReviewInput {
  stageId: string
  matchId: string
  reason: string
  action: ReviewAction
}
export type ReviewCommand = ReviewInput & { commandId: string; previewId: string }
export interface ReviewScope { competitionId: string; callerUserId: string; trustedTimeMs: number }
export interface ReviewPair {
  matchId: string
  roundNumber: number
  teams: string[]
  started: boolean
}
export interface ReviewStage {
  stageId: string
  seeds: { teamId: string; seed: number }[]
  pairs: ReviewPair[]
  sources?: StageQualificationMapping[]
}
export interface ReviewImpact {
  before: ReviewStage
  after: ReviewStage | null
}
export interface ReviewPreview extends ReviewInput {
  previewId: string
  previous: MatchResult | null
  game: { gameId: string; gameNumber: number } | null
  impacts: ReviewImpact[]
  needsDecision: boolean
  completed: boolean
}
export interface ReviewRecord extends ReviewPreview {
  commandId: string
  actorUserId: string
  trustedTimeMs: number
  status: 'pending' | 'applied' | 'needsDecision' | 'retained'
  replacementGameId: string | null
}
export interface ReviewDesk {
  competitionId: string
  revision: number
  organizer: boolean
  completed: boolean
  choices: {
    stageId: string
    matchId: string
    teams: string[]
    result: MatchResult | null
    gameNumber: number | null
  }[]
  announcements: { stageId: string; roundNumber: number; oldStartMs: number }[]
  history: ReviewRecord[]
}

function id(value: unknown): value is string {
  return typeof value === 'string' && value.trim() !== '' && value.length <= 512
}
function score(value: unknown): boolean {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 && value <= 65535
}
function validAction(value: unknown): boolean {
  if (!isJsonObject(value)) return false
  if (value.type === 'rematch') return Object.keys(value).length === 1
  const result = value.replacement
  if (value.type !== 'correct' || Object.keys(value).length !== 2 || !isJsonObject(result)) return false
  const size = Object.keys(result).length
  if (result.type === 'draw') return size === 3 && score(result.firstGames) && score(result.secondGames)
  if (!id(result.winnerId) || !id(result.loserId) || result.winnerId === result.loserId) return false
  return result.type === 'forfeit' ? size === 3
    : result.type === 'win' && size === 5 && score(result.winnerGames) && score(result.loserGames)
}

export function validReview(value: unknown, apply: true): value is ReviewCommand
export function validReview(value: unknown, apply: false): value is ReviewInput
export function validReview(value: unknown, apply: boolean): boolean {
  return isExactCompetitionJson(value) && isJsonObject(value)
    && Object.keys(value).length === (apply ? 6 : 4)
    && id(value.matchId) && id(value.stageId) && id(value.reason) && validAction(value.action)
    && (!apply || (id(value.commandId) && typeof value.previewId === 'string' && /^[0-9a-f]{64}$/.test(value.previewId)))
}
