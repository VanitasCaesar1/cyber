/**
 * dsh-plugin-cyber: cyber for DeepSeek Harness (dsh). A new dsh session in
 * cyber's workspace starts with cyber's start block, and the model gets two
 * read-only tools, `cyber_ask` and `cyber_day`. The plugin only runs the
 * `cyber` binary; it reads nothing of cyber's itself and sends nothing
 * anywhere. Design: docs/designs/dsh-plugin.md in the cyber repository.
 */

import { Config, validate } from './config.ts'
import type { Context } from './dsh.ts'
import { addGuard } from './guard.ts'
import { addStartBlock, projection } from './start-block.ts'
import { cyberTools } from './tools.ts'

export { Config }

/** The Cordis plugin name. */
export const name = 'cyber'

/** The dsh services the plugin uses. */
export const inject = ['agents', 'tools', 'sessionProjections', 'workingDirectory']

export async function apply(ctx: Context, input?: Partial<Config>): Promise<void> {
  // Cordis validates through `Config` before `apply`; validate again for a
  // caller that does not, such as a test.
  const checked = validate(input)
  if (checked.issues) throw new TypeError(checked.issues.map(issue => issue.message).join('; '))
  const config = checked.value
  if (config.tools) for (const tool of cyberTools(config)) ctx.tools.register(tool)
  if (config.guard) addGuard(ctx, config)
  const handle = ctx.sessionProjections.register(projection)
  addStartBlock(ctx, config, handle)
  await handle
}
