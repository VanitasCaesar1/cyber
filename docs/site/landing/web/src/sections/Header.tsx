// The top bar: transparent over the hero, a frame once the page scrolls. A
// raised fill follows the pointer between the section links, and under each
// link a line fills as that section is read: bright for the one on screen,
// dim once read, so the links are the reading progress. At 1100 px and
// under the links fold into a menu sheet (Escape or the button closes it),
// and one line along the bar's foot shows how far down the page the reader is.
import { useEffect, useRef, useState } from 'react';
import { AnimatePresence, motion, motionValue, useReducedMotion, useScroll } from 'motion/react';
import { Mark, V, useMounted } from '../lib';

const SECTIONS = [
  ['agents', 'Agents'],
  ['safety', 'Safety'],
  ['compare', 'Compare'],
  ['install', 'Install'],
  ['faq', 'FAQ'],
] as const;

export const GH_PATH = 'M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z';

export function GitHubIcon() {
  return <svg className="gh-i" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" focusable="false"><path d={GH_PATH} /></svg>;
}

const spring = { type: 'spring', stiffness: 520, damping: 42, mass: 0.6 } as const;

// Where the reader is, read against one line 30% down the screen: the
// section that line is in is the one on screen, and each section's fill is
// how much of it the line has passed (0 before it, 1 once read).
function useReading() {
  const [fills] = useState(() => SECTIONS.map(() => motionValue(0)));
  const [at, setAt] = useState('');
  const { scrollY, scrollYProgress } = useScroll();
  useEffect(() => {
    let geo: [number, number][] = [];
    const update = () => {
      const line = window.scrollY + window.innerHeight * 0.3;
      let on = '';
      geo.forEach(([top, h], i) => {
        const f = h > 0 ? Math.min(1, Math.max(0, (line - top) / h)) : 0;
        fills[i].set(f);
        if (line >= top && line < top + h) on = SECTIONS[i][0];
      });
      setAt(on);
    };
    const place = () => {
      geo = SECTIONS.map(([id]) => {
        const el = document.getElementById(id);
        if (!el) return [0, 0] as [number, number];
        const r = el.getBoundingClientRect();
        return [r.top + window.scrollY, r.height] as [number, number];
      });
      update();
    };
    place();
    const ro = new ResizeObserver(place);
    ro.observe(document.body);
    document.fonts?.ready.then(place);
    const off = scrollY.on('change', update);
    return () => { ro.disconnect(); off(); };
  }, [fills, scrollY]);
  return { at, fills, scrollYProgress };
}

export function Header() {
  const mounted = useMounted();
  const reduce = useReducedMotion();
  const { at, fills, scrollYProgress } = useReading();
  const [hover, setHover] = useState('');
  const [scrolled, setScrolled] = useState(false);
  const [open, setOpen] = useState(false);
  const menuBtn = useRef<HTMLButtonElement>(null);
  const sheet = useRef<HTMLElement>(null);

  useEffect(() => {
    const on = () => setScrolled(window.scrollY > 8);
    on();
    window.addEventListener('scroll', on, { passive: true });
    return () => window.removeEventListener('scroll', on);
  }, []);
  useEffect(() => {
    if (!open) return;
    // A disclosure, not a dialog: Escape closes it and returns focus to the
    // button; so does a press or focus anywhere outside it and the button.
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') { setOpen(false); menuBtn.current?.focus(); } };
    const outside = (e: Event) => {
      const t = e.target as Node | null;
      if (t && !sheet.current?.contains(t) && !menuBtn.current?.contains(t)) setOpen(false);
    };
    document.addEventListener('keydown', key);
    document.addEventListener('pointerdown', outside);
    document.addEventListener('focusin', outside);
    sheet.current?.querySelector<HTMLElement>('a')?.focus();
    return () => {
      document.removeEventListener('keydown', key);
      document.removeEventListener('pointerdown', outside);
      document.removeEventListener('focusin', outside);
    };
  }, [open]);

  const close = () => setOpen(false);

  return (
    <header className={`top${scrolled ? ' scrolled' : ''}${open ? ' open' : ''}`}>
      <div className="wrap">
        <a className="brand" href="index.html" aria-current="page" aria-label="Cyber, home"><Mark /><span aria-hidden="true">Cyber</span><span className="rel" aria-hidden="true">v{V}</span></a>
        <nav className="secs" aria-label="Sections" onPointerLeave={() => setHover('')}>
          {SECTIONS.map(([id, name], k) => (
            <a key={id} className={`lk${at === id ? ' at' : ''}`} href={`#${id}`} aria-current={at === id ? 'location' : undefined} onPointerEnter={() => setHover(id)} onFocus={() => setHover(id)} onBlur={() => setHover('')}>
              {mounted && hover === id && <motion.i className="hov" layoutId="nav-hov" transition={reduce ? { duration: 0 } : spring} />}
              <span>{name}</span>
              {mounted && <i className="fill" aria-hidden="true"><motion.i style={{ scaleX: fills[k] }} /></i>}
            </a>
          ))}
        </nav>
        <nav className="ends" aria-label="Site">
          <a className="lk" href="docs/index.html">Docs</a>
          <a className="lk" href="packs.html">Packs</a>
          <a className="btn star" href="https://github.com/VanitasCaesar1/cyber" aria-label="Star Cyber on GitHub"><GitHubIcon /><span>Star</span></a>
          <a className="btn primary get" href="#install">Get Cyber <span className="arr" aria-hidden="true">↓</span></a>
          <button ref={menuBtn} type="button" className="btn menu" hidden={!mounted} aria-expanded={open} aria-controls="menu-sheet" onClick={() => setOpen((o) => !o)}>
            <span className="vh">{open ? 'Close the menu' : 'Menu'}</span>
            <svg className="mb" viewBox="0 0 16 16" aria-hidden="true" focusable="false"><line className="l1" x1="2" y1="4" x2="14" y2="4" /><line className="l2" x1="2" y1="8" x2="14" y2="8" /><line className="l3" x1="2" y1="12" x2="14" y2="12" /></svg>
          </button>
        </nav>
      </div>
      <div className="prog" aria-hidden="true">{mounted && <motion.i className="prog-lit" style={{ scaleX: scrollYProgress }} />}</div>
      <AnimatePresence>
        {open && (
          <motion.nav
            id="menu-sheet" ref={sheet} className="sheet" aria-label="Menu"
            initial={reduce ? false : { opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} exit={reduce ? { opacity: 0, transition: { duration: 0 } } : { opacity: 0, y: -6, transition: { duration: 0.14 } }}
            transition={{ duration: 0.2, ease: [0.2, 0.8, 0.2, 1] }}
          >
            <ul>
              {SECTIONS.map(([id, name], i) => (
                <motion.li key={id} initial={reduce ? false : { opacity: 0, x: -6 }} animate={{ opacity: 1, x: 0 }} transition={{ delay: reduce ? 0 : 0.03 * i, duration: 0.2 }}>
                  <a href={`#${id}`} onClick={close}>{name}</a>
                </motion.li>
              ))}
            </ul>
            <p className="sheet-l"><a href="docs/index.html" onClick={close}>Docs</a><a href="packs.html" onClick={close}>Packs</a><a href="themes.html" onClick={close}>Themes</a><a href="https://github.com/VanitasCaesar1/cyber" onClick={close}>Star on GitHub</a></p>
          </motion.nav>
        )}
      </AnimatePresence>
    </header>
  );
}
