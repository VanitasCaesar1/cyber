import { motion, useReducedMotion } from 'motion/react';
import { Dot, useFrame, useMounted, useSeen } from '../lib';

type Tone = 'ok' | 'bad' | 'warn' | 'off';
type Who = { name: string; href?: string; src?: string; us?: boolean };
const WHO: Who[] = [
  { name: 'Cyber', us: true },
  { name: 'Built-in memory', src: 'CLAUDE.md, AGENTS.md' },
  { name: 'claude-mem', href: 'https://github.com/thedotmack/claude-mem', src: 'per its README' },
  { name: 'Basic Memory', href: 'https://github.com/basicmachines-co/basic-memory', src: 'per its README' },
];

type Cell = [Tone, string, string?];
const ROWS: { q: string; big?: boolean; cells: Cell[] }[] = [
  {
    q: 'Checked against what happened', big: true,
    cells: [
      ['ok', 'Yes', 'A second model with a fresh context confirms each change against the turns it cites.'],
      ['bad', 'No', 'Kept as you or the agent wrote it.'],
      ['off', 'Not described', 'Rule suggestions wait for your approval; notes are not checked.'],
      ['off', 'Not its aim', 'It keeps what you and the AI write.'],
    ],
  },
  {
    q: 'Who writes it',
    cells: [
      ['ok', 'Drafted nightly, kept by you', 'From the transcripts; you keep or dismiss each rule.'],
      ['off', 'You, or the agent', 'Claude Code’s auto memory writes during the session.'],
      ['off', 'An observer agent', 'From each session’s tool activity.'],
      ['off', 'You and the AI', 'In the same Markdown files.'],
    ],
  },
  {
    q: 'Shared between agents',
    cells: [
      ['ok', 'One notes folder', 'Six agents start with it; any MCP client can ask for it.'],
      ['bad', 'Per agent', 'Each agent has its own file and format.'],
      ['ok', 'Many agents', 'Start context is the current agent’s by default.'],
      ['ok', 'Any MCP client', 'One Markdown store for all of them.'],
    ],
  },
  {
    q: 'Undo one change',
    cells: [
      ['ok', 'cyber revert', 'Every applied change has a receipt and a snapshot.'],
      ['off', 'Edit the file', 'No revert command described.'],
      ['off', 'For dismissed rules', 'Not described for notes.'],
      ['off', 'Cloud snapshots', 'Locally, roll your own.'],
    ],
  },
  {
    q: 'Secrets kept out',
    cells: [
      ['ok', 'Redacted on ingest', 'Keys, tokens and personal data, by pattern, before indexing.'],
      ['off', 'Not described', ''],
      ['ok', 'Private blocks', '<private> text is removed before storage.'],
      ['off', 'Not described', ''],
    ],
  },
  {
    q: 'Leaves the machine by default',
    cells: [
      ['ok', 'Nothing from its code', 'The night pass runs your own model command, claude -p by default.'],
      ['ok', 'Files stay local', 'Claude Code’s memory is machine-local.'],
      ['warn', 'Usage analytics', 'Anonymous analytics are on by default; sync is opt-in.'],
      ['ok', 'Notes stay local', 'Telemetry on cloud promotions can be turned off.'],
    ],
  },
  {
    q: 'Model that writes it',
    cells: [
      ['off', 'Your agent login', 'One pass a night, on your own account.'],
      ['off', 'Your plan', 'During the session.'],
      ['off', 'Its service or your key', 'Its observer, OpenRouter, Gemini or your Anthropic plan.'],
      ['off', 'None', 'No model writes memories by itself.'],
    ],
  },
  {
    q: 'Shown to make agents better',
    cells: [
      ['off', 'Not measured yet', 'Reports on real use come after 1.0. cyber stats repeats counts your own repeats.'],
      ['off', 'Not measured', ''],
      ['off', 'Not measured', ''],
      ['off', 'Not measured', ''],
    ],
  },
  {
    q: 'Licence',
    cells: [['ok', 'MIT'], ['off', 'Part of each agent'], ['off', 'Apache-2.0'], ['off', 'AGPL-3.0']],
  },
];

function Name({ w }: { w: Who }) {
  return (
    <span className="who-n">
      {w.href ? <a href={w.href}>{w.name}</a> : w.name}
      {w.src ? <small>{w.src}</small> : null}
    </span>
  );
}

export function Compare() {
  const mounted = useMounted();
  const reduce = useReducedMotion();
  const [tbl, seen, atLoad] = useSeen<HTMLTableElement>('0px 0px -15% 0px');
  const anim = mounted && !reduce && !atLoad;
  const { box, bind, frame } = useFrame<HTMLDivElement>();
  return (
    <section className="sec" id="compare" aria-labelledby="compare-h">
      <div className="wrap">
        <div className="sec-h split">
          <h2 id="compare-h">Memory that is checked, not just kept.</h2>
          <p>Four ways a coding agent can remember, side by side. Where a project’s own README says nothing, this says “not described”. Read on 12 December 2026.</p>
        </div>
        <div className="mx fbox" ref={box} {...bind}>
          <div className="mx-s" tabIndex={0} role="region" aria-labelledby="compare-h">
            <table ref={tbl}>
              <colgroup><col className="c-l" /><col className="c-us" /><col /><col /><col /></colgroup>
              <thead>
                <tr><th scope="col"><span className="vh">Question</span></th>{WHO.map((w) => <th key={w.name} scope="col" className={w.us ? 'us' : undefined}><Name w={w} /></th>)}</tr>
              </thead>
              <tbody>
                {ROWS.map((r, ri) => (
                  <tr key={r.q} data-f={`r${ri}`} className={r.big ? 'big' : undefined}>
                    <th scope="row">{r.q}</th>
                    {r.cells.map(([tone, word, why], ci) => (
                      <td key={ci} className={ci === 0 ? 'us' : undefined}>
                        <span className={`cw ${tone}`}>
                          {anim ? (
                            <motion.i className={`dot ${tone}`} aria-hidden="true" initial={{ scale: 0 }} animate={seen ? { scale: 1 } : { scale: 0 }} transition={{ type: 'spring', stiffness: 600, damping: 22, delay: 0.15 + ri * 0.06 + ci * 0.04 }} />
                          ) : <Dot tone={tone} />}
                          {word}
                        </span>
                        {why ? <span className="cy">{why}</span> : null}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {frame}
        </div>
      </div>
    </section>
  );
}
