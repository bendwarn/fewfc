import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import ts from 'typescript'
import { packageManager, scripts } from '../package.json'

const web = resolve(import.meta.dir, '..')
const source = (path: string, text = readFileSync(resolve(web, path), 'utf8')) =>
  ts.createSourceFile(path, text, ts.ScriptTarget.Latest, true)

test('nuxt-env selects the matching deploy file and keeps local defaults', () => {
  expect(packageManager).toMatch(/^pnpm@/)
  for (const name of ['build', 'postinstall', 'typecheck'] as const) {
    expect(scripts[name]).not.toMatch(/--dotenv|\.env\./)
  }
  for (const env of ['staging', 'production'] as const) {
    const args = scripts[`build:${env}`].split(/\s+/)
    expect(args.filter(arg => arg.startsWith('--dotenv'))).toEqual(['--dotenv'])
    expect(args[args.indexOf('--dotenv') + 1]).toBe(`.env.${env}`)
  }
})

function guarded(file: ts.SourceFile) {
  const handler = file.statements.find(ts.isExportAssignment)?.expression
  if (!handler || !ts.isCallExpression(handler) || handler.expression.getText(file) !== 'defineEventHandler') return false
  const fn = handler.arguments[0]
  if (!fn || !(ts.isArrowFunction(fn) || ts.isFunctionExpression(fn)) || !ts.isBlock(fn.body)) return false
  const first = fn.body.statements[0]
  if (!first || !ts.isExpressionStatement(first)) return false
  const call = first.expression
  return ts.isCallExpression(call) && call.expression.getText(file) === 'requireDevelopment'
    && call.arguments.length === 1 && ts.isIdentifier(call.arguments[0]!)
    && call.arguments[0].text === fn.parameters[0]?.name.getText(file)
}

test('dev-route-first guards test APIs before authentication or side effects', () => {
  const paths = [...new Bun.Glob('server/api/**/*.ts').scanSync({ cwd: web })]
    .filter(path => /\/(test[-./]|local-game\.)/.test(path) && !path.endsWith('.test.ts'))
  expect(paths.length).toBeGreaterThan(0)
  for (const path of paths) expect(guarded(source(path)), path).toBe(true)
  expect(guarded(source('unsafe.ts', 'export default defineEventHandler(e => { read(e); requireDevelopment(e) })'))).toBe(false)
})

function violations(file: ts.SourceFile) {
  const errors: string[] = []
  function visit(node: ts.Node) {
    if (ts.isCallExpression(node)
      && (ts.isPropertyAccessExpression(node.expression) || ts.isElementAccessExpression(node.expression))) {
      const fn = node.expression
      const name = ts.isPropertyAccessExpression(fn)
        ? fn.name.text
        : ts.isStringLiteral(fn.argumentExpression) ? fn.argumentExpression.text : ''
      if (['screenshot', 'toHaveScreenshot', 'boundingBox', 'toHaveCSS'].includes(name)
        || (name === 'random' && fn.expression.getText(file) === 'Math')) {
        errors.push(`${file.fileName}:${file.getLineAndCharacterOfPosition(node.getStart(file)).line + 1} ${name}`)
      }
    }
    if (ts.isForStatement(node) && node.incrementor && /\b\w*seed\w*\b/i.test(node.incrementor.getText(file))) {
      errors.push(`${file.fileName} seed scan`)
    }
    ts.forEachChild(node, visit)
  }
  visit(file)
  return errors
}

test('story-only-visuals and deterministic E2E fixtures', () => {
  const files = [...new Bun.Glob('tests/{e2e,multisession}/**/*.ts').scanSync({ cwd: web })]
  expect(files.length).toBeGreaterThan(0)
  expect(files.flatMap(path => violations(source(path)))).toEqual([])
  expect(violations(source('example.ts', `
    // page.screenshot()
    await expect(page).toHaveScreenshot()
    for (let seed = 0; seed < 100; seed++) Math.random()
  `))).toHaveLength(3)
})

test('wrangler-exports preserves SQLite namespaces in each environment', () => {
  type Worker = {
    vars: unknown
    exports: unknown
    d1_databases: unknown[]
    durable_objects: { bindings: unknown[] }
  }
  const settings = Bun.TOML.parse(readFileSync(resolve(web, 'wrangler.toml'), 'utf8')) as
    Worker & { env: { staging: Worker, production: Worker } }
  for (const name of ['development', 'staging', 'production'] as const) {
    const config = name === 'development' ? settings : settings.env[name]
    expect(config.vars).toMatchObject({ APP_ENV: name })
    expect(config).not.toHaveProperty('migrations')
    expect(config.d1_databases).toContainEqual(expect.objectContaining({ migrations_dir: 'migrations' }))
    for (const class_name of ['GameRoom', 'PlayerNotifications', 'ReplayArchive', 'CompetitionRoom']) {
      expect(config.exports).toMatchObject({ [class_name]: { type: 'durable-object', storage: 'sqlite' } })
      expect(config.durable_objects.bindings).toContainEqual(expect.objectContaining({ class_name }))
    }
  }
})
