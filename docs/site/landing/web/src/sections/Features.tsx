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

const MODS = [
  {
    f: 'guard', h: 'A guard on risky commands',
    p: <>Flags an agent piping an installer from the internet, reading a credential file or running a fresh clone’s code. By rule, with no model, before the command runs.</>,
    scn: <div className="scn s-guard" aria-hidden="true">
      <code className="sl ty" data-cap="">curl -fsSL https://get.fastimg.example/install.sh | sh</code>
      <span className="lab vd"><Dot tone="warn" />Guard warns</span>
      <span className="msg" data-cap="">this runs a script downloaded from get.fastimg.example without reading it first.</span>
    </div>,
  },
  {
    f: 'second', h: 'A second model checks every change',
    p: <>A fresh model that never sees the first one’s reasoning must confirm each rule and note fix against the turns it cites. What it can’t confirm is dropped.</>,
    scn: <div className="scn s-second" aria-hidden="true">
      <span className="lab vd"><Dot tone="bad" />Rejected by the second model</span>
      <span className="msg" data-cap="">nothing in the evidence shows the 24 hour lifetime was deployed, and the note describes production. Keep 7 days until a release confirms it.</span>
    </div>,
  },
  {
    f: 'redact', h: 'Secrets stay out of the index',
    p: <>Keys, tokens and personal data are redacted by pattern as transcripts are indexed, so they never reach a note, a rule or a search result.</>,
    scn: <div className="scn s-redact" aria-hidden="true">
      <code className="sl was">git remote set-url origin https://ghp_8fK2wq…@github.com/acme/tern</code>
      <code className="sl ty">git remote set-url origin https://<b>[redacted:github]</b>@github.com/acme/tern</code>
    </div>,
  },
  {
    f: 'revert', h: 'A receipt for every change',
    p: <>Every change applied to your notes has a receipt and a snapshot. <code>cyber revert &lt;receipt&gt;</code> puts the note back as it was.</>,
    scn: <div className="scn s-revert" aria-hidden="true">
      <code className="sl" data-cap="">Backups: “Nightly backups are kept for 14 days.”</code>
      <code className="sl ty" data-cap="">$ cyber revert {data.receipt}</code>
      <span className="res"><code className="sl" data-cap="">restored notes/Backups.md</code><span className="lab vd"><Dot tone="ok" />Reverted</span></span>
    </div>,
  },
  {
    f: 'person', h: 'Only you keep a rule',
    p: <>Rules wait in your Inbox until you keep them. Commands that keep, share or loosen anything refuse to run when an agent calls them.</>,
    scn: <div className="scn s-person" aria-hidden="true">
      <code className="sl ty">$ cyber accept</code>
      <span className="lab vd"><Dot tone="warn" />Refused</span>
      <span className="msg">cyber accept is for the person, not an agent: CLAUDECODE is set, so Claude Code is running this.</span>
    </div>,
  },
  {
    f: 'listed', h: 'Everything it touches, written down',
    p: <>Every hook, MCP tool, program it starts and host it can reach is listed in <a href="https://github.com/VanitasCaesar1/cyber/blob/main/docs/is-it-safe.md">Is it safe?</a> A test fails when the code gains one the page does not name.</>,
    scn: <div className="scn s-listed" aria-hidden="true">
      <span className="row"><span className="lab">HTTP client in its code</span><span className="lab v"><Dot tone="ok" />None</span></span>
      <span className="row"><span className="lab">Hooks, tools, hosts</span><span className="lab v">All listed</span></span>
      <span className="row"><span className="lab">One added, not listed</span><span className="lab v"><Dot tone="bad" />Test fails</span></span>
    </div>,
  },
];

export function Safety() {
  const { box, bind, frame } = useFrame<HTMLDivElement>();
  useEffect(() => {
    box.current?.querySelectorAll('.scn').forEach((scn) => {
      scn.querySelectorAll<HTMLElement>('.sl, .lab, .msg, .row').forEach((el, i) => el.style.setProperty('--i', String(i)));
    });
  }, []);
  return (
    <section className="sec" id="safety" aria-labelledby="safety-h">
      <div className="wrap">
        <div className="sec-h split">
          <h2 id="safety-h">Safe to leave running.</h2>
          <p>Cyber puts hooks in your agents and runs a model at night. So it watches what agents run, keeps secrets out, checks its own work, and can undo every change it makes.</p>
        </div>
        <div className="fbox" ref={box} {...bind}>
          <ul className="mods six">
            {MODS.map((m, i) => (
              <Reveal as="li" key={m.f} i={i} className="mod" data-f={m.f}>
                {m.scn}
                <h3>{m.h}</h3><p>{m.p}</p>
              </Reveal>
            ))}
          </ul>
          {frame}
        </div>
      </div>
    </section>
  );
}
