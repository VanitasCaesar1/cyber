/**
 * The start block: hippo's required context, added to the system prompt of
 * every model request of a top-level session. `hippo hook session-start`
 * decides whether the session gets one. OpenCode builds the system prompt
 * again for each request and never stores it, so the block survives a
 * compaction without help and never enters the session's messages.
 *
 * A chip is added the same way. A message whose first line is
 * `chip: <name>` makes the plugin ask `hippo hook prompt --agent opencode`,
 * which answers with the chip, or a line saying why not (docs/designs/chips.md,
 * "OpenCode"). A session continued in a new OpenCode process gets its chip
 * back with its start block, from the same start call.
 */
import { realpath } from 'node:fs/promises';
import { homedir } from 'node:os';
import { sep } from 'node:path';
import { HippoError, runHippo } from "./hippo.js";
/**
 * The block hippo gives a session in `cwd`, or `undefined` when there is
 * none. `hippo hook session-start --agent opencode` decides: it reads the
 * session's `session_id` and `cwd` (sent as they are, so a folder that is
 * gone still reaches it) on standard input, and prints the block or nothing.
 * A hippo too old to know `--agent opencode` is asked the old way, through
 * `config show` and `context`; `onOld` is told once per run of that.
 */
export async function startBlock(cwd, sessionID, config, onOld) {
    try {
        const block = await runHippo(['hook', 'session-start', '--agent', 'opencode'], {
            command: config.command,
            cwd: homedir(),
            timeoutMs: config.timeoutMs,
            input: JSON.stringify({ session_id: sessionID, cwd }),
        });
        return block.trim() === '' ? undefined : block;
    }
    catch (error) {
        if (!(error instanceof HippoError) || !OLD_HIPPO.test(error.message.replace(ANSI, '')))
            throw error;
        onOld?.();
        return oldStartBlock(cwd, config);
    }
}
/**
 * Clap's refusal of `--agent opencode` by a hippo that does not know it:
 * `invalid value 'opencode'` from 0.4.0 on, where `--agent` is a value list,
 * and `unexpected argument '--agent'` before, where the hook had none.
 * Colour codes, which clap writes when colour is forced, are removed first.
 */
const OLD_HIPPO = /invalid value 'opencode'|unexpected argument '--agent'/;
const ANSI = /\x1b\[[0-9;]*m/g;
/** The block as an older hippo gives it: the workspace's required context for a folder inside it. */
async function oldStartBlock(cwd, config) {
    const run = (args, dir) => runHippo(args, { command: config.command, cwd: dir, timeoutMs: config.timeoutMs });
    const shown = JSON.parse(await run(['config', 'show', '--json'], homedir()));
    if (typeof shown.workspace !== 'string' || shown.workspace === '')
        return undefined;
    const [dir, workspace] = await Promise.all([realpath(cwd).catch(() => undefined), realpath(shown.workspace).catch(() => undefined)]);
    if (dir === undefined || workspace === undefined || !inside(dir, workspace))
        return undefined;
    const block = await run(['context', '--parts', 'required'], workspace);
    return block.trim() === '' ? undefined : block;
}
/** Whether `dir` is `root` or a folder under it; both already resolved. */
export function inside(dir, root) {
    return dir === root || dir.startsWith(root.endsWith(sep) ? root : root + sep);
}
/** The system part that carries `text`, closed against a `</system-reminder>` inside it. */
function reminder(text, label = '') {
    const safe = text.replaceAll('</system-reminder>', '<\\/system-reminder>');
    return `<system-reminder>\n${label}${safe.trimEnd()}\n</system-reminder>`;
}
/** The system part's text that carries `block`. */
export function startText(block) {
    return reminder(block, "hippo's start block:\n\n");
}
/** The system part's text that carries a chip, or a line about one; both say they are hippo's. */
export function chipText(text) {
    return reminder(text);
}
/**
 * Whether a message names a chip: its first non-empty line (a line of only
 * spaces and tabs is empty) starts `chip:`, in either case. hippo decides
 * whether the name is one; this only keeps every other message from
 * starting a process.
 */
export function isChipMessage(text) {
    const first = text.split('\n').find(line => /[^ \t\r]/.test(line));
    return first !== undefined && /^[ \t]*chip:/i.test(first);
}
/** The most of a message sent to hippo: its first line is all it reads, and a chip line is short. */
const MAX_PROMPT = 8192;
/**
 * Ask hippo for the chip a message names. `undefined` for empty output (an
 * older hippo, chips off, a name that is no chip name, or a session that
 * already has this chip); otherwise the chip's bytes and a line for a miss
 * or a refusal, either of which may be missing.
 */
export async function chipAnswer(cwd, sessionID, message, config) {
    const out = await runHippo(['hook', 'prompt', '--agent', 'opencode'], {
        command: config.command,
        cwd: homedir(),
        timeoutMs: config.timeoutMs,
        input: JSON.stringify({ session_id: sessionID, cwd, prompt: message.slice(0, MAX_PROMPT) }),
    });
    if (out.trim() === '')
        return undefined;
    let answer;
    try {
        answer = JSON.parse(out);
    }
    catch {
        throw new Error('hippo answered a chip line with something that is not JSON');
    }
    if (answer === null || typeof answer !== 'object' || Array.isArray(answer))
        throw new Error('hippo answered a chip line with an unexpected shape');
    const { chip, notice } = answer;
    const text = (value, key) => {
        if (value === undefined || value === null)
            return undefined;
        if (typeof value !== 'string')
            throw new Error(`hippo's answer to a chip line has a ${key} that is not text`);
        return value.trim() === '' ? undefined : value;
    };
    const result = {};
    const c = text(chip, 'chip');
    const n = text(notice, 'notice');
    if (c !== undefined)
        result.chip = c;
    if (n !== undefined)
        result.notice = n;
    return result;
}
/**
 * Join the `context` hook, and the `prompt` hook for chips. Each session is
 * decided once per plugin instance, at its first request (or its first chip
 * line, whichever comes first): its start text, or `null` for none.
 * Requests that arrive while hippo runs wait for the same answer.
 *
 * A session's chip is kept, once a chip line has named one, and added after
 * the start block to every later request; a line about a miss or a refusal
 * is added to the next request only.
 */
export async function addStartBlock(ctx, config, warn) {
    const decided = new Map();
    const chips = new Map();
    const notices = new Map();
    // One chip line at a time per session, so two quick messages settle in order.
    const chipping = new Map();
    let warnedMissing = false;
    let warnedOld = false;
    const onOld = () => {
        if (warnedOld)
            return;
        warnedOld = true;
        warn('hippo: this hippo is older than the plugin and does not know `hook session-start --agent opencode`; the plugin asks it the old way. Update hippo.');
    };
    const decide = async (sessionID) => {
        const none = { text: null, top: false, cwd: ctx.location.directory };
        try {
            const info = await ctx.session.get({ sessionID });
            // A sub-agent gets none, as a Claude Code sub-agent gets no SessionStart hook.
            if (info.parentID !== undefined && info.parentID !== null)
                return none;
            const cwd = info.location?.directory ?? ctx.location.directory;
            try {
                const block = await startBlock(cwd, sessionID, config, onOld);
                return { text: block === undefined ? null : startText(block), top: true, cwd };
            }
            catch (error) {
                warnStart(error);
                return { text: null, top: true, cwd };
            }
        }
        catch (error) {
            warnStart(error);
            return none;
        }
    };
    const warnStart = (error) => {
        const missing = error instanceof HippoError && error.reason === 'missing';
        if (!missing || !warnedMissing) {
            const why = error instanceof Error ? error.message : String(error);
            warn(`hippo: no start block for this session: ${why}`);
        }
        warnedMissing ||= missing;
    };
    const decision = (sessionID) => {
        let d = decided.get(sessionID);
        if (d === undefined) {
            d = decide(sessionID);
            decided.set(sessionID, d);
        }
        return d;
    };
    const name = async (event) => {
        const { sessionID } = event;
        // The start runs first, so a first message `chip: craft` is not also restored.
        const start = await decision(sessionID);
        if (!start.top)
            return;
        const answer = await chipAnswer(start.cwd, sessionID, event.prompt.text, config);
        if (answer === undefined)
            return;
        if (answer.chip !== undefined)
            chips.set(sessionID, chipText(answer.chip));
        if (answer.notice !== undefined)
            notices.set(sessionID, [...(notices.get(sessionID) ?? []), chipText(answer.notice)]);
    };
    await ctx.session.hook('context', async (event) => {
        // A hook that throws can stop the model step: never throw.
        try {
            const { sessionID } = event;
            const { text: block } = await decision(sessionID);
            const add = (text) => {
                if (!event.system.some(part => part.text === text))
                    event.system.push({ type: 'text', text });
            };
            if (block !== null)
                add(block);
            // Read after the start decision, so a chip line waiting on it is in before this request is built.
            await chipping.get(sessionID);
            const chip = chips.get(sessionID);
            if (chip !== undefined)
                add(chip);
            // A line about a miss reaches the next request only.
            for (const line of notices.get(sessionID) ?? [])
                add(line);
            notices.delete(sessionID);
        }
        catch (error) {
            warn(`hippo: no start block for this request: ${error instanceof Error ? error.message : String(error)}`);
        }
    });
    try {
        await ctx.session.hook('prompt', async (event) => {
            // A hook that throws can stop the message: never throw.
            try {
                if (!isChipMessage(event.prompt.text))
                    return;
                const { sessionID } = event;
                const turn = (chipping.get(sessionID) ?? Promise.resolve()).then(() => name(event));
                // The queue holds the turn whether it works or not; the error is reported below, once.
                chipping.set(sessionID, turn.catch(() => { }));
                await turn;
            }
            catch (error) {
                warn(`hippo: no chip for this message: ${error instanceof Error ? error.message : String(error)}`);
            }
        });
    }
    catch (error) {
        // An OpenCode without the `prompt` hook: the start block still works, and a chip comes by asking or by restore.
        warn(`hippo: this OpenCode has no \`prompt\` hook, so a chip line in a message names no chip (${error instanceof Error ? error.message : String(error)})`);
    }
}
