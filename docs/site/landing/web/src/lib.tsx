// Shared pieces. The page is rendered once on the server (prerender.mjs) and
// hydrated in the browser, so the first client render must equal the server's:
// nothing here may differ until `useMounted` says the page has hydrated, and
// no element carries a style attribute in the server's HTML (the CSP allows
// style-src 'self' only; styles set later go through the CSSOM).
import { Component, createContext, useContext, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { motion, useReducedMotion, useScroll } from 'motion/react';
import Lenis from 'lenis';
import gen from './gen.json';

export const data = gen as {
  agents: Record<string, string>;
  mark: string;
  receipt: string;
  version: string;
};

// The release the page describes, from Cargo.toml by way of gen.json, so a
// version bump leaves gen.json stale and render.py --check asks for a build.
export const V = data.version;

export const isServer = typeof window === 'undefined';
export const useIso = isServer ? useEffect : useLayoutEffect;

// False on the server and in the first client render; true once hydrated.
export function useMounted() {
  const [m, setM] = useState(false);
  useEffect(() => setM(true), []);
  return m;
}

// Reduce Motion, read once after hydration (false before).
export function useStill() {
  const [still, setStill] = useState(false);
  useEffect(() => {
    const q = window.matchMedia('(prefers-reduced-motion: reduce)');
    setStill(q.matches);
    const on = () => setStill(q.matches);
    q.addEventListener('change', on);
    return () => q.removeEventListener('change', on);
  }, []);
  return still;
}

// Shared by the hero's console and field: the console's Pause also stops the
// field's scan line.
export const HeroCtx = createContext<{ paused: boolean; setPaused: (p: boolean) => void }>({ paused: false, setPaused: () => {} });
export const useHero = () => useContext(HeroCtx);

// Sets CSS custom properties through the CSSOM after hydration.
export function useVars(ref: React.RefObject<HTMLElement | null>, vars: Record<string, string | number | undefined>) {
  useIso(() => {
    const el = ref.current;
    if (!el) return;
    for (const [k, v] of Object.entries(vars)) {
      if (v === undefined) el.style.removeProperty(k);
      else el.style.setProperty(k, String(v));
    }
  });
}

// True once the element has been on screen. Elements already on screen at
// hydration, and everything on a page opened on a fragment, are marked in a
// layout effect, before `ready` hides anything; `atLoad` says so, and a part
// shown at load never plays its entrance.
export function useSeen<T extends HTMLElement>(margin = '0px 0px -8% 0px', at?: (r: DOMRect) => boolean) {
  const ref = useRef<T>(null);
  const [seen, setSeen] = useState(false);
  const [atLoad, setAtLoad] = useState(false);
  useIso(() => {
    const el = ref.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    if (location.hash || (at ? at(r) : r.top < window.innerHeight && r.bottom > 0)) { setSeen(true); setAtLoad(true); return; }
    if (!('IntersectionObserver' in window)) { setSeen(true); setAtLoad(true); return; }
    const io = new IntersectionObserver((es) => {
      if (es.some((e) => e.isIntersecting)) { setSeen(true); io.disconnect(); }
    }, { rootMargin: margin });
    io.observe(el);
    return () => io.disconnect();
  }, []);
  return [ref, seen, atLoad] as const;
}

// The prerendered page, kept before hydration (main.tsx), so a part that
// throws can fall back to its server HTML.
let snapshot: HTMLTemplateElement | null = null;
export function keepSnapshot(root: HTMLElement) {
  snapshot = document.createElement('template');
  snapshot.innerHTML = root.innerHTML;
}

// Wraps a part of the page. If it throws while rendering or in an effect,
// it shows its prerendered HTML instead (its final state, as without
// script), and `ready` comes off <html>, so nothing elsewhere stays hidden
// or unlit waiting for script that may not run. `sel` names the part's root
// element in the prerendered page; without it, the whole page.
export class Safe extends Component<{ sel?: string; children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() { return { failed: true }; }
  componentDidCatch(err: unknown) {
    document.documentElement.classList.remove('ready');
    document.documentElement.dataset.failed = 'true';
    console.error('landing: a part of the page failed and shows its static version', err);
  }
  render() {
    if (!this.state.failed) return this.props.children;
    const html = this.props.sel ? snapshot?.content.querySelector(this.props.sel)?.outerHTML : snapshot?.innerHTML;
    return html ? <div className="safe" dangerouslySetInnerHTML={{ __html: html }} /> : null;
  }
}

export function Ag({ id, title }: { id: string; title: string }) {
  return <i className="ag" title={title} dangerouslySetInnerHTML={{ __html: data.agents[id] }} />;
}

export function Mark() {
  return <span className="mk-svg" dangerouslySetInnerHTML={{ __html: data.mark }} />;
}

export function Bk() {
  return (
    <>
      <i className="bk tl" aria-hidden="true" /><i className="bk tr" aria-hidden="true" />
      <i className="bk bl" aria-hidden="true" /><i className="bk brr" aria-hidden="true" />
    </>
  );
}

// Corner brackets that follow the pointer through a grid: one set per box,
// sliding from item to item (any child marked data-f), resting on `rest`
// when one is given and hidden otherwise. A mouse moves it; a touch doesn't.
// It exists only once hydrated, so a resting item draws its own brackets
// (Bk) until then.
type Geo = { x: number; y: number; w: number; h: number };
function offsetIn(el: HTMLElement, box: HTMLElement): Geo | null {
  let x = 0, y = 0;
  let n: HTMLElement | null = el;
  while (n && n !== box) { x += n.offsetLeft; y += n.offsetTop; n = n.offsetParent as HTMLElement | null; }
  return n === box ? { x, y, w: el.offsetWidth, h: el.offsetHeight } : null;
}
export function useFrame<T extends HTMLElement>(rest?: string, show = true) {
  const box = useRef<T>(null);
  const mounted = useMounted();
  const reduce = useReducedMotion();
  const [hov, setHov] = useState<string | null>(null);
  // Where the brackets are, and for which item: set in the same update as
  // the item, so they never fly in from where they last were.
  const [cur, setCur] = useState<(Geo & { key: string }) | null>(null);
  const was = useRef(false);
  const measure = (key: string | null) => {
    const b = box.current;
    const el = key && b ? b.querySelector<HTMLElement>(`[data-f="${key}"]`) : null;
    const g = el && b ? offsetIn(el, b) : null;
    return g && key ? { ...g, key } : null;
  };
  const target = hov ?? rest ?? null;
  useEffect(() => {
    const b = box.current;
    if (!b) return;
    const place = () => { const m = measure(hov ?? rest ?? null); if (m) setCur(m); };
    place();
    const ro = new ResizeObserver(place);
    ro.observe(b);
    return () => ro.disconnect();
  }, [hov, rest]);
  const visible = mounted && show && !!target && cur?.key === target;
  // From hidden, it appears where it is needed; only a move slides.
  const snap = !was.current || !!reduce;
  useEffect(() => { was.current = visible; }, [visible]);
  const fade = { duration: reduce ? 0 : visible ? 0.14 : 0.1 };
  const bind = {
    onPointerOver: (e: React.PointerEvent) => {
      if (e.pointerType !== 'mouse') return;
      const it = (e.target as Element).closest<HTMLElement>('[data-f]');
      const key = it && box.current?.contains(it) ? it.dataset.f || null : null;
      if (!key || key === hov) return;
      const m = measure(key);
      setHov(key);
      if (m) setCur(m);
    },
    onPointerLeave: () => {
      setHov(null);
      const m = measure(rest ?? null);
      if (m) setCur(m);
    },
  };
  const frame = mounted ? (
    <motion.span
      className="frame br" aria-hidden="true" initial={false}
      animate={cur ? { x: cur.x, y: cur.y, width: cur.w, height: cur.h, opacity: visible ? 1 : 0 } : { opacity: 0 }}
      transition={snap ? { duration: 0, opacity: fade } : { type: 'spring', stiffness: 520, damping: 42, mass: 0.6, opacity: fade }}
    ><Bk /></motion.span>
  ) : null;
  return { box, bind, frame, mounted };
}

export function Dot({ tone }: { tone: 'ok' | 'bad' | 'warn' | 'off' }) {
  return <i className={`dot ${tone}`} aria-hidden="true" />;
}

// A part of a section that fades up once as it enters (hidden only under
// `.ready`, so the page is whole without the script).
// `i`, its place in a row of parts that come in together, delays it a beat
// per place (set through the CSSOM), so a grid comes in one item at a time.
export function Reveal({ as: Tag = 'div', className = '', i, children, ...rest }: { as?: any; className?: string; i?: number; children?: ReactNode } & Record<string, any>) {
  const [ref, seen] = useSeen<HTMLElement>();
  useEffect(() => { if (i !== undefined) ref.current?.style.setProperty('--i', String(i)); }, [i]);
  return <Tag ref={ref} className={`rv${seen ? ' in' : ''}${className ? ' ' + className : ''}`} {...rest}>{children}</Tag>;
}

// How far the page has scrolled through an element, 0 to 1 over `offset`
// (Motion's), written to a custom property on it through the CSSOM, for CSS
// to move things with. Not set with Reduce Motion, so the CSS default (the
// part's resting state) holds.
export function useScrollVar<T extends HTMLElement>(offset: any, name = '--sp') {
  const ref = useRef<T>(null);
  const { scrollYProgress } = useScroll({ target: ref, offset });
  useEffect(() => {
    const el = ref.current;
    if (!el || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const set = (v: number) => el.style.setProperty(name, v.toFixed(4));
    set(scrollYProgress.get());
    return scrollYProgress.on('change', set);
  }, [scrollYProgress, name]);
  return ref;
}

// A command block with a copy button; the button exists only once hydrated.
export function Cmd({ id, lines, className = '' }: { id: string; lines: ReactNode[]; className?: string }) {
  const mounted = useMounted();
  const [done, setDone] = useState(false);
  const [hint, setHint] = useState('');
  const pre = useRef<HTMLPreElement>(null);
  const timer = useRef(0);
  async function copy() {
    const el = pre.current;
    if (!el) return;
    const text = Array.from(el.querySelectorAll('.ln')).map((l) => {
      const c = l.cloneNode(true) as HTMLElement;
      c.querySelectorAll('.p, .c').forEach((x) => x.remove());
      return (c.textContent || '').trim();
    }).join('\n');
    try {
      await navigator.clipboard.writeText(text);
      setDone(true);
      clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setDone(false), 2000);
    } catch {
      const r = document.createRange();
      r.selectNodeContents(el);
      const s = window.getSelection();
      s?.removeAllRanges();
      s?.addRange(r);
      setHint(/Mac|iPhone|iPad/.test(navigator.platform) ? 'Press ⌘C to copy' : 'Press Ctrl+C to copy');
    }
  }
  return (
    <div className={`cmd${className ? ' ' + className : ''}`}>
      <pre id={id} ref={pre} tabIndex={0}>{lines.map((l, i) => <span key={i}>{i > 0 ? '\n' : null}<span className="ln">{l}</span></span>)}</pre>
      <button className={`btn copy${done ? ' done' : ''}`} type="button" hidden={!mounted} onClick={copy} aria-live="polite">
        <span className="off">Copy</span><span className="on"><Dot tone="ok" />Copied</span>
      </button>
      {mounted ? <span className="vh" role="status">{hint}</span> : null}
    </div>
  );
}

export const P = () => <span className="p">$</span>;

// Smooth scrolling: the wheel and trackpad ease the page to where they send
// it (Lenis) instead of stepping it, and in-page links glide to their
// section. Touch keeps the phone's own scrolling, and Reduce Motion keeps the
// browser's. Areas that scroll sideways (the table, the console) keep their
// own scroll.
let lenis: Lenis | null = null;
export function useSmoothScroll() {
  useEffect(() => {
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    lenis = new Lenis({ autoRaf: true, lerp: 0.09, allowNestedScroll: true });
    const click = (e: MouseEvent) => {
      if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
      const a = (e.target as Element | null)?.closest?.('a[href^="#"]');
      const id = a?.getAttribute('href')?.slice(1);
      const el = id ? document.getElementById(id) : null;
      if (!el || !lenis) return;
      e.preventDefault();
      history.pushState(null, '', '#' + id);
      // From the keyboard, focus follows the link, as a jump would take it.
      const kb = e.detail === 0;
      lenis.scrollTo(el, { onComplete: () => { if (kb) { if (!el.hasAttribute('tabindex')) el.setAttribute('tabindex', '-1'); el.focus({ preventScroll: true }); } } });
    };
    document.addEventListener('click', click);
    return () => { document.removeEventListener('click', click); lenis?.destroy(); lenis = null; };
  }, []);
}
export function scrollToTop() {
  if (lenis) lenis.scrollTo(0);
  else window.scrollTo({ top: 0, behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
}
