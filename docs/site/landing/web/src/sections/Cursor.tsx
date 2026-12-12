import { useEffect, useRef, useState } from 'react';
import { motion, useSpring } from 'motion/react';
import { Bk } from '../lib';

const HIT = 'a, button, [role="tab"], summary, input, select, textarea';
const OWN = '.hero, [data-f]';
const FREE = 22;
const PAD = 6;
const SPRING = { stiffness: 620, damping: 44, mass: 0.5 };

export function Cursor() {
  const [on, setOn] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const x = useSpring(0, SPRING);
  const y = useSpring(0, SPRING);
  const w = useSpring(FREE, SPRING);
  const h = useSpring(FREE, SPRING);
  const o = useSpring(0, { stiffness: 900, damping: 60 });
  const s = useSpring(1, { stiffness: 1400, damping: 50 });
  useEffect(() => {
    const fine = window.matchMedia('(hover: hover) and (pointer: fine)');
    const still = window.matchMedia('(prefers-reduced-motion: reduce)');
    const check = () => setOn(fine.matches && !still.matches);
    check();
    fine.addEventListener('change', check);
    still.addEventListener('change', check);
    return () => { fine.removeEventListener('change', check); still.removeEventListener('change', check); };
  }, []);
  useEffect(() => {
    if (!on) return;
    let shown = false;
    let held: Element | null = null;
    let cx = 0, cy = 0;
    let under: Element | null = null;
    const ink = (t: Element | null) => {
      if (t === under || !box.current) return;
      under = t;
      const c = t ? getComputedStyle(t).getPropertyValue('--text').trim() : '';
      if (c) box.current.style.setProperty('--text', c);
      else box.current.style.removeProperty('--text');
    };
    const put = (nx: number, ny: number, nw: number, nh: number) => {
      if (!shown) { x.jump(nx); y.jump(ny); w.jump(nw); h.jump(nh); }
      else { x.set(nx); y.set(ny); w.set(nw); h.set(nh); }
      shown = true;
      o.set(1);
    };
    const hide = () => { shown = false; held = null; o.set(0); };
    const frame = (el: Element) => {
      const b = el.getBoundingClientRect();
      put(b.left - PAD, b.top - PAD, b.width + PAD * 2, b.height + PAD * 2);
    };
    const place = (t: Element | null) => {
      ink(t);
      const hit = t?.closest?.(HIT) ?? null;
      if (hit) {
        const b = hit.getBoundingClientRect();
        if (b.width <= 520 && b.height <= 160) { held = hit; frame(hit); return; }
      }
      held = null;
      if (t?.closest?.(OWN)) { hide(); return; }
      put(cx - FREE / 2, cy - FREE / 2, FREE, FREE);
    };
    const move = (e: PointerEvent) => {
      if (e.pointerType !== 'mouse') { hide(); return; }
      cx = e.clientX; cy = e.clientY;
      place(e.target as Element);
    };
    const out = (e: MouseEvent) => { if (!e.relatedTarget) hide(); };
    const scroll = () => { if (held) frame(held); else if (shown) place(document.elementFromPoint(cx, cy)); };
    const down = (e: PointerEvent) => { if (e.pointerType === 'mouse') s.set(0.9); };
    const up = () => s.set(1);
    window.addEventListener('pointermove', move, { passive: true });
    window.addEventListener('pointerdown', down, { passive: true });
    window.addEventListener('pointerup', up, { passive: true });
    window.addEventListener('scroll', scroll, { passive: true });
    document.addEventListener('mouseout', out);
    return () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerdown', down);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('scroll', scroll);
      document.removeEventListener('mouseout', out);
    };
  }, [on]);
  if (!on) return null;
  return (
    <motion.div ref={box} className="br cur" aria-hidden="true" style={{ x, y, width: w, height: h, opacity: o, scale: s }}>
      <Bk />
    </motion.div>
  );
}
