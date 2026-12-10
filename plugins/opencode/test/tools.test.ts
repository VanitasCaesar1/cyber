import assert from 'node:assert/strict'
import { mkdirSync, realpathSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { afterEach, test } from 'node:test'
import { readConfig } from '../src/config.ts'
import { setup } from '../src/index.ts'
import { chipArgs, dayArgs, renderAsk, utcOffset } from '../src/tools.ts'
import { cleanup, fakeContext, useFakeHippo } from './helpers.ts'

let scratch: string[] = []
afterEach(() => {
  for (const dir of scratch) cleanup(dir)
  scratch = []
})

/** The plugin set up with the fake hippo; `chips` makes the chips folder of the fake home. */
async function tools(options: Record<string, unknown> = {}, env: Record<string, string> = {}, chips = false) {
  const fake = useFakeHippo(env)
  scratch.push(fake.dir)
  if (chips) mkdirSync(join(fake.dir, 'hippo-home', 'chips'), { recursive: true })
  const ctx = fakeContext(options)
  const warnings: string[] = []
  await setup(ctx, message => warnings.push(message))
  const cwd = realpathSync(homedir())
  const call = async (name: string, args: unknown) => {
    const tool = ctx.tools_.find(t => t.name === name)
    if (tool === undefined) throw new Error(`no tool ${name}`)
    const result = await tool.execute(args, { sessionID: 'ses_1', signal: new AbortController().signal })
    assert.deepEqual(Object.keys(result), ['content'])
    return result.content
  }
  return { ctx, cwd, call, calls: fake.calls, warnings }
}

test('two direct tools, each with a JSON Schema, added in one transform', async () => {
  const { ctx } = await tools()
  assert.equal(ctx.transforms, 1)
  assert.deepEqual(ctx.tools_.map(t => t.name), ['hippo_ask', 'hippo_day'])
  for (const tool of ctx.tools_) {
    assert.equal(tool.input.type, 'object')
    assert.deepEqual(tool.options, { codemode: false })
    assert.match(tool.description, /[Rr]ead-only/)
  }
  assert.match(ctx.tools_[0]?.description ?? '', /OpenCode/)
})

const ASKED = JSON.stringify({
  question: 'thumbnail sizes',
  terms: ['thumbnail', 'sizes'],
  searched: { sessions: 41, notes: 12, ms: 20 },
  sources: [
    { n: 1, kind: 'session', id: 'eval-02', title: 'the grid thumbnails\nlook soft', profile: '.claude', tool: 'claude-code', project: 'tern', time: '2026-11-02T10:31:05Z', why: 'agent: The pipeline writes 320 and 1280.', matched: [], hits: 3 },
    { n: 2, kind: 'note', path: 'notes/Thumbnails.md', title: 'Thumbnails', profile: null, project: null, time: '2026-10-30T09:12:00Z', why: 'note: sizes', matched: [], hits: 1 },
  ],
  answer: null,
})

test('hippo_ask runs ask --sources-only --json in the home folder and writes the sources with their ids', async () => {
  const { call, calls, cwd } = await tools({}, { FAKE_HIPPO_OUTPUT: ASKED })
  assert.equal(await call('hippo_ask', { question: '  what thumbnail sizes?  ' }), [
    'searched 41 sessions and 12 notes for: thumbnail sizes',
    '[1] the grid thumbnails look soft  (session · claude-code · tern · 2026-11-02 10:31)',
    '    agent: The pipeline writes 320 and 1280.',
    '    session eval-02',
    '[2] Thumbnails  (note · 2026-10-30 09:12)',
    '    note: sizes',
    '    notes/Thumbnails.md',
    '',
  ].join('\n'))
  assert.deepEqual(calls(), [[cwd, 'ask', '--sources-only', '--json', '--', 'what thumbnail sizes?']])
})

test('renderAsk: no terms, no match, and output that is not hippo\'s JSON', () => {
  assert.equal(renderAsk('{"terms":[],"sources":[]}'), 'nothing to search for in that question\n')
  assert.equal(renderAsk('{"terms":["x"],"searched":{"sessions":1,"notes":0},"sources":[]}'), 'searched 1 sessions and 0 notes for: x\nno session or note matched\n')
  assert.equal(renderAsk('no index; run hippo ingest\n'), 'no index; run hippo ingest\n')
})

test('a question that starts with a dash stays a question', async () => {
  const { call, calls } = await tools()
  await call('hippo_ask', { question: '--json' })
  assert.deepEqual(calls()[0]?.slice(1), ['ask', '--sources-only', '--json', '--', '--json'])
})

test('hippo_ask refuses bad arguments before running hippo', async () => {
  const { call, calls } = await tools()
  await assert.rejects(call('hippo_ask', {}), /question must be a non-empty string/)
  await assert.rejects(call('hippo_ask', { question: ' ' }), /question must be a non-empty string/)
  await assert.rejects(call('hippo_ask', { question: 'x'.repeat(2001) }), /at most 2000 characters/)
  await assert.rejects(call('hippo_ask', { question: 'x', limit: 3 }), /unknown argument limit/)
  await assert.rejects(call('hippo_ask', { question: 'x', extra: 1 }), /unknown argument extra/)
  await assert.rejects(call('hippo_ask', 'x'), /arguments must be an object/)
  assert.deepEqual(calls(), [])
})

test('hippo_day shows today, or a given day, with the machine\'s UTC offset', async () => {
  const { call, calls } = await tools({}, { FAKE_HIPPO_OUTPUT: 'the day' })
  assert.equal(await call('hippo_day', {}), 'the day')
  await call('hippo_day', { date: '2026-11-03' })
  const [today, day] = calls().map(c => c.slice(1))
  assert.deepEqual(today?.slice(0, 3), ['show', 'day', '--offset'])
  assert.match(today?.[3] ?? '', /^[+-]\d\d:\d\d$/)
  assert.deepEqual(day?.slice(0, 4), ['show', 'day', '2026-11-03', '--offset'])
})

test('hippo_day refuses a malformed date', async () => {
  const { call, calls } = await tools()
  await assert.rejects(call('hippo_day', { date: 'yesterday' }), /date must be a day as YYYY-MM-DD/)
  await assert.rejects(call('hippo_day', { date: '2026-13-45' }), /YYYY-MM-DD/)
  assert.deepEqual(calls(), [])
})

test('the offset for a date is taken on that date, and written as +HH:MM', () => {
  assert.equal(utcOffset(-570), '+09:30')
  assert.equal(utcOffset(0), '+00:00')
  assert.equal(utcOffset(420), '-07:00')
  assert.deepEqual(dayArgs({ date: '2026-07-01' }, date => `at ${date ?? 'now'}`), ['show', 'day', '2026-07-01', '--offset', 'at 2026-07-01'])
  assert.deepEqual(dayArgs(undefined, date => `at ${date ?? 'now'}`), ['show', 'day', '--offset', 'at now'])
})

test('hippo not set up, missing or failing: the tool fails with what to do', async () => {
  const notSetUp = await tools({}, { FAKE_HIPPO_MODE: 'notsetup' })
  await assert.rejects(notSetUp.call('hippo_ask', { question: 'x' }), /hippo is not set up yet .*run hippo/)
  const missing = await tools({ command: 'hippo-is-not-installed-here' })
  await assert.rejects(missing.call('hippo_day', {}), /hippo is not installed.*install\.sh.*hippo start/)
  const failing = await tools({}, { FAKE_HIPPO_MODE: 'fail' })
  await assert.rejects(failing.call('hippo_day', {}), /hippo show day --offset \S+ failed \(exit 2\): hippo: the index is damaged/)
})

test('tools off: none added, the start block still on', async () => {
  const { ctx } = await tools({ tools: false })
  assert.deepEqual(ctx.tools_, [])
  assert.equal(ctx.transforms, 0)
  assert.notEqual(ctx.contextHook, undefined)
})

test('the options fill defaults; a wrong or unknown one is reported and its default kept', async () => {
  assert.deepEqual(readConfig(undefined), { config: { command: 'hippo', timeoutMs: 10000, tools: true, guard: false }, issues: [] })
  assert.deepEqual(readConfig({ timeoutMs: 500, tools: false }).config, { command: 'hippo', timeoutMs: 500, tools: false, guard: false })
  const bad = readConfig({ timeoutMs: -1, command: '', tools: 'no', subagents: true })
  assert.deepEqual(bad.config, { command: 'hippo', timeoutMs: 10000, tools: true, guard: false })
  assert.deepEqual(bad.issues.map(issue => issue.split(' ')[0]), ['timeoutMs', 'command', 'tools', 'subagents'])
  assert.deepEqual(readConfig([]).issues, ['options must be an object; using the defaults'])
  const { warnings, ctx } = await tools({ timeoutMs: 0 })
  assert.deepEqual(warnings, ['hippo: option timeoutMs must be a positive whole number; using 10000'])
  assert.equal(ctx.tools_.length, 2)
})

test('hippo runs by the path in the home\'s bin-path, else from PATH (hippo, then cyber)', async () => {
  const { mkdtempSync, mkdirSync, writeFileSync } = await import('node:fs')
  const { tmpdir } = await import('node:os')
  const { join } = await import('node:path')
  const { resolveCommand } = await import('../src/hippo.ts')
  const home = mkdtempSync(join(tmpdir(), 'hippo-bin-path-'))
  scratch.push(home)
  const env = { HIPPO_HOME: join(home, 'h'), PATH: join(home, 'none') }
  assert.equal(resolveCommand('hippo', env, home), 'hippo')
  mkdirSync(env.HIPPO_HOME)
  const bin = join(home, 'hippo-binary')
  writeFileSync(bin, '#!/bin/sh\n')
  writeFileSync(join(env.HIPPO_HOME, 'bin-path'), `${bin}\n`)
  assert.equal(resolveCommand('hippo', env, home), bin)
  // A configured command is used as given; a relative or missing path falls back.
  assert.equal(resolveCommand('/opt/other/hippo', env, home), '/opt/other/hippo')
  writeFileSync(join(env.HIPPO_HOME, 'bin-path'), 'relative/hippo\n')
  assert.equal(resolveCommand('hippo', env, home), 'hippo')
  writeFileSync(join(env.HIPPO_HOME, 'bin-path'), join(home, 'gone'))
  assert.equal(resolveCommand('hippo', env, home), 'hippo')
  // Without a bin-path, `hippo` is looked up first and `cyber` second, on PATH,
  // then in ~/.local/bin and ~/.cargo/bin.
  const { chmodSync } = await import('node:fs')
  const place = (dir: string, name: string) => {
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, name), '#!/bin/sh\n')
    chmodSync(join(dir, name), 0o755)
  }
  const onlyPath = { PATH: join(home, 'bin') }
  place(join(home, 'bin'), 'cyber')
  assert.equal(resolveCommand('hippo', onlyPath, home), 'cyber')
  place(join(home, '.cargo', 'bin'), 'hippo')
  assert.equal(resolveCommand('hippo', onlyPath, home), 'hippo', 'a hippo in ~/.cargo/bin beats a cyber on PATH')
  assert.equal(resolveCommand('/opt/other/hippo', onlyPath, home), '/opt/other/hippo')
})

test('hippo_chip is added only while the chips folder exists, in the same single transform', async () => {
  const off = await tools()
  assert.deepEqual(off.ctx.tools_.map(t => t.name), ['hippo_ask', 'hippo_day'])
  const on = await tools({}, {}, true)
  assert.equal(on.ctx.transforms, 1)
  assert.deepEqual(on.ctx.tools_.map(t => t.name), ['hippo_ask', 'hippo_day', 'hippo_chip'])
  const chip = on.ctx.tools_[2]
  assert.deepEqual(chip?.input, {
    type: 'object',
    properties: { name: { type: 'string', description: "The chip's name, as the chip menu gives it" } },
    required: ['name'],
    additionalProperties: false,
  })
  assert.deepEqual(chip?.options, { codemode: false })
  assert.match(chip?.description ?? '', /^Returns one of the person's chips: their own instructions for a kind of work, to follow for the rest of the session\./)
  // A file is not a folder: chips are off.
  const fake = useFakeHippo()
  scratch.push(fake.dir)
  mkdirSync(join(fake.dir, 'hippo-home'))
  const { writeFileSync } = await import('node:fs')
  writeFileSync(join(fake.dir, 'hippo-home', 'chips'), 'x')
  const file = fakeContext()
  await setup(file, () => {})
  assert.equal(file.tools_.some(t => t.name === 'hippo_chip'), false)
  // `tools: false` turns every tool off, this one too.
  const none = await tools({ tools: false }, {}, true)
  assert.deepEqual(none.ctx.tools_, [])
})

test('hippo_chip runs hippo chip show in the home folder and returns what hippo prints', async () => {
  const CHIP = 'hippo chip: craft\n\n# Craft\n\nRun the linter.'
  const { call, calls, cwd } = await tools({}, { FAKE_HIPPO_CHIP: CHIP }, true)
  assert.equal(await call('hippo_chip', { name: ' craft ' }), `${CHIP}\n`)
  assert.deepEqual(calls(), [[cwd, 'chip', 'show', '--', 'craft']])
  // A name that is no chip: hippo's own line comes back as the answer.
  const none = await tools({}, {}, true)
  assert.equal(await none.call('hippo_chip', { name: 'nope' }), 'hippo: no chip named nope.\n')
})

test('hippo_chip refuses bad arguments before running hippo, and keeps a dashed name a name', async () => {
  const { call, calls } = await tools({}, {}, true)
  for (const bad of [undefined, {}, { name: '' }, { name: '  ' }, { name: 3 }, { name: 'a', other: 1 }, { name: 'x'.repeat(201) }, 'craft']) {
    await assert.rejects(call('hippo_chip', bad), /name must be|unknown argument|arguments must be an object/, JSON.stringify(bad))
  }
  assert.deepEqual(calls(), [])
  assert.deepEqual(chipArgs({ name: '--help' }), ['chip', 'show', '--', '--help'])
})

test('hippo_chip fails with what to do when hippo is missing', async () => {
  const missing = await tools({ command: 'hippo-is-not-installed-here' }, {}, true)
  await assert.rejects(missing.call('hippo_chip', { name: 'craft' }), /hippo is not installed/)
})
