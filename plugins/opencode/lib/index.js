/**
 * opencode-plugin-cyber: cyber for OpenCode. A top-level OpenCode session in
 * cyber's workspace gets cyber's start block in its system prompt, and the
 * model gets two read-only tools, `cyber_ask` and `cyber_day`, and, while
 * the person has a chips folder, a third, `cyber_chip`. A message whose first
 * line is `chip: <name>` names a chip for the session. The plugin only runs
 * the `cyber` binary; its one read of cyber's files is whether the chips
 * folder exists, and it sends nothing anywhere. Designs:
 * docs/designs/opencode-plugin.md and docs/designs/chips.md in the cyber
 * repository.
 */
import { readConfig } from "./config.js";
import { addGuard } from "./guard.js";
import { chipsOn } from "./cyber.js";
import { addStartBlock } from "./start-block.js";
import { cyberTools } from "./tools.js";
/** Set up the plugin in `ctx`; `warn` is where problems are reported. */
export async function setup(ctx, warn = message => console.warn(message)) {
    const { config, issues } = readConfig(ctx.options);
    for (const issue of issues)
        warn(`cyber: option ${issue}`);
    await addStartBlock(ctx, config, warn);
    if (config.guard)
        await addGuard(ctx, config, warn);
    if (config.tools) {
        // Checked once, here: the callback below must be synchronous.
        const tools = cyberTools(config, chipsOn());
        await ctx.tool.transform(editor => {
            for (const tool of tools)
                editor.add(tool);
        });
    }
}
const plugin = { id: 'cyber', setup: ctx => setup(ctx) };
export default plugin;
