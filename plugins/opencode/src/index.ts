/**
 * opencode-plugin-hippo: hippo for OpenCode. A top-level OpenCode session in
 * hippo's workspace gets hippo's start block in its system prompt, and the
 * model gets two read-only tools, `hippo_ask` and `hippo_day`, and, while
 * the person has a chips folder, a third, `hippo_chip`. A message whose first
 * line is `chip: <name>` names a chip for the session. The plugin only runs
 * the `hippo` binary; its one read of hippo's files is whether the chips
 * folder exists, and it sends nothing anywhere. Designs:
 * docs/designs/opencode-plugin.md and docs/designs/chips.md in the hippo
 * repository.
 */

import { readConfig } from './config.ts'
import { addGuard } from './guard.ts'
import { chipsOn } from './hippo.ts'
import type { Context, Plugin } from './opencode.ts'
import { addStartBlock, type Warn } from './start-block.ts'
import { hippoTools } from './tools.ts'

/** Set up the plugin in `ctx`; `warn` is where problems are reported. */
export async function setup(ctx: Context, warn: Warn = message => console.warn(message)): Promise<void> {
  const { config, issues } = readConfig(ctx.options)
  for (const issue of issues) warn(`hippo: option ${issue}`)
  await addStartBlock(ctx, config, warn)
  if (config.guard) await addGuard(ctx, config, warn)
  if (config.tools) {
    // Checked once, here: the callback below must be synchronous.
    const tools = hippoTools(config, chipsOn())
    await ctx.tool.transform(editor => {
      for (const tool of tools) editor.add(tool)
    })
  }
}

const plugin: Plugin = { id: 'hippo', setup: ctx => setup(ctx) }

export default plugin
