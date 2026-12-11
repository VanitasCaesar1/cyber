import { useEffect, useRef, useState, type ReactNode } from 'react';
import { AnimatePresence, motion, useReducedMotion } from 'motion/react';
import { Ag, Cmd, P, V, useMounted } from '../lib';

const CURL = 'curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh';
const ZIP = `https://github.com/VanitasCaesar1/cyber/releases/download/v${V}/Cyber-${V}-aarch64-apple-darwin-unsigned.zip`;

type Step = { h: string; p?: ReactNode; cmd?: ReactNode[]; id?: string; act?: ReactNode };
type Way = { id: string; name: string; sub: string; icon: ReactNode; lede: ReactNode; steps: Step[] };

const Term = () => (
  <svg className="wi" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true" focusable="false"><rect x="2.5" y="4" width="19" height="16" /><path d="M6.5 9l3 3-3 3M11.5 15h5" /></svg>
);
const Apple = () => <img className="wi app" src="cyber-app-icon.svg" width="24" height="24" alt="" />;
const More = () => (
  <svg className="wi" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true" focusable="false"><path d="M4 7h16M4 12h16M4 17h10" /></svg>
);

const WAYS: Way[] = [
  {
    id: 'terminal', name: 'Terminal', sub: 'macOS or Linux', icon: <Term />,
    lede: <>The quickest way, and the one every other way builds on. No sudo.</>,
    steps: [
      { h: 'Install the CLI', p: <>Checks the release’s SHA‑256 and installs <code>cyber</code> into <code>~/.local/bin</code>.</>, cmd: [<><P />{CURL}</>], id: 'cmd-t1' },
      { h: 'Set up your project', p: <>Makes the notes folder, adds hooks to the agents it finds and runs the first index.</>, cmd: [<><P />cyber setup --yes</>], id: 'cmd-t2' },
      { h: 'Turn on the night pass', p: <>Indexes every 10 minutes and drafts and checks rules at 03:30.</>, cmd: [<><P />cyber schedule install</>], id: 'cmd-t3' },
    ],
  },
  {
    id: 'claude', name: 'Claude Code', sub: 'Plugin', icon: <Ag id="claude-code" title="Claude Code" />,
    lede: <>Stay inside Claude Code. The setup command installs the CLI for you, after asking.</>,
    steps: [
      { h: 'Add the marketplace', cmd: ['/plugin marketplace add VanitasCaesar1/cyber'], id: 'cmd-c1' },
      { h: 'Install the plugin', cmd: ['/plugin install cyber@cyber'], id: 'cmd-c2' },
      { h: 'Run setup', p: <>Installs the binary if it is missing, after asking you, and offers the nightly schedule.</>, cmd: ['/cyber:setup'], id: 'cmd-c3' },
    ],
  },
  {
    id: 'codex', name: 'Codex', sub: 'Plugin', icon: <Ag id="codex" title="Codex" />,
    lede: <>Stay inside Codex. The plugin’s skill runs the setup with you.</>,
    steps: [
      { h: 'Add the marketplace', cmd: [<><P />codex plugin marketplace add VanitasCaesar1/cyber</>], id: 'cmd-x1' },
      { h: 'Add the plugin', cmd: [<><P />codex plugin add cyber@cyber</>], id: 'cmd-x2' },
      { h: 'Ask for setup', p: <>In a Codex session, ask <code>$cyber</code> to set up Cyber for this project.</> },
    ],
  },
  {
    id: 'app', name: 'Mac app', sub: 'Apple silicon', icon: <Apple />,
    lede: <>Cyber.app shows whether every session got its memory, searches what your agents did, and edits your chips. It runs on the CLI, so install that first.</>,
    steps: [
      { h: 'Install the CLI', cmd: [<><P />{CURL}</>], id: 'cmd-a1' },
      { h: 'Download Cyber.app', p: <>16.8 MB, from the v{V} release. Unzip it and move Cyber.app to Applications.</>, act: <a className="btn lg primary dl" href={ZIP}>Download Cyber.app <span className="arr" aria-hidden="true">↓</span></a> },
      { h: 'Allow it once', p: <>It is signed ad hoc, not notarised, so macOS stops it the first time. Open System Settings › Privacy &amp; Security and choose Open Anyway.</> },
    ],
  },
  {
    id: 'more', name: 'More ways', sub: 'Plugins, source', icon: <More />,
    lede: <>Cursor and Gemini CLI need no plugin: <code>cyber setup</code> adds their hooks.</>,
    steps: [
      { h: 'DeepSeek Harness', cmd: [<><P />dsh plugin --profile web add "github:VanitasCaesar1/cyber#v{V}&amp;path:/plugins/dsh"</>], id: 'cmd-m1' },
      { h: 'OpenCode', p: <>Add this line to <code>opencode.json</code>.</>, cmd: [`"plugins": ["github:VanitasCaesar1/cyber#v${V}::path:plugins/opencode"]`], id: 'cmd-m2' },
      { h: 'From source', cmd: [<><P />cargo install --locked --git https://github.com/VanitasCaesar1/cyber cyber</>], id: 'cmd-m3' },
    ],
  },
];

function Steps({ w }: { w: Way }) {
  return (
    <>
      <p className="w-lede">{w.lede}</p>
      <ol className="w-steps">
        {w.steps.map((s, i) => (
          <li key={s.h}>
            <span className="sn num" aria-hidden="true">{i + 1}</span>
            <div className="w-st">
              <h4>{s.h}</h4>
              {s.p ? <p>{s.p}</p> : null}
              {s.cmd && s.id ? <Cmd id={s.id} lines={s.cmd} /> : null}
              {s.act ?? null}
            </div>
          </li>
        ))}
      </ol>
    </>
  );
}

export function Install() {
  const mounted = useMounted();
  const reduce = useReducedMotion();
  const [at, setAt] = useState(0);
  const tabs = useRef<(HTMLButtonElement | null)[]>([]);
  useEffect(() => {
    const pick = () => {
      const id = location.hash.slice(1);
      const k = WAYS.findIndex((w) => `install-${w.id}` === id);
      if (k >= 0) { setAt(k); document.getElementById('install')?.scrollIntoView(); }
    };
    pick();
    window.addEventListener('hashchange', pick);
    return () => window.removeEventListener('hashchange', pick);
  }, []);
  const key = (e: React.KeyboardEvent, i: number) => {
    const n = WAYS.length;
    const down = e.key === 'ArrowDown' || e.key === 'ArrowRight';
    const up = e.key === 'ArrowUp' || e.key === 'ArrowLeft';
    const to = down ? (i + 1) % n : up ? (i - 1 + n) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1;
    if (to < 0) return;
    e.preventDefault();
    setAt(to);
    tabs.current[to]?.focus();
  };
  const w = WAYS[at];
  return (
    <section className="sec" id="install" aria-labelledby="install-h">
      <div className="wrap">
        <div className="sec-h split">
          <h2 id="install-h">Pick how you work. Running in a minute.</h2>
          <p>Every way ends in the same place: your agents start each session with your notes and kept rules. <a href="docs/install.html">More on installing</a></p>
        </div>
        <div className={`pick${mounted ? ' tabbed' : ''}`}>
          {mounted ? (
            <div className="pick-l" role="tablist" aria-label="Ways to install" aria-orientation="vertical">
              {WAYS.map((x, i) => (
                <button key={x.id} ref={(el) => { tabs.current[i] = el; }} type="button" role="tab" id={`it-${x.id}`} aria-controls={`ip-${x.id}`} aria-selected={at === i} tabIndex={at === i ? 0 : -1} onClick={() => setAt(i)} onKeyDown={(e) => key(e, i)}>
                  {at === i && <motion.i className="sel" layoutId="pick-sel" transition={reduce ? { duration: 0 } : { type: 'spring', stiffness: 520, damping: 42, mass: 0.6 }} />}
                  <span className="pi">{x.icon}</span>
                  <span className="pn"><b>{x.name}</b><span className="lab">{x.sub}</span></span>
                  <span className="arr" aria-hidden="true">→</span>
                </button>
              ))}
            </div>
          ) : null}
          <div className="pick-r">
            {mounted ? (
              <AnimatePresence mode="wait" initial={false}>
                <motion.div key={w.id} className="tp" id={`ip-${w.id}`} role="tabpanel" aria-labelledby={`it-${w.id}`}
                  initial={reduce ? false : { opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={reduce ? { opacity: 0, transition: { duration: 0 } } : { opacity: 0, y: -4, transition: { duration: 0.12 } }}
                  transition={{ duration: 0.22, ease: [0.2, 0.8, 0.2, 1] }}>
                  <span className="lab tp-l">{w.name} · {w.sub}</span>
                  <Steps w={w} />
                </motion.div>
              </AnimatePresence>
            ) : WAYS.map((x) => (
              <div key={x.id} className="tp" id={`ip-${x.id}`}>
                <span className="lab tp-l">{x.name} · {x.sub}</span>
                <Steps w={x} />
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
