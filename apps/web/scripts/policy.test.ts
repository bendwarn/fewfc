import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { relative, resolve } from 'node:path'
import { API } from 'tsrs/async'
import * as ts from 'tsrs/ast'
import { scripts } from '../package.json'

const web = resolve(import.meta.dir, '..')

async function inspect<T>(
  api: API,
  path: string,
  check: (file: ts.SourceFile) => T,
  text?: string,
) {
  const filename = resolve(web, path)
  await using file = await api.createSourceFile(filename, text ?? readFileSync(filename, 'utf8'))
  return check(file.sourceFile)
}

test('nuxt-env selects the matching deploy file and keeps local defaults', () => {
  for (const name of ['build', 'postinstall', 'typecheck'] as const) {
    expect(scripts[name]).not.toMatch(/--dotenv|\.env\./)
  }
  type DeployJob = { env: { APP_ENV: string }, steps: { run?: string }[] }
  const workflow = readFileSync(resolve(web, '../../.github/workflows/ci-cd.yml'), 'utf8')
  const { jobs } = Bun.YAML.parse(workflow) as { jobs: Record<string, DeployJob> }
  for (const env of ['staging', 'production']) {
    const job = jobs[`deploy-${env}`]!
    expect(job.env.APP_ENV).toBe(env)
    const commands = job.steps.map(step => step.run)
    expect(commands).toContain(`bun validate-deploy-environment.ts ${env}`)
    expect(commands.filter(command => command?.startsWith('bun run build'))).toEqual([
      `bun run build --dotenv .env.${env}`,
    ])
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

test('dev-route-first guards test APIs before authentication or side effects', async () => {
  await using api = new API()
  const paths = [...new Bun.Glob('server/api/**/*.ts').scanSync({ cwd: web })]
    .filter(path => /\/(test[-./]|local-game\.)/.test(path) && !path.endsWith('.test.ts'))
  expect(paths.length).toBeGreaterThan(0)
  for (const path of paths) expect(await inspect(api, path, guarded), path).toBe(true)
  const unsafe = 'export default defineEventHandler(e => { read(e); requireDevelopment(e) })'
  expect(await inspect(api, 'unsafe.ts', guarded, unsafe)).toBe(false)
})

function violations(file: ts.SourceFile) {
  const path = relative(web, file.fileName)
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
        errors.push(`${path}:${file.getLineAndCharacterOfPosition(node.getStart(file)).line + 1} ${name}`)
      }
    }
    if (ts.isForStatement(node) && node.incrementor && /\b\w*seed\w*\b/i.test(node.incrementor.getText(file))) {
      errors.push(`${path} seed scan`)
    }
    node.forEachChild(visit)
  }
  visit(file)
  return errors
}

test('story-only-visuals and deterministic E2E fixtures', async () => {
  await using api = new API()
  const files = [...new Bun.Glob('tests/{e2e,multisession}/**/*.ts').scanSync({ cwd: web })]
  expect(files.length).toBeGreaterThan(0)
  const errors: string[] = []
  for (const path of files) errors.push(...await inspect(api, path, violations))
  expect(errors).toEqual([])
  expect(await inspect(api, 'example.ts', violations, `
    // page.screenshot()
    await expect(page).toHaveScreenshot()
    for (let seed = 0; seed < 100; seed++) Math.random()
  `)).toEqual(['example.ts:3 toHaveScreenshot', 'example.ts seed scan', 'example.ts:4 random'])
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
