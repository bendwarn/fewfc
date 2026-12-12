// 此入口僅由隔離的 workerd 測試打包，正式 Worker 不提供匯入或直接讀取儲存的介面。
import { CompetitionRoom } from '../../worker/durable-objects/competition-room'
import { GameRoom } from '../../worker/durable-objects/game-room'

export class Parent extends CompetitionRoom {
  boot = crypto.randomUUID()
  seed(tables) {
    this.ctx.storage.transactionSync(() => {
      for (const [table, rows] of Object.entries(tables)) {
        if (!/^competition_[a-z_]+$/.test(table) || table === 'competition_schema_migrations') throw Error(table)
        for (const row of rows) {
          const keys = Object.keys(row)
          this.ctx.storage.sql.exec('INSERT INTO ' + table + ' (' + keys.join(',') + ') VALUES (' +
            keys.map(() => '?').join(',') + ')', ...Object.values(row))
        }
      }
    })
  }
  snapshot() {
    const sql = this.ctx.storage.sql
    return {
      boot: this.boot,
      match: sql.exec('SELECT * FROM competition_matches').one(),
      game: sql.exec('SELECT * FROM competition_game_provision').one(),
      tournament: JSON.parse(sql.exec('SELECT server_state_json FROM competition_meta').one().server_state_json).tournament,
      records: sql.exec('SELECT record_json FROM competition_reviews').toArray(),
    }
  }
}

export class Child extends GameRoom {
  boot = crypto.randomUUID()
  async snapshot() {
    const store = await this.ctx.storage.list()
    return { boot: this.boot, binding: store.get('competitionBinding'),
      admission: store.get('competitionGameAdmission'), metadata: store.get('metadata') }
  }
}

export default {
  async fetch(req, env) {
    const { seed, scope, command, terminal } = await req.json()
    const parent = env.COMPETITION_ROOM.getByName('competition-1')
    if (seed) await parent.seed(seed)
    const decision = await parent.applyReview(scope, command)
    const result = terminal ? await parent.ingestGameTerminal(terminal) : null
    const snapshot = await parent.snapshot()
    const child = await env.GAME_ROOM.getByName(snapshot.game.game_id).snapshot()
    return Response.json({ decision, result, snapshot, child })
  },
}
