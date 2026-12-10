// Install as three steps, each with its command, a copy button, and a small
// drawing of what the step does that plays once in view; then the other ways
// (the plugins, from source) as tabs whose underline slides and whose panels
// fade in. Every panel stays in the page (the others `hidden`), so print and
// find in page reach them; without the script every way is shown at once.
// The app, which needs the CLI, closes the section.
import { useEffect, useRef, useState } from 'react';
import { motion, useReducedMotion } from 'motion/react';
import { Ag, Cmd, Dot, P, Reveal, V, useFrame, useMounted } from '../lib';
import { AppCard } from './Features';

// The agents `cyber setup` writes hooks for (crates/hippo/src/cmd/setup.rs,
// `hooks install --all`). OpenCode and DeepSeek Harness use their plugins.
const HOOKED: [string, string][] = [['claude-code', 'Claude Code'], ['codex', 'Codex'], ['gemini-cli', 'Gemini CLI'], ['cursor', 'Cursor']];

function Sha() {
  return (
    <div className="viz v-sha" aria-hidden="true">
      <span className="ticks">{Array.from({ length: 128 }, (_, i) => <i key={i} className="lit" />)}</span>
      <span className="lab"><span><Dot tone="ok" />SHA-256 checked</span></span>
      <code>~/.local/bin/cyber</code>
    </div>
  );
}
function Hooks() {
  return (
    <div className="viz v-hooks" aria-hidden="true">
      <span className="marks">{HOOKED.map(([id, n]) => <Ag key={id} id={id} title={n} />)}</span>
      <span className="lab">Hooks for the agents it finds</span>
    </div>
  );
}
function Sched() {
  // 144 ticks, one per 10 minutes of a day; the night pass at 03:30.
  return (
    <div className="viz v-sched" aria-hidden="true">
      <span className="day">{Array.from({ length: 144 }, (_, i) => <i key={i} className={i === 21 ? 'np' : i % 36 === 0 ? 'hr' : undefined}>{i === 21 ? <b>03:30</b> : null}</i>)}</span>
      <span className="lab"><span><i className="sw kt" />Index every 10&nbsp;minutes</span><span><i className="sw kp" />Night pass</span></span>
    </div>
  );
}

const STEPS = [
  { n: 'Install', h: 'One line installs it.', p: <>The script checks the release’s SHA‑256 and installs into <code>~/.local/bin</code>, without sudo. macOS or Linux.</>, cmd: <><P />curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/hippo/main/install.sh | sh</>, id: 'cmd-s1', viz: <Sha /> },
  { n: 'Set up', h: 'One command in your project.', p: <>Makes the notes folder, adds hooks to the agents it finds, and runs the first index.</>, cmd: <><P />cyber setup --yes</>, id: 'cmd-s2', viz: <Hooks /> },
  { n: 'Schedule', h: 'Then it runs on its own.', p: <>Indexes every 10&nbsp;minutes and runs the night pass at 03:30, when the day’s sessions are in.</>, cmd: <><P />cyber schedule install</>, id: 'cmd-s3', viz: <Sched /> },
];

const WAYS = [
  {
    id: 'claude', name: 'Claude Code', lab: 'Claude Code plugin',
    body: <><Cmd id="cmd-claude" lines={['/plugin marketplace add VanitasCaesar1/hippo', '/plugin install hippo@hippo', '/hippo:setup']} /><p><code>/hippo:setup</code> installs the binary if it is missing, after asking you, and offers the nightly schedule.</p></>,
  },
  {
    id: 'codex', name: 'Codex', lab: 'Codex plugin',
    body: <><Cmd id="cmd-codex" lines={[<><P />codex plugin marketplace add VanitasCaesar1/hippo</>, <><P />codex plugin add hippo@hippo</>]} /><p>Then ask <code>$hippo</code> to set up Cyber for this project.</p></>,
  },
  {
    id: 'more', name: 'More', lab: 'DeepSeek Harness, OpenCode, from source',
    body: <>
      <Cmd id="cmd-dsh" lines={[<><P />dsh plugin --profile web add "github:VanitasCaesar1/hippo#v{V}&amp;path:/plugins/dsh"</>]} />
      <Cmd id="cmd-oc" lines={[`"plugins": ["github:VanitasCaesar1/hippo#v${V}::path:plugins/opencode"]`]} />
      <Cmd id="cmd-src" lines={[<><P />cargo install --locked --git https://github.com/VanitasCaesar1/hippo hippo</>]} />
      <p>The OpenCode line goes in <code>opencode.json</code>. Cargo installs only <code>hippo</code>; <code>ln -s hippo ~/.cargo/bin/cyber</code> adds the other name. Cursor and Gemini CLI need no plugin: <code>cyber setup</code> adds their hooks.</p>
    </>,
  },
];

function Ways() {
  const mounted = useMounted();
  const reduce = useReducedMotion();
  const [at, setAt] = useState(0);
  const tabs = useRef<(HTMLButtonElement | null)[]>([]);
  const key = (e: React.KeyboardEvent, i: number) => {
    const n = WAYS.length;
    const to = e.key === 'ArrowRight' ? (i + 1) % n : e.key === 'ArrowLeft' ? (i - 1 + n) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1;
    if (to < 0) return;
    e.preventDefault();
    setAt(to);
    tabs.current[to]?.focus();
  };
  return (
    <div className={`ways panel${mounted ? ' tabbed' : ''}`}>
      {mounted ? <div className="tabs" role="tablist" aria-label="Other ways to install">
        {WAYS.map((x, i) => (
          <button key={x.id} ref={(el) => { tabs.current[i] = el; }} type="button" role="tab" id={`t-${x.id}`} aria-controls={`p-${x.id}`} aria-selected={at === i} tabIndex={at === i ? 0 : -1} onClick={() => setAt(i)} onKeyDown={(e) => key(e, i)}>
            {x.name}
            {at === i && <motion.i className="u" layoutId="ways-u" transition={reduce ? { duration: 0 } : { type: 'spring', stiffness: 520, damping: 40 }} />}
          </button>
        ))}
      </div> : null}
      {WAYS.map((w, i) => (
        <div key={w.id} className="tp" id={`p-${w.id}`} hidden={mounted && at !== i}
          {...(mounted ? { role: 'tabpanel', 'aria-labelledby': `t-${w.id}` } : {})}>
          <span className="lab">{w.lab}</span>{w.body}
        </div>
      ))}
    </div>
  );
}

export function Install() {
  const steps = useRef<HTMLOListElement>(null);
  const { box, bind, frame } = useFrame<HTMLDivElement>();
  // The drawings' ticks and marks light in turn: their order, via the CSSOM.
  useEffect(() => {
    steps.current?.querySelectorAll('.viz').forEach((v) => {
      v.querySelectorAll<HTMLElement>('.ticks i, .ag').forEach((el, i) => el.style.setProperty('--i', String(i)));
    });
  }, []);
  return (
    <section className="sec" id="install" aria-labelledby="install-h">
      <div className="wrap">
        <div className="sec-h">
          <h2 id="install-h">Three commands, then it runs on its own.</h2>
          <p><a href="docs/install.html">More on installing</a></p>
        </div>
        <div className="fbox" ref={box} {...bind}>
        <ol className="steps" ref={steps}>
          {STEPS.map((s, i) => (
            <Reveal as="li" key={s.id} i={i} className="step" data-f={s.id}>
              <div className="step-t">
                <span className="lab"><span className="sn">{i + 1}</span>{s.n}</span>
                <h3>{s.h}</h3>
                <p>{s.p}</p>
              </div>
              <Cmd id={s.id} lines={[s.cmd]} />
              {s.viz}
            </Reveal>
          ))}
        </ol>
        {frame}
        </div>
        <div className="ways-h">
          <h3>Or install it as a plugin.</h3>
        </div>
        <Ways />
        <AppCard />
      </div>
    </section>
  );
}
