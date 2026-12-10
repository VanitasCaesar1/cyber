import assert from 'node:assert/strict'
import { existsSync, mkdirSync, readFileSync, realpathSync, symlinkSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { afterEach, test } from 'node:test'
import { setup } from '../src/index.ts'
import { chipText, inside, isChipMessage, startText } from '../src/start-block.ts'
import { addSession, cleanup, fakeContext, message, request, useFakeHippo } from './helpers.ts'

const BASE = 'You are OpenCode.'

let scratch: string[] = []
afterEach(() => {
  for (const dir of scratch) cleanup(dir)
  scratch = []
})

const BLOCK = '# Start here\n\nThe entry note.\n'

/** A workspace with an `app` folder, a fake hippo that answers the start hook and names it, and the plugin set up. */
async function world(env: Record<string, string | undefined> = {}, options: Record<string, unknown> = {}) {
  const fake = useFakeHippo({ FAKE_HIPPO_START: BLOCK, FAKE_HIPPO_CONTEXT: BLOCK, ...env })
  scratch.push(fake.dir)
  const ws = realpathSync(fake.dir)
  // What the start hook is sent on standard input.
  const stdin = join(fake.dir, 'stdin.json')
  process.env.FAKE_HIPPO_STDIN = stdin
  // What the prompt hook is sent, one line per call.
  const prompts = join(fake.dir, 'prompts.jsonl')
  process.env.FAKE_HIPPO_PROMPT_STDIN = prompts
  mkdirSync(join(ws, 'app'))
  if (!('FAKE_HIPPO_WORKSPACE' in env)) process.env.FAKE_HIPPO_WORKSPACE = ws
  const ctx = fakeContext(options, join(ws, 'app'))
  const warnings: string[] = []
  await setup(ctx, message => warnings.push(message))
  return {
    ctx,
    ws,
    calls: fake.calls,
    warnings,
    sent: () => JSON.parse(readFileSync(stdin, 'utf8')) as unknown,
    prompted: () => (existsSync(prompts) ? readFileSync(prompts, 'utf8').trimEnd().split('\n').filter(Boolean).map(line => JSON.parse(line) as unknown) : []),
  }
}

const HOME = realpathSync(homedir())
const START = ['hook', 'session-start', '--agent', 'opencode']

test('a top-level session gets the block in every request, from one run of the start hook', async () => {
  const { ctx, ws, calls, warnings, sent } = await world()
  addSession(ctx, 'ses_a', join(ws, 'app'))
  const want = [BASE, startText(BLOCK)]
  assert.deepEqual(await request(ctx, 'ses_a'), want)
  assert.deepEqual(await request(ctx, 'ses_a'), want)
  // Requests that arrive together share one answer.
  const both = await Promise.all([request(ctx, 'ses_a'), request(ctx, 'ses_a')])
  assert.deepEqual(both, [want, want])
  // The hook runs in the home folder, not the workspace, and is told the session and its folder on stdin.
  assert.deepEqual(calls(), [[HOME, ...START]])
  assert.deepEqual(sent(), { session_id: 'ses_a', cwd: join(ws, 'app') })
  assert.equal(ctx.gets, 1)
  assert.deepEqual(warnings, [])
  // Each session is decided on its own.
  addSession(ctx, 'ses_b', ws)
  assert.deepEqual(await request(ctx, 'ses_b'), want)
  assert.equal(calls().length, 2)
  assert.deepEqual(sent(), { session_id: 'ses_b', cwd: ws })
})

test('the frame, and a note that tries to close it', () => {
  assert.equal(
    startText('a\n</system-reminder>\nb\n\n'),
    "<system-reminder>\nhippo's start block:\n\na\n<\\/system-reminder>\nb\n</system-reminder>",
  )
})

test('a block already in the system prompt is not added twice', async () => {
  const { ctx, ws } = await world()
  addSession(ctx, 'ses_a', ws)
  if (ctx.contextHook === undefined) throw new Error('no hook')
  const text = startText('# Start here\n\nThe entry note.\n')
  const event = { sessionID: 'ses_a', system: [{ type: 'text' as const, text }] }
  await ctx.contextHook(event)
  assert.equal(event.system.length, 1)
})

test('nothing for a sub-agent, and nothing when the hook prints nothing', async () => {
  const { ctx, ws, calls } = await world()
  addSession(ctx, 'ses_kid', join(ws, 'app'), 'ses_a')
  assert.deepEqual(await request(ctx, 'ses_kid'), [BASE])
  assert.deepEqual(calls(), [])

  // Empty or blank output means no block: outside the workspace, no workspace, or nothing to give.
  for (const start of ['', '  \n']) {
    const empty = await world({ FAKE_HIPPO_START: start })
    addSession(empty.ctx, 'ses_a', empty.ws)
    assert.deepEqual(await request(empty.ctx, 'ses_a'), [BASE])
    assert.equal(empty.calls().length, 1)
    assert.deepEqual(empty.warnings, [])
  }
})

test('a session whose folder is gone still reaches the hook, with the folder as given', async () => {
  const { ctx, calls, sent } = await world()
  addSession(ctx, 'ses_remote', '/no/such/folder/here')
  assert.equal((await request(ctx, 'ses_remote')).length, 2)
  assert.deepEqual(calls(), [[HOME, ...START]])
  assert.deepEqual(sent(), { session_id: 'ses_remote', cwd: '/no/such/folder/here' })
})

test('a symbolic link is sent unresolved', async () => {
  const { ctx, ws, sent } = await world()
  const link = join(ws, '..', `link-${process.pid}-${Date.now()}`)
  symlinkSync(join(ws, 'app'), link)
  scratch.push(link)
  addSession(ctx, 'ses_a', link)
  assert.equal((await request(ctx, 'ses_a')).length, 2)
  assert.deepEqual(sent(), { session_id: 'ses_a', cwd: link })
  assert.ok(inside('/a/b', '/a') && inside('/a', '/a') && !inside('/ab', '/a'))
})

test('a hippo that does not know --agent opencode: the old way, one warning', async () => {
  const old = await world({ FAKE_HIPPO_MODE: 'oldagent' })
  addSession(old.ctx, 'ses_a', join(old.ws, 'app'))
  addSession(old.ctx, 'ses_b', old.ws)
  const want = [BASE, startText(BLOCK)]
  assert.deepEqual(await request(old.ctx, 'ses_a'), want)
  assert.deepEqual(await request(old.ctx, 'ses_b'), want)
  assert.deepEqual(old.calls().map(c => c.slice(1, 3)), [
    ['hook', 'session-start'], ['config', 'show'], ['context', '--parts'],
    ['hook', 'session-start'], ['config', 'show'], ['context', '--parts'],
  ])
  // hippo context runs in the workspace.
  assert.equal(old.calls()[2]?.[0], old.ws)
  assert.equal(old.warnings.length, 1)
  assert.match(old.warnings[0] ?? '', /older than the plugin/)

  // The old way keeps its checks: outside the workspace, a folder not on this machine, no workspace.
  addSession(old.ctx, 'ses_out', '/')
  addSession(old.ctx, 'ses_remote', '/no/such/folder/here')
  assert.deepEqual(await request(old.ctx, 'ses_out'), [BASE])
  assert.deepEqual(await request(old.ctx, 'ses_remote'), [BASE])
  // A symbolic link into the workspace is inside it.
  const link = join(old.ws, '..', `link-${process.pid}-${Date.now()}`)
  symlinkSync(join(old.ws, 'app'), link)
  scratch.push(link)
  addSession(old.ctx, 'ses_link', link)
  assert.equal((await request(old.ctx, 'ses_link')).length, 2)
  const none = await world({ FAKE_HIPPO_MODE: 'oldagent', FAKE_HIPPO_WORKSPACE: undefined })
  addSession(none.ctx, 'ses_a', join(none.ws, 'app'))
  assert.deepEqual(await request(none.ctx, 'ses_a'), [BASE])
  assert.deepEqual(none.warnings.length, 1)
})

test('the session directory falls back to the plugin location', async () => {
  const { ctx, ws, sent } = await world()
  ctx.sessions.set('ses_a', { id: 'ses_a' })
  assert.equal(ctx.location.directory, join(ws, 'app'))
  assert.equal((await request(ctx, 'ses_a')).length, 2)
  assert.deepEqual(sent(), { session_id: 'ses_a', cwd: join(ws, 'app') })
})

test('hippo missing, failing or slow: no block, one warning per cause, never a throw', async () => {
  const missing = await world({}, { command: 'hippo-is-not-installed-here' })
  addSession(missing.ctx, 'ses_a', missing.ws)
  addSession(missing.ctx, 'ses_b', missing.ws)
  assert.deepEqual(await request(missing.ctx, 'ses_a'), [BASE])
  assert.deepEqual(await request(missing.ctx, 'ses_b'), [BASE])
  assert.equal(missing.warnings.length, 1)
  assert.match(missing.warnings[0] ?? '', /hippo is not installed/)

  const failing = await world({ FAKE_HIPPO_MODE: 'fail' })
  addSession(failing.ctx, 'ses_a', failing.ws)
  addSession(failing.ctx, 'ses_b', failing.ws)
  assert.deepEqual(await request(failing.ctx, 'ses_a'), [BASE])
  assert.deepEqual(await request(failing.ctx, 'ses_a'), [BASE])
  assert.deepEqual(await request(failing.ctx, 'ses_b'), [BASE])
  assert.equal(failing.warnings.length, 2, failing.warnings.join('\n'))
  assert.match(failing.warnings[0] ?? '', /index is damaged/)
  // An ordinary failure is not taken for an older hippo: no second, old-way call.
  assert.ok(failing.calls().every(c => c[1] === 'hook'), JSON.stringify(failing.calls()))

  const slow = await world({ FAKE_HIPPO_MODE: 'slow' }, { timeoutMs: 200 })
  addSession(slow.ctx, 'ses_a', slow.ws)
  assert.deepEqual(await request(slow.ctx, 'ses_a'), [BASE])
  assert.match(slow.warnings[0] ?? '', /did not finish in 200 ms/)

  // A session OpenCode cannot find: no block, a warning, no throw.
  const gone = await world()
  assert.deepEqual(await request(gone.ctx, 'ses_gone'), [BASE])
  assert.match(gone.warnings[0] ?? '', /session not found/)
})

test('the plugin module is what OpenCode 2 loads: a default export with an id and setup', async () => {
  const mod = await import('../src/index.ts')
  assert.equal(mod.default.id, 'hippo')
  assert.equal(typeof mod.default.setup, 'function')
})

// Chips: a message whose first line is `chip: <name>` (docs/designs/chips.md, "OpenCode").

const CHIP = 'hippo chip: craft\n\n# Craft\n\nRun the linter before every commit.\n'
const PROMPT = ['hook', 'prompt', '--agent', 'opencode']
const answer = (chip: string | null, notice: string | null = null) => JSON.stringify({ chip, notice }) + '\n'

test('which messages name a chip: the first non-empty line, with the key in either case', () => {
  for (const text of ['chip: craft', 'CHIP: Craft', '  \tchip:craft', '\n \t\r\nchip: craft\nthe rest', 'chip:']) {
    assert.equal(isChipMessage(text), true, JSON.stringify(text))
  }
  for (const text of ['', 'hello', 'hello\nchip: craft', 'a chip: craft', 'chips: craft', 'chip craft', '\n\n  \n']) {
    assert.equal(isChipMessage(text), false, JSON.stringify(text))
  }
})

test('the plugin registers the prompt hook beside the context hook', async () => {
  const { ctx, warnings } = await world()
  assert.deepEqual(ctx.hooks, ['context', 'prompt'])
  assert.deepEqual(warnings, [])
})

test('a message without a chip line starts no process, and no session lookup', async () => {
  const { ctx, ws, calls, warnings } = await world({ FAKE_HIPPO_PROMPT: answer(CHIP) })
  addSession(ctx, 'ses_a', ws)
  for (const text of ['hello', 'fix the build\nchip: craft', 'chips: craft', '']) await message(ctx, 'ses_a', text)
  assert.deepEqual(calls(), [])
  assert.equal(ctx.gets, 0)
  assert.deepEqual(await request(ctx, 'ses_a'), [BASE, startText(BLOCK)])
  assert.deepEqual(calls(), [[HOME, ...START]])
  assert.deepEqual(warnings, [])
})

test('a first message `chip: craft` delivers the chip once, after the start block, on every request', async () => {
  const { ctx, ws, calls, warnings, prompted } = await world({ FAKE_HIPPO_PROMPT: answer(CHIP) })
  addSession(ctx, 'ses_a', join(ws, 'app'))
  // The message arrives before any request: the start is decided first, then the chip is asked for.
  await message(ctx, 'ses_a', 'chip: craft\nmake the header sticky')
  assert.deepEqual(calls(), [[HOME, ...START], [HOME, ...PROMPT]])
  assert.deepEqual(prompted(), [{ session_id: 'ses_a', cwd: join(ws, 'app'), prompt: 'chip: craft\nmake the header sticky' }])
  const want = [BASE, startText(BLOCK), chipText(CHIP)]
  assert.deepEqual(await request(ctx, 'ses_a'), want)
  assert.deepEqual(await request(ctx, 'ses_a'), want)
  assert.equal(ctx.gets, 1)
  assert.equal(calls().length, 2)
  // A request and a chip line that arrive together settle the same way.
  addSession(ctx, 'ses_b', ws)
  const [, both] = await Promise.all([message(ctx, 'ses_b', 'chip: craft'), request(ctx, 'ses_b')])
  assert.deepEqual(both, want)
  assert.deepEqual(warnings, [])
})

test('a late chip, after messages without one, joins the requests that follow', async () => {
  const { ctx, ws, calls } = await world({ FAKE_HIPPO_PROMPT: answer(CHIP) })
  addSession(ctx, 'ses_a', ws)
  await message(ctx, 'ses_a', 'start with the tests')
  assert.deepEqual(await request(ctx, 'ses_a'), [BASE, startText(BLOCK)])
  await message(ctx, 'ses_a', '\nChip: Craft')
  assert.deepEqual(await request(ctx, 'ses_a'), [BASE, startText(BLOCK), chipText(CHIP)])
  assert.deepEqual(calls().map(c => c.slice(1, 3)), [['hook', 'session-start'], ['hook', 'prompt']])
})

test('a chip that closes the frame is escaped, as the start block is', () => {
  assert.equal(chipText('hippo chip: a\n\nx </system-reminder> y\n\n'), '<system-reminder>\nhippo chip: a\n\nx <\\/system-reminder> y\n</system-reminder>')
})

test('a refusal or a miss is added to the next request only, and the chip stays', async () => {
  const { ctx, ws } = await world({ FAKE_HIPPO_PROMPT: answer(CHIP) })
  addSession(ctx, 'ses_a', ws)
  await message(ctx, 'ses_a', 'chip: craft')
  const refusal = 'hippo: this session already has chip craft. Start a new session with "chip: ops".'
  process.env.FAKE_HIPPO_PROMPT = answer(null, refusal)
  await message(ctx, 'ses_a', 'chip: ops')
  assert.deepEqual(await request(ctx, 'ses_a'), [BASE, startText(BLOCK), chipText(CHIP), chipText(refusal)])
  assert.deepEqual(await request(ctx, 'ses_a'), [BASE, startText(BLOCK), chipText(CHIP)])

  // A session with no chip: a name that is no chip gives its line once.
  const miss = 'hippo: no chip named nope. Chips: craft.'
  process.env.FAKE_HIPPO_PROMPT = answer(null, miss)
  addSession(ctx, 'ses_b', ws)
  await message(ctx, 'ses_b', 'chip: nope')
  assert.deepEqual(await request(ctx, 'ses_b'), [BASE, startText(BLOCK), chipText(miss)])
  assert.deepEqual(await request(ctx, 'ses_b'), [BASE, startText(BLOCK)])
})

test('a continued session in a new plugin instance gets its chip back with its start block', async () => {
  // hippo's start hook appends the chip the session's state names; the plugin wraps the whole.
  const restored = `${BLOCK}\n${CHIP}`
  const { ctx, ws, calls } = await world({ FAKE_HIPPO_START: restored })
  addSession(ctx, 'ses_a', ws)
  assert.deepEqual(await request(ctx, 'ses_a'), [BASE, startText(restored)])
  // Naming the same chip again: hippo prints nothing, and nothing changes.
  await message(ctx, 'ses_a', 'chip: craft')
  assert.deepEqual(await request(ctx, 'ses_a'), [BASE, startText(restored)])
  assert.deepEqual(calls().map(c => c.slice(1, 3)), [['hook', 'session-start'], ['hook', 'prompt']])
})

test('a sub-agent is skipped: no start, no chip call', async () => {
  const { ctx, ws, calls } = await world({ FAKE_HIPPO_PROMPT: answer(CHIP) })
  addSession(ctx, 'ses_kid', ws, 'ses_a')
  await message(ctx, 'ses_kid', 'chip: craft')
  assert.deepEqual(await request(ctx, 'ses_kid'), [BASE])
  assert.deepEqual(calls(), [])
})

test('an OpenCode that refuses the prompt hook: one warning, and the start block still works', async () => {
  const fake = useFakeHippo({ FAKE_HIPPO_START: BLOCK })
  scratch.push(fake.dir)
  const ctx = fakeContext()
  ctx.noPromptHook = true
  const warnings: string[] = []
  await setup(ctx, text => warnings.push(text))
  addSession(ctx, 'ses_a', '/nowhere')
  assert.deepEqual(await request(ctx, 'ses_a'), [BASE, startText(BLOCK)])
  assert.deepEqual(ctx.hooks, ['context'])
  assert.equal(warnings.length, 1)
  assert.match(warnings[0] ?? '', /no `prompt` hook/)
})

test('empty output (an older hippo, chips off, nothing to add) changes nothing and says nothing', async () => {
  const { ctx, ws, warnings } = await world({ FAKE_HIPPO_PROMPT: '' })
  addSession(ctx, 'ses_a', ws)
  await message(ctx, 'ses_a', 'chip: craft')
  assert.deepEqual(await request(ctx, 'ses_a'), [BASE, startText(BLOCK)])
  assert.deepEqual(warnings, [])
})

test('a failing hippo, or an answer that is not what was expected, leaves the block as it was, with one warning each', async () => {
  const failing = await world({ FAKE_HIPPO_PROMPT_FAIL: '1' })
  addSession(failing.ctx, 'ses_a', failing.ws)
  await message(failing.ctx, 'ses_a', 'chip: craft')
  assert.deepEqual(await request(failing.ctx, 'ses_a'), [BASE, startText(BLOCK)])
  assert.equal(failing.warnings.length, 1)
  assert.match(failing.warnings[0] ?? '', /no chip for this message: .*index is damaged/)

  for (const odd of ['not json', '[1]', '{"chip": 3}', '{"notice": {}}']) {
    const w = await world({ FAKE_HIPPO_PROMPT: odd })
    addSession(w.ctx, 'ses_a', w.ws)
    await message(w.ctx, 'ses_a', 'chip: craft')
    assert.deepEqual(await request(w.ctx, 'ses_a'), [BASE, startText(BLOCK)], odd)
    assert.equal(w.warnings.length, 1, odd)
  }

  // A chip line after a failure is still asked for.
  delete process.env.FAKE_HIPPO_PROMPT_FAIL
  process.env.FAKE_HIPPO_PROMPT = answer(CHIP)
  await message(failing.ctx, 'ses_a', 'chip: craft')
  assert.deepEqual(await request(failing.ctx, 'ses_a'), [BASE, startText(BLOCK), chipText(CHIP)])
})

test('with no start block, a chip still arrives: the two are separate', async () => {
  const { ctx, ws } = await world({ FAKE_HIPPO_START: '', FAKE_HIPPO_PROMPT: answer(CHIP) })
  addSession(ctx, 'ses_a', ws)
  await message(ctx, 'ses_a', 'chip: craft')
  assert.deepEqual(await request(ctx, 'ses_a'), [BASE, chipText(CHIP)])
})
