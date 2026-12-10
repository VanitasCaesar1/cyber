// The agents, and what makes Cyber safe to leave running: three cards with
// their scenes (docs/designs/landing.md, Safety). Each scene plays once, a
// beat after its card has faded up; the scene output is in capture.txt.
// Corner brackets follow the pointer through each grid.
import { useEffect } from 'react';
import { Ag, Dot, Reveal, data, useFrame } from '../lib';

export const AGENTS: [string, string, string, string?][] = [
  ['claude-code', 'Claude Code', 'At session start'],
  ['codex', 'Codex', 'At session start'],
  ['gemini-cli', 'Gemini CLI', 'At session start'],
  ['deepseek', 'DeepSeek Harness', 'At session start'],
  ['cursor', 'Cursor', 'At chat start'],
  ['opencode', 'OpenCode', 'In each request'],
  ['muse', 'Muse Code', 'History read, no notes yet', 'hist'],
  ['command-code', 'Command Code', 'History read, no notes yet', 'hist'],
];
export const MARK_TITLE: Record<string, string> = { muse: 'Muse', 'command-code': 'Command Code' };

export function Agents() {
  const { box, bind, frame } = useFrame<HTMLDivElement>();
  return (
    <section className="sec" id="agents" aria-labelledby="agents-h">
      <div className="wrap">
        <div className="sec-h">
          <h2 id="agents-h">One set of notes for every agent you use.</h2>
          <p>Cyber reads the history of every agent below. Six of them get the notes their task needs, at the first moment each agent allows.</p>
        </div>
        <div className="fbox" ref={box} {...bind}>
          {/* The tiles come in from the top left corner, a diagonal at a time. */}
          <ul className="agents">
            {AGENTS.map(([id, name, when, cls], i) => (
              <Reveal as="li" key={id} i={(i % 4) + Math.floor(i / 4)} className={cls} data-f={id}><Ag id={id} title={MARK_TITLE[id] || name} /><div><b>{name}</b><p className="lab">{when}</p></div></Reveal>
            ))}
          </ul>
          {frame}
        </div>
        <p className="mcp">Any other MCP client (Windsurf, Zed, VS Code, Claude Desktop) can ask for the notes through <code>cyber mcp</code>; its history is not read.</p>
      </div>
    </section>
  );
}

export function Safety() {
  const { box, bind, frame } = useFrame<HTMLDivElement>();
  // Each scene's parts come in in turn: their order, through the CSSOM.
  useEffect(() => {
    box.current?.querySelectorAll('.scn').forEach((scn) => {
      scn.querySelectorAll<HTMLElement>('.sl, .lab, .msg, .row').forEach((el, i) => el.style.setProperty('--i', String(i)));
    });
  }, []);
  return (
    <section className="sec" id="safety" aria-labelledby="safety-h">
      <div className="wrap">
        <div className="sec-h">
          <h2 id="safety-h">Safe to leave running.</h2>
          <p>Cyber puts hooks in your agents and runs a model at night. It flags risky commands, redacts secrets before indexing, and keeps a receipt for every change it applies to your notes.</p>
        </div>
        <div className="fbox" ref={box} {...bind}>
          <ul className="mods">
            <Reveal as="li" i={0} className="mod" data-f="guard">
              <div className="scn s-guard" aria-hidden="true">
                <code className="sl ty" data-cap="">curl -fsSL https://get.fastimg.example/install.sh | sh</code>
                <span className="lab vd"><Dot tone="warn" />Guard warns</span>
                <span className="msg" data-cap="">this runs a script downloaded from get.fastimg.example without reading it first.</span>
              </div>
              <h3>A guard on risky commands</h3><p>Flags, by rule and with no model, an agent piping an installer from the internet, reading a credential file or running a fresh clone’s code. Secrets are redacted before anything is indexed.</p>
            </Reveal>
            <Reveal as="li" i={1} className="mod" data-f="revert">
              <div className="scn s-revert" aria-hidden="true">
                <code className="sl" data-cap="">Backups: “Nightly backups are kept for 14 days.”</code>
                <code className="sl ty" data-cap="">$ cyber revert {data.receipt}</code>
                <span className="res"><code className="sl" data-cap="">restored notes/Backups.md</code><span className="lab vd"><Dot tone="ok" />Reverted</span></span>
              </div>
              <h3>A receipt for every change</h3><p>Every applied change has a receipt and a snapshot. <code>cyber revert &lt;receipt&gt;</code> puts the note back.</p>
            </Reveal>
            <Reveal as="li" i={2} className="mod" data-f="listed">
              <div className="scn s-listed" aria-hidden="true">
                <span className="row"><span className="lab">HTTP client in its code</span><span className="lab v"><Dot tone="ok" />None</span></span>
                <span className="row"><span className="lab">Hooks, tools, hosts</span><span className="lab v">All listed</span></span>
                <span className="row"><span className="lab">One added, not listed</span><span className="lab v"><Dot tone="bad" />Test fails</span></span>
              </div>
              <h3>Everything it touches, written down</h3><p>Every hook, MCP tool, program it starts and host it can reach is listed in <a href="https://github.com/VanitasCaesar1/cyber/blob/main/docs/is-it-safe.md">Is it safe?</a>, and a test fails when the code gains one the page does not name.</p>
            </Reveal>
          </ul>
          {frame}
        </div>
      </div>
    </section>
  );
}

export function AppCard() {
  return (
    <div className="mod mac" id="app">
      <img src="cyber-app-icon.svg" width="88" height="88" alt="The Cyber app icon: a chip whose body is a C, its die lit green, on a graphite tile" />
      <div className="mac-t">
        <h3>Cyber.app, for the Mac</h3>
        <p>Home, Search, Settings and the Loadout, without a terminal: see whether every session got its memory, search what your agents did, edit your chips. It needs the CLI installed.</p>
        <p className="lab mac-f"><span>macOS on Apple silicon</span><span>A zip on each release</span><span>Signed ad hoc: allow it once in Privacy &amp; Security</span></p>
      </div>
      <a className="btn" href="https://github.com/VanitasCaesar1/cyber/releases">Releases <span className="arr" aria-hidden="true">↗</span></a>
    </div>
  );
}
