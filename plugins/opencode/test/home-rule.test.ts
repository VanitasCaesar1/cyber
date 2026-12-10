/**
 * The home rule's table, `fixtures/rename/home-rule.json`
 * (docs/designs/rename.md, The home), which the engine, the shell hook and
 * every plugin run. Each case builds a person's home folder under a scratch
 * `$HOME`, so the real ~/.hippo and ~/.cyber are never read or written, and
 * checks the folder the rule picks, why, and that the plugin reads its
 * `bin-path` and its guard's fail mode from that folder.
 */

import { strict as assert } from 'node:assert'
import { chmodSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { test } from 'node:test'

import { failMode } from '../src/guard.ts'
import { resolveCommand, resolveHome } from '../src/hippo.ts'

const TABLE = new URL('../../../fixtures/rename/home-rule.json', import.meta.url)

interface Case {
  name: string
  cyber_home: string | null
  hippo_home: string | null
  hippo: string
  cyber: string
  home: string
  rule: string
}

/** Builds `folder` in the state a case names; `other` is what a link points to. */
function build(folder: string, state: string, other: string): void {
  const touch = (rel: string) => {
    mkdirSync(dirname(join(folder, rel)), { recursive: true })
    writeFileSync(join(folder, rel), 'x')
  }
  switch (state) {
    case 'absent':
      break
    case 'empty':
      mkdirSync(folder, { recursive: true })
      break
    case 'chips':
      mkdirSync(join(folder, 'chips'), { recursive: true })
      break
    case 'index':
      touch('index.sqlite')
      break
    case 'guard-check':
      touch('guard/compiled.json')
      mkdirSync(join(folder, 'accepted'), { recursive: true })
      break
    case 'machine':
      touch('guard/machine.toml')
      break
    case 'config':
      touch('config.toml')
      break
    case 'link-to-cyber':
      symlinkSync(other, folder)
      break
    default:
      throw new Error(`unknown folder state ${state}`)
  }
}

test('the home rule table holds: the folder, the bin-path and the guard fail mode', () => {
  const table = JSON.parse(readFileSync(TABLE, 'utf8')) as { cases: Case[] }
  assert.ok(table.cases.length > 30, 'the table is the proof; it shrank')
  for (const c of table.cases) {
    const user = mkdtempSync(join(tmpdir(), 'plugin-home-rule-'))
    try {
      build(join(user, '.cyber'), c.cyber, join(user, '.hippo'))
      build(join(user, '.hippo'), c.hippo, '.cyber')
      const at = (value: string | null) => (value === null ? undefined : value.replace('$HOME', user))
      const env: NodeJS.ProcessEnv = { CYBER_HOME: at(c.cyber_home), HIPPO_HOME: at(c.hippo_home), PATH: join(user, 'none') }
      const want = at(c.home) as string

      const chosen = resolveHome(env, user)
      assert.deepEqual(chosen, { path: want, rule: c.rule }, c.name)

      // The binary comes from `bin-path` in that home, and in no other.
      mkdirSync(want, { recursive: true })
      const bin = join(user, 'the-binary')
      writeFileSync(bin, '#!/bin/sh\n')
      chmodSync(bin, 0o755)
      writeFileSync(join(want, 'bin-path'), `${bin}\n`)
      assert.equal(resolveCommand('hippo', env, user), bin, `${c.name}: bin-path`)

      // The guard's fail mode comes from that home's compiled rules.
      assert.equal(failMode(env, user), 'open', `${c.name}: fail mode before`)
      mkdirSync(join(want, 'guard'), { recursive: true })
      writeFileSync(join(want, 'guard', 'compiled.json'), JSON.stringify({ fail: 'closed' }))
      assert.equal(failMode(env, user), 'closed', `${c.name}: fail mode`)
    } finally {
      rmSync(user, { recursive: true, force: true })
    }
  }
})

test('asking the rule writes nothing', () => {
  const user = mkdtempSync(join(tmpdir(), 'plugin-home-rule-'))
  try {
    assert.deepEqual(resolveHome({}, user), { path: join(user, '.cyber'), rule: 'new-install' })
    assert.equal(resolveCommand('hippo', { PATH: join(user, 'none') }, user), 'hippo')
    assert.equal(failMode({}, user), 'open')
    assert.deepEqual(readdirSyncOf(user), [])
  } finally {
    rmSync(user, { recursive: true, force: true })
  }
})

function readdirSyncOf(dir: string): string[] {
  return (readdirSync(dir) as string[]).sort()
}
