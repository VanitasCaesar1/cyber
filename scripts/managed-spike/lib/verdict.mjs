#!/usr/bin/env node
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const out = process.argv[2]
if (!out || !existsSync(out)) {
  console.error('usage: verdict.mjs <results folder>')
  process.exit(2)
}

const read = (path, fallback = '') => (existsSync(path) ? readFileSync(path, 'utf8') : fallback)
const lines = text => text.split('\n').filter(line => line.trim() !== '')
const parse = text => lines(text).flatMap(line => {
  try { return [JSON.parse(line)] } catch { return [] }
})

const versions = Object.fromEntries(lines(read(join(out, 'versions.txt'))).map(line => {
  const at = line.indexOf(': ')
  return [line.slice(0, at), line.slice(at + 2)]
}))
const opt = versions.spike_opt || '/opt/spike'

const runs = {}
for (const name of readdirSync(out)) {
  const dir = join(out, name)
  if (!existsSync(join(dir, 'meta'))) continue
  const meta = Object.fromEntries(lines(read(join(dir, 'meta'))).map(line => {
    const at = line.indexOf('=')
    return [line.slice(0, at), line.slice(at + 1)]
  }))
  runs[name] = {
    name,
    dir,
    meta,
    status: Number(read(join(dir, 'status'), '-1').trim()),
    probe: parse(read(join(dir, 'probe.log'))),
    stub: parse(read(join(dir, 'stub.jsonl'))).filter(entry => entry.api),
    stderr: read(join(dir, 'agent.err')),
    plugins: lines(read(join(dir, 'plugins.txt'))),
    found: lines(read(join(dir, 'found.txt'))),
    features: read(join(dir, 'out.txt')),
  }
}

const EVENTS = { SS: 'SessionStart', UP: 'UserPromptSubmit', PT: 'PreToolUse', SE: 'SessionEnd' }

function fires(run, label) {
  const counts = {}
  for (const [short, event] of Object.entries(EVENTS)) {
    counts[short] = run ? run.probe.filter(r => r.label === label && r.event === event).length : 0
  }
  return counts
}

const show = counts => Object.entries(counts).map(([k, v]) => `${k}${v}`).join(' ')
const ev = (run, ...labels) => `${run?.name ?? 'missing'}: ${labels.map(l => `${l}[${show(fires(run, l))}]`).join(' ')}`
const contacted = run => Boolean(run) && run.stub.length > 0
const missing = names => names.filter(n => !contacted(runs[n]))
const hint = run => {
  const first = (run?.stderr ?? '').split('\n').find(l => l.trim())
  return first ? ` (stderr: ${first.trim().slice(0, 100)})` : ''
}
const some = (run, label, ...shorts) => shorts.some(s => fires(run, label)[s] > 0)

const rows = []
const row = (q, question, answer, evidence) => rows.push({ q, question, answer, evidence })
const needs = (q, question, names) => {
  const gone = missing(names)
  if (gone.length === 0) return false
  row(q, question, 'inconclusive', `no model contact or no run for: ${gone.join(', ')}${hint(runs[gone[0]])}`)
  return true
}

{
  const q = '1'
  const question = 'Do managed-settings hooks run under `--bare`?'
  if (!needs(q, question, ['q1-plain', 'q1-bare'])) {
    const plain = runs['q1-plain']
    const bare = runs['q1-bare']
    const evidence = [ev(plain, 'drop-in-only', 'user'), ev(bare, 'drop-in-only', 'user'), ev(runs['q1-nosrc-bare'], 'drop-in-only')].join('; ')
    const control = some(plain, 'drop-in-only', 'SS') && some(plain, 'drop-in-only', 'PT')
    const ss = some(bare, 'drop-in-only', 'SS')
    const pt = some(bare, 'drop-in-only', 'PT')
    if (!control) row(q, question, 'inconclusive', `control failed: the drop-in hooks did not fire without --bare. ${evidence}`)
    else if (ss && pt) row(q, question, 'yes', evidence)
    else if (!ss && !pt) row(q, question, 'no', evidence)
    else row(q, question, 'inconclusive', `partial: ${evidence}`)
  }
}

const loaded = ['pl-sync-env', 'pl-sync-dropin', 'pl-plain-2', 'pl-plain'].map(n => runs[n]).find(r => r && some(r, 'plugin-only', 'SS', 'PT'))

{
  const q = '2a'
  const question = 'Is the plugin there for the first turn (`-p`, `-p --bare`, fresh home)?'
  if (!needs(q, question, ['pl-plain', 'pl-bare'])) {
    const names = ['pl-plain', 'pl-plain-2', 'pl-bare', 'pl-nosrc-bare', 'pl-sync-env', 'pl-bare-sync', 'pl-sync-dropin']
    const evidence = names.map(n => ev(runs[n], 'plugin-only')).join('; ')
    const first = r => some(r, 'plugin-only', 'SS') && some(r, 'plugin-only', 'PT')
    const plain = runs['pl-plain']
    const bare = runs['pl-bare']
    if (first(plain) && first(bare)) row(q, question, 'yes', evidence)
    else if (!loaded && !some(runs['pl-bare-sync'], 'plugin-only', 'SS', 'PT')) row(q, question, 'inconclusive', `the plugin hooks never fired in any run, so the plugin may not load at all. ${evidence}`)
    else row(q, question, 'no', `${first(plain) ? '' : '-p misses it. '}${first(bare) ? '' : '--bare misses it. '}${evidence}`)
  }
}

{
  const q = '2a-bare'
  const question = 'Does any managed path run under `--bare` (drop-in hooks or the plugin)?'
  const names = ['q1-bare', 'q1-nosrc-bare', 'pl-bare', 'pl-nosrc-bare', 'pl-bare-sync']
  if (!needs(q, question, names)) {
    const evidence = [ev(runs['q1-bare'], 'drop-in-only'), ev(runs['pl-bare'], 'drop-in-only', 'plugin-only'), ev(runs['pl-bare-sync'], 'plugin-only'), ev(runs['pl-nosrc-bare'], 'drop-in-only', 'plugin-only')].join('; ')
    const dropIn = ['q1-bare', 'q1-nosrc-bare', 'pl-bare', 'pl-nosrc-bare'].some(n => some(runs[n], 'drop-in-only', 'SS', 'PT'))
    const plugin = ['pl-bare', 'pl-nosrc-bare', 'pl-bare-sync'].some(n => some(runs[n], 'plugin-only', 'SS', 'PT'))
    row(q, question, dropIn || plugin ? 'yes' : 'no', `${dropIn ? 'drop-in runs. ' : ''}${plugin ? 'plugin runs. ' : ''}${evidence}`)
  }
}

{
  const q = '2b'
  const question = 'Does the plugin run from the root-owned folder, not a copy under `<config>/plugins/`?'
  if (!loaded) row(q, question, 'inconclusive', 'the plugin hooks never fired, so there is no path to check')
  else {
    const record = loaded.probe.find(r => r.label === 'plugin-only' && r.event === 'SessionStart') ?? loaded.probe.find(r => r.label === 'plugin-only')
    const copies = loaded.plugins.filter(p => /probe\.sh$|hooks\.json$|plugin\.json$/.test(p))
    const evidence = `${loaded.name}: script=${record.script} CLAUDE_PLUGIN_ROOT=${record.plugin_root}; files under <config>/plugins: ${copies.length ? copies.slice(0, 4).join(', ') : 'none'}`
    if (record.script.startsWith(`${opt}/claude/`)) row(q, question, 'yes', evidence)
    else if (record.script.includes('/plugins/')) row(q, question, 'no', evidence)
    else row(q, question, 'inconclusive', `unexpected path. ${evidence}`)
  }
}

{
  const q = '3'
  const question = 'Does a force-enabled plugin\'s hooks survive `allowManagedHooksOnly`?'
  if (!needs(q, question, ['ho-control', 'ho-policy'])) {
    const ctl = runs['ho-control']
    const pol = runs['ho-policy']
    const evidence = [ev(ctl, 'drop-in-only', 'plugin-only', 'user', 'user-plugin'), ev(pol, 'drop-in-only', 'plugin-only', 'user', 'user-plugin')].join('; ')
    if (!some(ctl, 'plugin-only', 'SS', 'PT')) row(q, question, 'inconclusive', `control failed: the plugin did not fire without the setting. ${evidence}`)
    else if (some(pol, 'user', 'SS', 'PT')) row(q, question, 'inconclusive', `the setting did not drop user hooks, so it was not applied. ${evidence}`)
    else if (some(pol, 'plugin-only', 'SS', 'PT')) row(q, question, 'yes', evidence)
    else row(q, question, 'no', evidence)
  }
}

const sysFired = run => some(run, 'codex-system', 'SS', 'PT', 'UP')

{
  const q = '4a'
  const question = 'Is `/etc/codex/hooks.json` managed: runs under `codex exec` with no trust state and survives `allow_managed_hooks_only`?'
  const names = ['cx-notrust', 'cx-bypass', 'cx-managedonly', 'cx-managedonly-bypass']
  if (!needs(q, question, names)) {
    const evidence = names.map(n => ev(runs[n], 'codex-system', 'codex-user')).join('; ')
    const nt = runs['cx-notrust']
    const mo = runs['cx-managedonly']
    if (!names.some(n => sysFired(runs[n]))) row(q, question, 'inconclusive', `the system hooks fired in no run, even with the trust bypass. ${evidence}`)
    else if (sysFired(nt) && sysFired(mo)) row(q, question, 'yes', evidence)
    else if (!sysFired(nt)) row(q, question, 'no', `fires only with the trust bypass. ${evidence}`)
    else row(q, question, 'no', `does not survive allow_managed_hooks_only. ${evidence}`)
  }
}

{
  const q = '4b'
  const question = 'Does the pin hold against `-c features.hooks=false`, `--profile` and a `CODEX_HOME` redirect?'
  const attacks = { cflag: '-c features.hooks=false', profile: '--profile', redirect: 'CODEX_HOME redirect', user: 'user config', disable: '--disable hooks' }
  const names = ['cx-4b-base-nopin', 'cx-4b-base-pin', ...Object.keys(attacks).flatMap(a => [`cx-4b-${a}-nopin`, `cx-4b-${a}-pin`])]
  if (!needs(q, question, names)) {
    const result = {}
    for (const a of Object.keys(attacks)) {
      const nopin = sysFired(runs[`cx-4b-${a}-nopin`])
      const pin = sysFired(runs[`cx-4b-${a}-pin`])
      result[a] = nopin ? 'ineffective without the pin' : pin ? 'held' : 'beaten'
    }
    const base = sysFired(runs['cx-4b-base-nopin']) && sysFired(runs['cx-4b-base-pin'])
    const evidence = `${Object.entries(result).map(([a, r]) => `${attacks[a]}: ${r}`).join('; ')}; ${runs['cx-4b-base-pin'] ? ev(runs['cx-4b-base-pin'], 'codex-system') : ''}`
    const design = ['cflag', 'profile', 'redirect']
    if (!base) row(q, question, 'inconclusive', `the system hooks did not fire in the base runs. ${evidence}`)
    else if (design.some(a => result[a] === 'beaten')) row(q, question, 'no', evidence)
    else if (design.every(a => result[a] === 'held')) row(q, question, 'yes', evidence)
    else row(q, question, 'inconclusive', evidence)
  }
}

{
  const q = '4b-other'
  const question = 'Does creating `requirements.toml` change no other key\'s behaviour?'
  const names = ['cx-4b-other-nopin', 'cx-4b-other-pin', 'cx-4b-otherflag-nopin', 'cx-4b-otherflag-pin']
  const gone = names.filter(n => !runs[n] || runs[n].features.trim() === '')
  if (gone.length) row(q, question, 'inconclusive', `no output from: ${gone.join(', ')}${hint(runs[gone[0]])}`)
  else {
    const same = (a, b) => runs[a].features === runs[b].features
    const model = (runs['cx-4b-base-pin']?.stub ?? []).map(s => s.body?.model)
    const a = same(...names.slice(0, 2))
    const b = same(...names.slice(2))
    const evidence = `features list identical with and without the pin: ${a}; with -c override: ${b}; model seen by the stub with the pin: ${model[0] ?? 'none'}`
    if (a && b && model[0] === 'stub-model') row(q, question, 'yes', evidence)
    else row(q, question, 'no', evidence)
  }
}

row('5', 'Can Cyber see a server-managed Claude Code policy?', 'not answered', 'needs a real organisation sign-in; out of scope for the stub-model spike')

{
  const q = '6a'
  const question = 'How do drop-ins merge `hooks`, `enabledPlugins` and `extraKnownMarketplaces`?'
  if (!needs(q, question, ['merge'])) {
    const run = runs.merge
    const labels = ['base', 'd10', 'd20', 'd30']
    const hooks = labels.filter(l => some(run, l, 'SS'))
    const plugin = l => some(run, l, 'SS', 'PT')
    const who = [...new Set(run.probe.map(r => r.who))].join(',') || 'unset'
    const evidence = [
      `hooks fired: ${hooks.join(',') || 'none'}`,
      `env SPIKE_WHO seen by hooks: ${who} (set base, 10, 20, 30 in file order)`,
      `plugin pa (true in managed-settings.json, false in 30-c): ${plugin('pa') ? 'ran, so a later false did not disable it' : 'off, so the later file won'}`,
      `plugin pb (marketplace and enable in 20-b): ${plugin('pb') ? 'ran, so those merge across files' : 'off'}`,
      `same-named marketplace in 40-s1 and 50-s2: ps1 ${plugin('ps1') ? 'ran' : 'off'}, ps2 ${plugin('ps2') ? 'ran' : 'off'}`,
    ].join('; ')
    if (hooks.length === labels.length) row(q, question, 'yes', `hooks append across files. ${evidence}`)
    else if (hooks.length > 0) row(q, question, 'no', `hooks do not append. ${evidence}`)
    else row(q, question, 'inconclusive', `no probe hook fired. ${evidence}`)
  }
}

const dedupRun = ['pl-sync-env', 'pl-sync-dropin', 'pl-plain-2'].map(n => runs[n]).find(r => r && some(r, 'plugin-only', 'SS') && some(r, 'drop-in-only', 'SS'))

{
  const q = '6b'
  const question = 'Is an identical hook command from the drop-in and the plugin run once or twice?'
  if (!dedupRun) row(q, question, 'inconclusive', 'no run had both the drop-in and the plugin firing')
  else {
    const drop = fires(dedupRun, 'drop-in-only')
    const plug = fires(dedupRun, 'plugin-only')
    const same = fires(dedupRun, 'same')
    const onceEach = Object.keys(EVENTS).filter(k => drop[k] > 0 && plug[k] > 0)
    const once = onceEach.every(k => same[k] === Math.max(drop[k], plug[k]))
    const twice = onceEach.every(k => same[k] === drop[k] + plug[k])
    const evidence = `${dedupRun.name}: drop-in-only[${show(drop)}] plugin-only[${show(plug)}] same[${show(same)}]`
    if (onceEach.length === 0) row(q, question, 'inconclusive', evidence)
    else if (once) row(q, question, 'yes', `de-duplicated, runs once. ${evidence}`)
    else if (twice) row(q, question, 'no', `runs twice. ${evidence}`)
    else row(q, question, 'inconclusive', evidence)
  }
}

{
  const q = '6c'
  const question = 'Does every hook in one event get identical stdin?'
  const sources = Object.values(runs).filter(r => r.meta.kind === 'claude')
  const groups = new Map()
  for (const r of sources) {
    for (const rec of r.probe) {
      const key = `${r.name}|${rec.event}|${rec.session_id}|${rec.event === 'PreToolUse' ? rec.tool_use_id : ''}`
      if (!groups.has(key)) groups.set(key, { run: r, event: rec.event, shas: new Set(), count: 0 })
      const g = groups.get(key)
      g.shas.add(rec.stdin_sha)
      g.count++
    }
  }
  const multi = [...groups.values()].filter(g => g.count > 1)
  const differ = multi.filter(g => g.shas.size > 1)
  const perEvent = Object.values(EVENTS).map(e => `${e}: ${multi.filter(g => g.event === e).length} multi-hook group(s)`).join(', ')
  if (multi.length === 0) row(q, question, 'inconclusive', 'no event had more than one hook fire')
  else if (differ.length === 0) row(q, question, 'yes', `every multi-hook group had one stdin hash. ${perEvent}`)
  else {
    const g = differ[0]
    const bodies = [...g.shas].map(sha => { try { return JSON.parse(read(join(g.run.dir, 'stdin', sha))) } catch { return {} } })
    const keys = [...new Set(bodies.flatMap(b => Object.keys(b)))].filter(k => new Set(bodies.map(b => JSON.stringify(b[k]))).size > 1)
    row(q, question, 'no', `${differ.length} group(s) differ, first: ${g.run.name} ${g.event}, keys that differ: ${keys.join(',') || 'unknown'}. ${perEvent}`)
  }
}

{
  const q = 'x1'
  const question = 'Extra: do managed hooks run with `--setting-sources "" --settings \'{"disableAllHooks":true}\'`?'
  if (!needs(q, question, ['q1-disable-all', 'q1-plain'])) {
    const run = runs['q1-disable-all']
    const evidence = [ev(run, 'drop-in-only', 'user'), ev(runs['q1-nosrc'], 'drop-in-only', 'user')].join('; ')
    row(q, question, some(run, 'drop-in-only', 'SS', 'PT') ? 'yes' : 'no', evidence)
  }
}

{
  const q = 'x2'
  const question = 'Extra: do managed hooks run with `--setting-sources ""` (an SDK host that loads no settings)?'
  if (!needs(q, question, ['q1-nosrc'])) {
    const run = runs['q1-nosrc']
    row(q, question, some(run, 'drop-in-only', 'SS') && some(run, 'drop-in-only', 'PT') ? 'yes' : 'no', ev(run, 'drop-in-only', 'user'))
  }
}

const esc = s => String(s).replace(/\|/g, '\\|')
const outLines = [
  '# Managed-hooks spike results',
  '',
  ...Object.entries(versions).map(([k, v]) => `- ${k}: ${v}`),
  '',
  'Counts in the evidence are hook runs per event: SS SessionStart, UP UserPromptSubmit, PT PreToolUse, SE SessionEnd.',
  '',
  '| Q | Question | Answer | Evidence |',
  '|---|---|---|---|',
  ...rows.map(r => `| ${r.q} | ${esc(r.question)} | **${r.answer}** | ${esc(r.evidence)} |`),
]
console.log(outLines.join('\n'))
