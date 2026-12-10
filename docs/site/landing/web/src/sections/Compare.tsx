// The comparison, led by the one question that sets Cyber apart: is a note
// checked against what happened? Four verdict tiles answer it; the
// descriptive rows follow as a table; and what nobody has measured is said
// once, for Cyber too. Tiles and dots come in with Motion when in view, and
// one set of corner brackets marks Cyber's tile and follows the pointer.
import { motion, useReducedMotion } from 'motion/react';
import { Bk, Dot, Reveal, useFrame, useMounted, useSeen } from '../lib';

type Who = { name: string; href?: string; src?: string; us?: boolean };
const WHO: Who[] = [
  { name: 'Cyber', us: true },
  { name: 'Built-in agent memory' },
  { name: 'claude-mem', href: 'https://github.com/thedotmack/claude-mem', src: 'per its README' },
  { name: 'Basic Memory', href: 'https://github.com/basicmachines-co/basic-memory', src: 'per its README' },
];
const VERDICT: { word: string; tone: 'ok' | 'bad' | 'off'; why?: string }[] = [
  { word: 'Yes', tone: 'ok', why: 'A second model with a fresh context must confirm each change against the turns it cites.' },
  { word: 'No', tone: 'bad', why: 'Kept as you or the agent wrote it.' },
  { word: 'Not described', tone: 'off', why: 'Its README describes no such check.' },
  { word: 'Not its aim', tone: 'off', why: 'It keeps what you and the AI write in Markdown.' },
];
const ROWS: [string, string[]][] = [
  ['Who writes it', ['Drafted each night from the transcripts. You keep or dismiss each rule.', 'You, or the agent when it decides to.', 'An observer agent, from each session’s tool activity.', 'You and the AI, in the same Markdown files.']],
  ['Shared between agents', ['One notes folder. Six agents start from it; any MCP client can ask for it.', 'Each agent has its own file and format.', 'Several agents.', 'Any MCP client.']],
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
  // Tiles on screen at load, or on a page opened on a fragment, never hide.
  const [grid, seen, atLoad] = useSeen<HTMLUListElement>('0px 0px -15% 0px');
  const anim = mounted && !reduce && !atLoad;
  // The brackets rest on Cyber's tile and follow the pointer to the others.
  const { box, bind, frame } = useFrame<HTMLDivElement>('Cyber', !anim || seen);
  return (
    <section className="sec" id="compare" aria-labelledby="compare-h">
      <div className="wrap">
        <div className="sec-h">
          <h2 id="compare-h">Memory that is checked, not just kept.</h2>
          <p>Four ways an agent can remember. One question sets them apart: does anything check a note against what actually happened? Where nobody has measured something, this says so, Cyber included.</p>
        </div>
        <div className="vgrid">
        <p className="lab q-l" id="q-checked">Checked against what happened?</p>
        <div className="fbox" ref={box} {...bind}>
        <ul className="verdicts" ref={grid} aria-labelledby="q-checked">
          {WHO.map((w, i) => {
            const v = VERDICT[i];
            const body = (
              <>
                <Name w={w} />
                <span className={`vw ${v.tone}`}>{anim ? (
                  <motion.i className={`dot ${v.tone === 'off' ? 'off' : v.tone}`} aria-hidden="true" initial={{ scale: 0 }} animate={seen ? { scale: 1 } : { scale: 0 }} transition={{ type: 'spring', stiffness: 600, damping: 22, delay: 0.25 + i * 0.09 }} />
                ) : <Dot tone={v.tone} />}{v.word}</span>
                {v.why ? <span className="vwhy">{v.why}</span> : null}
              </>
            );
            const cls = `vt${w.us ? ' us br' : ''}`;
            // Before hydration the tile draws its own brackets; then the frame does.
            const bk = w.us && !mounted ? <Bk /> : null;
            return anim ? (
              <motion.li key={w.name} className={cls} data-f={w.name} initial={{ opacity: 0, y: 14 }} animate={seen ? { opacity: 1, y: 0 } : { opacity: 0, y: 14 }} transition={{ duration: 0.42, ease: [0.2, 0.8, 0.2, 1], delay: i * 0.07 }}>
                {bk}
                {body}
              </motion.li>
            ) : (
              <li key={w.name} className={cls} data-f={w.name}>
                {bk}
                {body}
              </li>
            );
          })}
        </ul>
        {frame}
        </div>
        </div>
        <Reveal className="tbl" tabIndex={0} role="region" aria-labelledby="compare-h">
          <table>
            <colgroup><col className="c-l" /><col /><col /><col /><col /></colgroup>
            <thead>
              <tr><th scope="col"><span className="vh">What</span></th>{WHO.map((w) => <th key={w.name} scope="col" className={w.us ? 'us' : undefined}><Name w={w} /></th>)}</tr>
            </thead>
            <tbody>
              {ROWS.map(([q, cells]) => (
                <tr key={q}><th scope="row">{q}</th>{cells.map((c, i) => <td key={i} className={i === 0 ? 'us' : undefined}>{c}</td>)}</tr>
              ))}
            </tbody>
          </table>
        </Reveal>
        <p className="unmeasured"><span className="lab">Shown to make agents better</span><span>Not measured, for any of them, Cyber included. <code>cyber stats repeats</code> counts how often you repeat yourself, on your own history.</span></p>
      </div>
    </section>
  );
}
