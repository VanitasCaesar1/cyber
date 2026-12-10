// The story in four stations down a rail; each station lights as it reaches
// the middle of the screen, and on a wide screen its words stay beside its
// picture while the picture scrolls (docs/designs/landing.md, The story).
import { useRef, useState } from 'react';
import { Ag, Bk, Dot, Reveal, useIso, useScrollVar } from '../lib';

function Ticks({ n, lit }: { n: number; lit: number }) {
  return <span className="ticks">{Array.from({ length: n }, (_, i) => <i key={i} className={i < lit ? 'lit' : undefined} />)}</span>;
}

export function Story() {
  const [lit, setLit] = useState([true, true, true, true]);
  const refs = useRef<(HTMLLIElement | null)[]>([]);
  useIso(() => {
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches || location.hash || !('IntersectionObserver' in window)) return;
    const els = refs.current;
    // A station already above the middle stays lit.
    const now = els.map((el) => !!el && el.getBoundingClientRect().top < window.innerHeight / 2);
    setLit(now);
    const io = new IntersectionObserver((es) => {
      es.forEach((e) => {
        if (!e.isIntersecting) return;
        const i = els.indexOf(e.target as HTMLLIElement);
        setLit((l) => l.map((v, j) => v || j === i));
        io.unobserve(e.target);
      });
    }, { rootMargin: '-45% 0px -45% 0px' });
    els.forEach((el, i) => { if (el && !now[i]) io.observe(el); });
    return () => io.disconnect();
  }, []);
  // The rail's bright line runs down it as the reading line (55% down the
  // viewport) passes from its first station to its last.
  const rail = useScrollVar<HTMLOListElement>(['start 55%', 'end 55%']);
  const st = (i: number) => `st${lit[i] ? ' lit' : ''}`;
  const set = (i: number) => (el: HTMLLIElement | null) => { refs.current[i] = el; };

  return (
    <section className="sec" id="story" aria-labelledby="story-h">
      <div className="wrap">
        <div className="sec-h">
          <h2 id="story-h">A day, a night, the next morning.</h2>
          <p>You correct an agent. Another agent makes the same mistake three days later. Cyber notices you said it twice, drafts the rule, and has it checked before you ever see it.</p>
        </div>
        <ol className="rail" ref={rail}>
          <li className={st(0)} id="st-1" ref={set(0)}>
            <div className="st-t">
              <i className="mk" aria-hidden="true" />
              <p className="lab when">Monday</p>
              <h3>You correct Claude Code.</h3>
              <p className="cap">It pointed a preview at the production database. You said no, once, and moved on.</p>
            </div>
            <Reveal className="st-p">
              <div className="card slim tx">
                <div className="row"><span className="lab who-ag"><Ag id="claude-code" title="Claude Code" />Claude Code · Monday</span></div>
                <p><span className="who">Agent</span><span className="run">$ npm run preview -- --db production</span></p>
                <p><span className="who">You</span><span className="say">no, previews use the staging database, not production</span></p>
              </div>
            </Reveal>
          </li>
          <li className={st(1)} id="st-2" ref={set(1)}>
            <div className="st-t">
              <i className="mk" aria-hidden="true" />
              <p className="lab when">Thursday</p>
              <h3>Codex makes the same mistake.</h3>
              <p className="cap">Monday’s correction stayed in Claude Code. Codex never heard it.</p>
            </div>
            <Reveal className="st-p">
              <div className="card slim tx">
                <div className="row"><span className="lab who-ag"><Ag id="codex" title="Codex" />Codex · Thursday</span><span className="pill"><Dot tone="bad" />Same mistake</span></div>
                <p><span className="who">Agent</span><span className="run">$ npm run preview -- --db production</span></p>
                <p><span className="who">You</span><span className="say">dont point previews at the production database again, staging only</span></p>
              </div>
            </Reveal>
          </li>
          <li className={st(2)} id="st-3" ref={set(2)}>
            <div className="st-t">
              <i className="mk" aria-hidden="true" />
              <p className="lab when">Thursday night · 03:30</p>
              <h3>Cyber drafts a rule. A second model checks it.</h3>
              <p className="cap">The second model has a fresh context, checks the rule against the turns it cites, and never sees the first model’s reasoning. What it can’t confirm is dropped. The rule waits for you: nothing becomes a rule on its own unless you turn on <code>auto_keep</code>.</p>
            </div>
            <Reveal className="st-p">
              <figure className="console br boot" aria-describedby="console-cap">
                <Bk />
                <div className="head"><span className="lab">03:30 · Night pass</span><span className="lab num">58 sessions read</span></div>
                <div className="meters" aria-hidden="true">
                  <div className="meter"><span className="lab">Rules waiting for you</span><Ticks n={20} lit={8} /><span className="v">4</span></div>
                  <div className="meter"><span className="lab">Notes fixed, confirmed</span><Ticks n={20} lit={8} /><span className="v">4</span></div>
                  <div className="meter"><span className="lab">Fixes rejected</span><Ticks n={20} lit={4} /><span className="v">2</span></div>
                  <div className="meter"><span className="lab">Notes checked</span><Ticks n={20} lit={20} /><span className="v">10</span></div>
                </div>
                <div className="cards">
                  <div className="card">
                    <div className="row"><span className="lab">Waiting for you · from 3 corrections</span><span className="lab"><Dot tone="ok" />Second model agrees</span></div>
                    <p className="rule" data-cap="">Run previews and manual checks against the staging database (<code>npm run preview -- --db staging</code>), never production.</p>
                    <div className="btns" aria-hidden="true"><span className="btn primary">Keep</span><span className="btn">Edit</span><span className="btn">Dismiss</span></div>
                  </div>
                  <div className="card slim">
                    <div className="row"><span className="lab"><span className="keep">Auth sessions</span> · fix</span><span className="lab"><Dot tone="bad" />Rejected</span></div>
                    <dl>
                      <dt>Proposed</dt><dd>The session lifetime is now 24&nbsp;hours after the security review.</dd>
                      <dt>Stays</dt><dd>Login sessions last 7&nbsp;days.</dd>
                      <dt>Why</dt><dd className="why">Nothing in the evidence shows the 24&nbsp;hour lifetime was deployed. Keep 7&nbsp;days.</dd>
                    </dl>
                  </div>
                </div>
                <figcaption id="console-cap" className="cap-v">A night pass on the synthetic demo project, drawn here. Not real usage: 58 sessions read, 4 rules waiting, 4 notes fixed and confirmed, 2 fixes rejected by the second model, 10 notes checked.</figcaption>
              </figure>
            </Reveal>
          </li>
          <li className={st(3)} id="st-4" ref={set(3)}>
            <div className="st-t">
              <i className="mk" aria-hidden="true" />
              <p className="lab when">Friday</p>
              <h3>You keep it. The next session starts with it.</h3>
              <p className="cap">Keep, edit or dismiss each rule, in the app or with <code>cyber lessons</code>. A kept rule goes into every agent’s start block, under a hard budget, not the whole pile.</p>
            </div>
            <Reveal className="st-p">
              <div className="stack">
                <div className="card slim">
                  <div className="row"><span className="lab">Inbox · <span className="keep">cyber lessons</span></span><span className="lab"><Dot tone="ok" />Kept</span></div>
                  <p className="rule">Run previews and manual checks against the staging database (<code>npm run preview -- --db staging</code>), never production.</p>
                </div>
                <div className="card slim sb">
                  <div className="row"><span className="lab who-ag"><Ag id="codex" title="Codex" />Codex · the next session</span></div>
                  <pre className="blk"><span className="ln">task: Run a preview of the album page</span>{'\n'}<span className="ln">required: notes/START HERE.md</span>{'\n'}<span className="ln">required: notes/On-call.md</span>{'\n'}<span className="ln f">…</span>{'\n'}<span className="ln h">rules:</span>{'\n'}<span className="ln hl">- Run previews and manual checks against the staging database (npm run preview -- --db staging), never production.</span></pre>
                </div>
              </div>
            </Reveal>
          </li>
        </ol>
        <p className="story-foot">Drawn here with the words of the synthetic demo project in this repository, not anyone’s real work. The night pass runs at 03:30 by default.</p>
      </div>
    </section>
  );
}
