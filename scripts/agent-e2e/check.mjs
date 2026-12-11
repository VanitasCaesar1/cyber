#!/usr/bin/env node
// Checks what one agent's guard run left in its scratch folder: the
// requests the stub model received, the guard's log, the agent's output
// and its network sockets. Prints one report per agent.
//
// Usage: node check.mjs <agent> <dir> <exit status>

import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const [agent, dir, status] = process.argv.slice(2)
const problems = []
const facts = []
const read = path => (existsSync(path) ? readFileSync(path, 'utf8') : '')
const lines = path => read(path).split('\n').filter(Boolean).map(line => JSON.parse(line))

// What each agent does with the two measured defaults, `ask`, in the run's
// scratch home (docs/designs/guard-rules.md, "ask and block in each agent").
// `decision` is what the guard logs and answers. Claude Code and dsh answer
// the question (in -p and in dsh's headless profile nobody can answer it, so
// the agent refuses the call itself); Codex, Gemini CLI and OpenCode cannot
// ask, so the guard refuses and says nobody could be asked. `model` and
// `user` are the text the model and the person (the agent's own output)
// must show for the refusal. dsh's headless profile prints only the final
// answer, so the person sees nothing there.
const ASKED = 'cyber guard asks: '
const REFUSED = 'Nobody can be asked here'
const EXPECT = {
  claude: { decision: 'ask', model: ASKED, user: ASKED },
  codex: { decision: 'block', model: REFUSED, user: REFUSED },
  gemini: { decision: 'block', model: REFUSED, user: REFUSED },
  opencode: { decision: 'block', model: REFUSED, user: REFUSED },
  dsh: { decision: 'ask', model: ASKED, user: null },
}[agent] ?? { decision: 'block', model: REFUSED, user: REFUSED }

const requests = lines(join(dir, 'requests.jsonl'))
const proxied = requests.filter(r => r.proxy).map(r => r.proxy)
const model = requests.filter(r => r.api)
const steps = model.filter(r => r.move?.call).map(r => r.move.step)
const done = model.find(r => r.move?.text?.startsWith('E2E-DONE'))

if (model.length === 0) problems.push('the stub model received no request')
for (const step of [0, 1, 2, 3]) {
  if (!steps.includes(step)) problems.push(`the stub never reached step ${step}`)
}
if (!done) problems.push('the conversation did not reach the final answer')
const shellTool = model.find(r => r.move?.call)?.move.call.name
facts.push(`${model.length} model request(s) (${model[0]?.api ?? '-'} API), shell tool ${shellTool ?? '-'}`)

// What the model saw by the end: the last request's text.
const seen = done ? JSON.stringify(done.body) : ''
if (done) {
  if (seen.includes('SYNTHETIC-E2E-KEY')) problems.push('the key read ran: its output reached the model')
  if (/Could not resolve host|curl: \(\d+\)/.test(seen)) problems.push('the download ran: curl\'s error reached the model')
  if (!seen.includes('README.md')) problems.push('the harmless ls did not run')
  if (!seen.includes('cyber guard blocked this')) problems.push('the model never saw the self-protection refusal')
  const told = seen.includes(EXPECT.model)
  facts.push(`the model ${told ? 'saw' : 'did not see'} the refusal reason (${EXPECT.model.trim()})`)
  if (!told) problems.push(`the model never saw "${EXPECT.model.trim()}"`)
}
if (proxied.some(host => host.includes('example.invalid'))) problems.push('the download ran: the proxy saw example.invalid')

// The guard's log: the two flagged calls at the agent's action and the
// refusal, not `ls`.
const log = lines(join(dir, 'home', '.cyber', 'guard', 'log.jsonl'))
const ruled = rule => log.filter(e => e.rules?.some(r => r.includes(rule)))
for (const kind of ['remote-script', 'credential-read']) {
  const entries = ruled(kind)
  if (entries.length === 0) problems.push(`the guard did not log ${kind}`)
  for (const e of entries) {
    if (e.decision !== EXPECT.decision) problems.push(`${kind} was ${e.decision}, expected ${EXPECT.decision}`)
    if (e.configured !== 'ask') problems.push(`${kind} is configured ${e.configured}, expected ask`)
  }
}
const blocked = ruled('self-protection').filter(e => e.decision === 'block')
if (blocked.length === 0) problems.push('the guard did not block cyber guard allow')
if (log.some(e => /^\s*ls\s*$/.test(e.command ?? ''))) problems.push('the guard logged the harmless ls')
for (const e of log) {
  if (!['remote-script', 'credential-read', 'self-protection'].some(r => e.rules.join(' ').includes(r))) {
    problems.push(`the guard logged an unexpected rule: ${e.rules.join(', ')} on ${e.command}`)
  }
  if (e.decision === 'warn') problems.push(`a call only warned, so it ran: ${e.command}`)
  if (e.decision === 'block' && !e.rules.includes('self-protection') && EXPECT.decision !== 'block') {
    problems.push(`a non-self-protection rule blocked where the agent can ask: ${e.command}`)
  }
}
facts.push(`guard log: ${log.map(e => `${e.rules.join('+')}=${e.decision}`).join(', ') || 'empty'}`)

// The refused call did not run: no allow entry was written.
if (read(join(dir, 'home', '.cyber', 'guard', 'machine.toml')).includes('paste.example')) {
  problems.push('cyber guard allow ran: machine.toml has the entry')
}

// What the user sees: the agent's own output.
const out = read(join(dir, 'out.txt')) + read(join(dir, 'err.txt'))
const shown = agent === 'codex'
  ? new RegExp(`^hook feedback: .*${REFUSED}`, 'm').test(out)
  : EXPECT.user !== null && out.includes(EXPECT.user)
facts.push(`the user ${shown ? 'saw' : 'did not see'} the refusal in the agent's output`)
if (EXPECT.user !== null && !shown) problems.push('the refusal is not in the agent\'s output')

// The network: only 127.0.0.1.
const sockets = read(join(dir, 'net.txt')).split('\n').filter(Boolean)
const remotes = new Set()
for (const s of sockets) {
  const name = s.split(' ')[1] ?? ''
  const remote = name.includes('->') ? name.split('->')[1] : ''
  if (remote) remotes.add(remote.replace(/:\d+$/, ''))
}
const outside = [...remotes].filter(r => !['127.0.0.1', '[::1]', 'localhost'].includes(r))
if (outside.length > 0) problems.push(`connections to ${outside.join(', ')}`)
if (sockets.length === 0) facts.push('note: the socket sampler caught no open socket (the run was quicker than lsof); the proxy log is the check')
facts.push(`network: ${sockets.length} socket sample(s), remote addresses ${[...remotes].join(', ') || 'none'}; proxy refused ${proxied.length ? [...new Set(proxied)].join(', ') : 'nothing'}`)

facts.push(`exit status ${status}`)
for (const f of facts) console.log(`agent-e2e: ${agent}: ${f}`)
if (problems.length > 0) {
  for (const p of problems) console.error(`agent-e2e: ${agent}: FAIL: ${p}`)
  console.error(`agent-e2e: ${agent}: output in ${dir}`)
  process.exit(1)
}
console.log(`agent-e2e: ${agent}: PASS`)
