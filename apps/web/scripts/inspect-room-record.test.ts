import { Database } from 'bun:sqlite'
import { expect, test } from 'bun:test'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

test('room audit is read-only, checks identity and decodes only the requested range', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'fewfc-audit-'))
  const path = join(dir, 'room.sqlite')
  const cli = resolve(import.meta.dir, '../../../scripts/inspect-room-record.ts')
  const inspect = (id: string, ...args: string[]) =>
    Bun.spawnSync([process.execPath, cli, id, '--database', path, ...args])
  try {
    expect(inspect('room').exitCode).not.toBe(0)
    expect(await Bun.file(path).exists()).toBe(false)
    const db = new Database(path, { create: true })
    const payload = Bun.spawnSync(['node', '-e', `
      const rulesRecord = [1, 2].map(command_id => ({
        source: { Command: { command_id, command: { PassAction: {} } } },
        events: [{ TestEvent: command_id }],
      }))
      process.stdout.write(require('node:v8').serialize({ rulesRecord, setup: 'private' }))
    `])
    expect(payload.exitCode).toBe(0)
    db.run('CREATE TABLE __miniflare_do_name(name TEXT)')
    db.run("INSERT INTO __miniflare_do_name VALUES ('room')")
    db.run('CREATE TABLE _cf_KV(key TEXT, value BLOB)')
    db.run("INSERT INTO _cf_KV VALUES ('snapshot', ?)", [payload.stdout])
    db.close()
    const before = await Bun.file(path).bytes()
    expect(inspect('other').exitCode).not.toBe(0)
    const summary = JSON.parse(inspect('room').stdout.toString())
    expect(summary.commands.map((entry: { commandId: number }) => entry.commandId)).toEqual([1, 2])
    expect(summary).not.toHaveProperty('setup')
    const filtered = inspect('room', '--match', 'TestEvent', '--until-command', '1')
    expect(JSON.parse(filtered.stdout.toString()).matches).toMatchObject([{ recordIndex: 0 }])
    expect(await Bun.file(path).bytes()).toEqual(before)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})
