// The hero: the headline, the install command, and the command console,
// which runs Cyber's own three commands on the demo project as a terminal
// would (docs/designs/landing.md, The command console). Every line in the
// console is in docs/site/landing/capture.txt.
import { Fragment, useEffect, useRef, useState } from 'react';
import { AnimatePresence, motion, useInView } from 'motion/react';
import panelsJson from '../panels.json';
import { Field } from './Field';
import { Ag, Bk, Cmd, P, V, useHero, useMounted, useStill } from '../lib';

type Line = { cls: string; text?: string; cmd?: string };
const PANELS: { id: string; name: string; lines: Line[] }[] = [
  { id: 'morning', name: 'view morning', lines: (panelsJson as any).morning },
  { id: 'brief', name: 'brief', lines: (panelsJson as any).brief },
  { id: 'incidents', name: 'incidents', lines: (panelsJson as any).incidents },
];

const cmdLen = (i: number) => PANELS[i].lines[0].cmd!.length;

function Console() {
  const mounted = useMounted();
  const still = useStill();
  const { paused, setPaused } = useHero();
  const term = useRef<HTMLElement>(null);
  const outs = useRef<HTMLDivElement>(null);
  const pres = useRef<(HTMLPreElement | null)[]>([]);
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const onScreen = useInView(term, { amount: 0.25 });
  const [sel, setSel] = useState(0);
  const [swap, setSwap] = useState<{ old: number; typed: boolean; moving: boolean } | null>(null);
  const [hover, setHover] = useState(false);
  const [hiddenDoc, setHiddenDoc] = useState(false);
  const selRef = useRef(0);
  const gen = useRef(0);
  const timer = useRef(0);
  const playing = useRef(false);
  const first = useRef(true);

  const sleep = (ms: number, my: number) => new Promise<boolean>((res) => {
    timer.current = window.setTimeout(() => res(my === gen.current), ms);
  });

  function whole() {
    const o = outs.current;
    o?.style.removeProperty('--s');
    o?.style.removeProperty('--oh');
    pres.current.forEach((p) => { p?.style.removeProperty('--n'); p?.style.removeProperty('--rev'); });
    setSwap(null);
  }
  function halt() { gen.current++; clearTimeout(timer.current); playing.current = false; whole(); }

  // Plays panel i: its command types under the shown panel's last row, its
  // rows arrive one by one and push the shown panel up and out, and it comes
  // to rest at the top; it holds, and the next one starts.
  async function play(i: number) {
    const my = ++gen.current;
    const old = selRef.current;
    const p = pres.current[i]!, o = outs.current!;
    const cs = getComputedStyle(p);
    const lh = parseFloat(cs.lineHeight) || 20;
    const pad = parseFloat(cs.paddingTop) || 0, padB = parseFloat(cs.paddingBottom) || 0;
    const h = o.clientHeight;
    const oh = old !== i ? pad + lh * PANELS[old].lines.length : 0;
    const rows = PANELS[i].lines.length;
    let s = 0, r = 1;
    const scroll = (to: number) => { s = Math.max(s, to); o.style.setProperty('--s', `${s}px`); };
    const show = () => { p.style.setProperty('--rev', `${pad + lh * r}px`); scroll(oh + pad + lh * r + padB - h); };
    o.style.setProperty('--oh', `${oh}px`);
    p.style.setProperty('--n', '0');
    show();
    selRef.current = i;
    setSel(i);
    setSwap({ old, typed: false, moving: false });
    // Movement eases only from the second frame, so the new panel doesn't
    // slide in from the top on the frame it appears.
    requestAnimationFrame(() => requestAnimationFrame(() => { if (my === gen.current) setSwap((w) => w && { ...w, moving: true }); }));
    if (!(await sleep(120, my))) return;
    for (let k = 1; k <= cmdLen(i); k++) {
      p.style.setProperty('--n', String(k));
      if (!(await sleep(14, my))) return;
    }
    setSwap((w) => w && { ...w, typed: true });
    for (r = 2; r <= rows; r++) {
      show();
      if (!(await sleep(32, my))) return;
    }
    if (s < oh) { scroll(oh); if (!(await sleep(240, my))) return; }
    whole();
    if (!(await sleep(6000, my))) return;
    play((i + 1) % PANELS.length);
  }

  useEffect(() => {
    if (!mounted) return;
    if (still || paused || !onScreen || hiddenDoc || hover) { halt(); return; }
    if (playing.current) return;
    playing.current = true;
    const my = ++gen.current;
    // Starting or resuming never blanks what is shown: it stays whole first.
    sleep(first.current ? 2400 : 4000, my).then((ok) => { if (ok) play((selRef.current + 1) % PANELS.length); });
    first.current = false;
  }, [mounted, still, paused, onScreen, hiddenDoc, hover]);

  useEffect(() => {
    const on = () => setHiddenDoc(document.hidden);
    document.addEventListener('visibilitychange', on);
    return () => { document.removeEventListener('visibilitychange', on); clearTimeout(timer.current); };
  }, []);

  // Choosing a tab, or focus in the console, stops the cycle (the APG
  // carousel); the button then reads Play.
  function stop() { setPaused(true); halt(); }
  function pick(i: number, focus: boolean) {
    stop();
    selRef.current = i;
    setSel(i);
    if (focus) tabRefs.current[i]?.focus();
  }
  function onKey(e: React.KeyboardEvent, i: number) {
    const n = PANELS.length;
    const to = e.key === 'ArrowRight' ? (i + 1) % n : e.key === 'ArrowLeft' ? (i - 1 + n) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1;
    if (to < 0) return;
    e.preventDefault();
    pick(to, true);
  }

  const tabbed = mounted;
  return (
    <figure
      ref={term} className={`term br${tabbed ? ' tabbed' : ''}`} aria-describedby="term-cap"
      onPointerEnter={() => setHover(true)} onPointerLeave={() => setHover(false)}
      onFocus={(e) => { if (!(e.target as HTMLElement).classList.contains('run') && !paused) stop(); }}
    >
      <Bk />
      <div className="head">
        <span className="lab nojs-l">Three commands on the demo project</span>
        <div className="ctabs" role="tablist" aria-label="Commands" hidden={!tabbed}>
          {PANELS.map((pn, i) => (
            <button key={pn.id} ref={(el) => { tabRefs.current[i] = el; }} type="button" role="tab" id={`ct-${pn.id}`} aria-controls={`o-${pn.id}`} aria-selected={sel === i} tabIndex={sel === i ? 0 : -1} onClick={() => pick(i, false)} onKeyDown={(e) => onKey(e, i)}>{pn.name}</button>
          ))}
        </div>
        <button type="button" className={`btn run${paused ? ' paused' : ''}`} hidden={!tabbed || still} aria-label={paused ? 'Play the commands' : 'Pause the commands'} onClick={() => setPaused(!paused)}>
          <span className="ps">Pause</span><span className="pl">Play</span>
        </button>
      </div>
      <div className={`outs${swap ? ' swapping' : ''}${swap?.moving ? ' moving' : ''}`} ref={outs}>
        {PANELS.map((pn, i) => {
          const cls = ['out'];
          if (sel === i) cls.push('sel');
          if (swap && sel === i) cls.push('typing');
          if (swap && sel === i && swap.typed) cls.push('typed');
          if (swap && swap.old === i && swap.old !== sel) cls.push('old');
          return (
            <pre key={pn.id} ref={(el) => { pres.current[i] = el; }} className={cls.join(' ')} id={`o-${pn.id}`} tabIndex={0} data-cap="" role={tabbed ? 'tabpanel' : undefined} aria-labelledby={tabbed ? `ct-${pn.id}` : undefined}>
              {pn.lines.map((l, j) => (
                <Fragment key={j}>
                  {j > 0 ? '\n' : null}
                  {l.cls === 'c'
                    ? <span className="ln c"><span className="p">$ </span><span className="ty">{l.cmd}</span></span>
                    : <span className={l.cls ? `ln ${l.cls}` : 'ln'}>{l.text}</span>}
                </Fragment>
              ))}
            </pre>
          );
        })}
      </div>
      <figcaption id="term-cap" className="cap-v">Cyber’s own output on the synthetic demo project, shortened. Not real usage.</figcaption>
    </figure>
  );
}

const WORDS = ['Every agent', 'Codex', 'Gemini CLI', 'Cursor', 'OpenCode', 'Every agent'];

function Rot() {
  const mounted = useMounted();
  const still = useStill();
  const [i, setI] = useState(0);
  useEffect(() => {
    if (!mounted || still) return;
    let k = 0;
    let t = 0;
    const next = () => {
      k += 1;
      setI(k);
      if (k < WORDS.length - 1) t = window.setTimeout(next, 1050);
    };
    t = window.setTimeout(next, 1900);
    return () => clearTimeout(t);
  }, [mounted, still]);
  const w = WORDS[i];
  if (!mounted || still) return <><span className="rot all" aria-hidden="true"><span className="rw">Every agent</span></span><span className="vh">Every agent</span></>;
  return (
    <>
      <motion.span className={`rot${i === 0 || i === WORDS.length - 1 ? ' all' : ''}`} aria-hidden="true" layout transition={{ duration: 0.32, ease: [0.2, 0.8, 0.2, 1] }}>
        <AnimatePresence mode="wait" initial={false}>
          <motion.span key={`${i}-${w}`} className="rw" initial={{ y: '0.3em', opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: '-0.25em', opacity: 0, transition: { duration: 0.14, ease: [0.4, 0, 1, 1] } }} transition={{ duration: 0.26, ease: [0.2, 0.8, 0.2, 1] }}>{w}</motion.span>
        </AnimatePresence>
      </motion.span>
      <span className="vh">Every agent</span>
    </>
  );
}

const WITH: [string, string][] = [['claude-code', 'Claude Code'], ['codex', 'Codex'], ['gemini-cli', 'Gemini CLI'], ['cursor', 'Cursor'], ['opencode', 'OpenCode'], ['deepseek', 'DeepSeek Harness']];

const FACTS: [string, string][] = [
  ['8', 'agents whose history it reads'],
  ['6', 'agents that start with your rules'],
  ['2', 'models: one drafts, one checks'],
  ['0', 'HTTP clients in its own code'],
];

export function Hero() {
  return (
    <section className="hero" aria-labelledby="hero-h">
      <Field />
      <div className="wrap hi">
        <div className="hero-h">
          <a className="kick" href="#install"><span className="lab">Cyber {V}</span><span>One memory for every coding agent you use</span><span className="arr" aria-hidden="true">→</span></a>
          <h1 id="hero-h"><span className="l1">Correct an agent once.</span> <span className="l2"><Rot /> remembers.</span></h1>
        </div>
        <div className="hero-c">
          <p className="lede">Cyber reads the sessions your coding agents leave on your machine. Each night it turns what you corrected into rules, a second model checks each one, and every new session starts with the rules you keep.</p>
          <Cmd id="cmd-hero" lines={[<><P />curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh</>]} />
          <div className="acts">
            <a className="btn lg primary" href="#install">Get Cyber <span className="arr" aria-hidden="true">↓</span></a>
            <a className="btn lg" href="docs/quick-start.html">Quick start <span className="arr" aria-hidden="true">→</span></a>
          </div>
          <p className="hero-note">macOS or Linux, no sudo. Then <code>cyber setup --yes</code> in your project.</p>
          <div className="works">
            <span className="lab">Works with</span>
            <ul>{WITH.map(([id, n]) => <li key={id}><Ag id={id} title={n} /><span>{n}</span></li>)}</ul>
          </div>
        </div>
        <Console />
      </div>
      <div className="wrap">
        <dl className="facts">
          {FACTS.map(([n, t]) => <div key={t}><dt className="num">{n}</dt><dd>{t}</dd></div>)}
        </dl>
      </div>
    </section>
  );
}
