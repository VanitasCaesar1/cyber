// The questions, the closing band and the footer. The footer's wordmark is
// uncovered left to right as the page's end comes up.
import { useEffect, useRef } from 'react';
import { motion, useReducedMotion, useScroll, useTransform } from 'motion/react';
import { Ag, Mark, V, scrollToTop, useMounted } from '../lib';
import { GitHubIcon } from './Header';

const FAQ: [string, React.ReactNode][] = [
  ['Does anything leave my machine?', <>Cyber’s own code has no HTTP client. Data leaves through the model command it runs for the nightly pass and for written answers (by default <code>claude -p</code>, under your own login), through git when you fetch a pack, and through curl when you install it. Transcript text is redacted when it is indexed, by pattern, best effort.</>],
  ['Is it safe?', <>Cyber puts hooks in your agents and runs a model at night, so every hook, MCP tool, program it starts and host it can reach is listed in <a href="https://github.com/VanitasCaesar1/cyber/blob/main/docs/is-it-safe.md">Is it safe?</a>, and a test fails when the code gains one the page does not name.</>],
  ['Which agents does it work with?', <>It reads sessions from Claude Code, Codex, Cursor, Gemini CLI, DeepSeek Harness, OpenCode, Muse Code and Command Code. Six of them get the notes: at session start, at chat start (Cursor) or in each request (OpenCode). Any other MCP client can ask for the notes through <code>cyber mcp</code>; its history is not read.</>],
  ['Can it write something wrong into my notes?', <>It can propose something wrong. A second model that never sees the first one’s reasoning has to confirm each change. On the repository’s eval set that fixed 3 of 7 planted errors and damaged 0 of 8 correct notes. Every applied change has a receipt, and <code>cyber revert</code> undoes it.</>],
  ['What does a night cost?', <>It depends on how many sessions the day had. The pass runs under your own agent login, so it counts against that account. <code>cyber dream --dry-run</code> proposes changes without applying any.</>],
  ['Is there an app?', <>Yes, for macOS on Apple silicon: Cyber.app, a zip on each release from 1.0. It shows Home, Search, Settings and the Loadout, where you edit a chip. It is signed ad hoc, not notarised, so macOS stops it the first time you open it; allow it in System Settings › Privacy &amp; Security. A signed and notarised build comes in 1.x (<a href="https://github.com/VanitasCaesar1/cyber/blob/main/docs/designs/desktop.md">design</a>).</>],
  ['How does a team share it?', <>Through git. Notes and receipts are files in the repository; what your own agents did stays ignored. Nothing syncs live.</>],
  ['Does it make agents better?', <>That has not been measured. Cyber is one person’s project at v{V}, used daily on macOS; Linux is tested in CI.</>],
];

export function Faq() {
  return (
    <section className="sec" id="faq" aria-labelledby="faq-h">
      <div className="wrap faq">
        <div className="faq-side">
          <h2 id="faq-h">Asked before you install.</h2>
          <p><a href="docs/limits.html">What it does not do yet</a></p>
        </div>
        <div className="faq-l">
          {FAQ.map(([q, a]) => (
            <details key={q} name="faq"><summary>{q}<i className="pm" aria-hidden="true" /></summary><p className="faq-a">{a}</p></details>
          ))}
        </div>
      </div>
    </section>
  );
}

export function Band() {
  return (
    <section className="band" aria-labelledby="band-h">
      <div className="wrap">
        <h2 id="band-h">Set it up today.</h2>
        <p>Tonight’s pass drafts rules from what you corrected today, and a second model checks each one.</p>
        <div className="acts">
          <a className="btn primary lg" href="#install">Install <span className="arr" aria-hidden="true">↑</span></a>
          <a className="btn lg" href="docs/quick-start.html">Quick start <span className="arr" aria-hidden="true">→</span></a>
        </div>
      </div>
    </section>
  );
}

// Back to the top. `#top` is the page's top by the HTML standard, so it
// works without the script; with it, the page scrolls there (at once under
// Reduce Motion), the address keeps no fragment, and focus goes to the
// top bar's first link so the keyboard starts again from the top.
function ToTop() {
  return (
    <a className="btn up" href="#top" onClick={(e) => {
      e.preventDefault();
      scrollToTop();
      document.querySelector<HTMLElement>('.top .brand')?.focus({ preventScroll: true });
    }}>Back to top <span className="arr" aria-hidden="true">↑</span></a>
  );
}

const SUBMIT = 'https://github.com/VanitasCaesar1/cyber/blob/main/registry/README.md';
const COLS: [string, [string, string][]][] = [
  ['Product', [['Install', '#install'], ['Safety', '#safety'], ['Packs', 'packs.html'], ['Themes', 'themes.html'], ['Submit a pack', SUBMIT], ['Cyber.app', '#install-app']]],
  ['Docs', [['Introduction', 'docs/index.html'], ['Quick start', 'docs/quick-start.html'], ['Commands', 'docs/commands.html'], ['Architecture', 'docs/architecture.html'], ['Security', 'docs/security.html'], ['Limits', 'docs/limits.html']]],
  ['Project', [['Star on GitHub', 'https://github.com/VanitasCaesar1/cyber'], ['Releases', 'https://github.com/VanitasCaesar1/cyber/releases'], ['Changelog', 'https://github.com/VanitasCaesar1/cyber/blob/main/CHANGELOG.md'], ['Issues', 'https://github.com/VanitasCaesar1/cyber/issues'], ['Roadmap', 'docs/roadmap.html'], ['Contributing', 'docs/contributing.html']]],
];
const MARKS: [string, string][] = [['claude-code', 'Claude Code'], ['codex', 'Codex'], ['gemini-cli', 'Gemini CLI'], ['deepseek', 'DeepSeek Harness'], ['cursor', 'Cursor'], ['opencode', 'OpenCode'], ['muse', 'Muse Code'], ['command-code', 'Command Code']];

function Wordmark() {
  const word = useRef<HTMLParagraphElement>(null);
  const mounted = useMounted();
  const reduce = useReducedMotion();
  // From the word's top entering the screen to the page's end.
  const { scrollYProgress } = useScroll({ target: word, offset: ['start end', 'end end'] });
  // Whole a little before the very end, so it is always whole at the bottom.
  const clip = useTransform(scrollYProgress, (p) => `inset(0 ${(100 - Math.min(1, Math.max(0, p / 0.9)) * 100).toFixed(2)}% 0 0)`);
  // Fit the word's ink, not its advance, to the content's width: measured
  // with a canvas in the element's own face (no letter-spacing), scaled to
  // the content width, and shifted left by the C's left bearing.
  useEffect(() => {
    const el = word.current;
    if (!el) return;
    const probe = 200;
    let ink: [number, number] | null = null; // ink's left and right edge at the probe size
    const measure = (): [number, number] | null => {
      const c = document.createElement('canvas');
      const ctx = c.getContext('2d', { willReadFrequently: true });
      if (!ctx) return null;
      const cs = getComputedStyle(el);
      const font = `${cs.fontWeight} ${probe}px ${cs.fontFamily}`;
      ctx.font = font;
      const m = ctx.measureText('CYBER');
      if (m.actualBoundingBoxLeft !== 0 || Math.abs(m.actualBoundingBoxRight - m.width) > 0.5) return [-m.actualBoundingBoxLeft, m.actualBoundingBoxRight];
      // WebKit reports the advance box here, not the ink: read it off the pixels.
      const w = Math.ceil(m.width) + 2 * probe, h = 2 * probe;
      c.width = w; c.height = h;
      ctx.font = font;
      ctx.fillText('CYBER', probe, 1.3 * probe);
      const px = ctx.getImageData(0, 0, w, h).data;
      let lo = -1, hi = -1;
      for (let x = 0; x < w; x++) {
        for (let y = 0; y < h; y++) if (px[(y * w + x) * 4 + 3] > 127) { if (lo < 0) lo = x; hi = x; break; }
      }
      return lo < 0 ? null : [lo - probe, hi + 1 - probe];
    };
    const fit = () => {
      ink ??= measure();
      if (!ink || ink[1] <= ink[0]) return;
      const want = el.parentElement!.clientWidth - parseFloat(getComputedStyle(el.parentElement!).paddingLeft) * 2;
      if (want <= 0) return;
      const size = (probe * want) / (ink[1] - ink[0]);
      el.style.setProperty('font-size', `${size}px`);
      el.style.setProperty('margin-left', `${(-ink[0] * size) / probe}px`);
    };
    fit();
    document.fonts?.ready.then(() => { ink = null; fit(); });
    window.addEventListener('resize', fit);
    return () => window.removeEventListener('resize', fit);
  }, []);
  return (
    <div className="wrap wm-box">
      <p className="wordmark" ref={word} aria-hidden="true">
        <span className="wm-base">CYBER</span>
        {mounted && !reduce ? <motion.span className="wm-lit" style={{ clipPath: clip }}>CYBER</motion.span> : <span className="wm-lit">CYBER</span>}
      </p>
    </div>
  );
}

export function Footer() {
  return (
    <footer className="foot">
      <div className="wrap">
        <div className="foot-top">
          <div className="foot-brand">
            <a className="brand" href="index.html" aria-label="Cyber, home"><Mark /><span aria-hidden="true">CYBER</span></a>
            <p className="foot-line">Correct an agent once. Every agent remembers.</p>
            <p className="lab"><span className="keep">v{V}</span>, MIT licence</p>
            <ul className="foot-ags" aria-label="Agents Cyber reads">
              {MARKS.map(([id, n]) => <li key={id}><Ag id={id} title={n} /><span className="vh">{n}</span></li>)}
            </ul>
          </div>
          <div className="foot-cols">
            {COLS.map(([h, links]) => (
              <nav key={h} className="foot-col" aria-label={h}>
                <p className="lab">{h}</p>
                <ul>{links.map(([n, href]) => <li key={n}><a href={href}>{n}{href.startsWith('https://') ? <span className="arr" aria-hidden="true"> ↗</span> : null}</a></li>)}</ul>
              </nav>
            ))}
          </div>
        </div>
        <div className="foot-bot">
          <p className="lab">Local by design: Cyber’s own code has no HTTP client.</p>
          <div className="foot-end">
            <a className="btn star" href="https://github.com/VanitasCaesar1/cyber"><GitHubIcon /><span>Star on GitHub</span></a>
            <ToTop />
          </div>
        </div>
      </div>
      <Wordmark />
    </footer>
  );
}
