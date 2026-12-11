import { useEffect, useRef } from 'react';
import { useMounted } from '../lib';

const S = 48;
const FADE = 900;
const SKIP = 'a, button, input, [role="tab"], .term, .cmd, .facts, .works li';

type Wave = { x: number; y: number; t: number };

export function Field() {
  const mounted = useMounted();
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const cv = ref.current;
    const hero = cv?.parentElement;
    if (!cv || !hero) return;
    const fine = window.matchMedia('(hover: hover) and (pointer: fine)');
    const still = window.matchMedia('(prefers-reduced-motion: reduce)');
    if (!fine.matches || still.matches) return;
    const g = cv.getContext('2d');
    if (!g) return;
    const heat = new Map<number, number>();
    const waves: Wave[] = [];
    let w = 0, h = 0, cols = 0, rows = 0, dpr = 1;
    let px = -1, py = -1, last = 0, raf = 0, inside = false;
    let ink = '#F4F4F4', line = '#6A6A6A';
    const colours = () => {
      const cs = getComputedStyle(hero);
      ink = cs.getPropertyValue('--text').trim() || ink;
      line = cs.getPropertyValue('--edge-strong').trim() || line;
    };
    const size = () => {
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      w = hero.clientWidth; h = hero.clientHeight;
      cv.width = Math.round(w * dpr); cv.height = Math.round(h * dpr);
      cols = Math.ceil(w / S) + 1; rows = Math.ceil(h / S) + 1;
      kick();
    };
    const key = (c: number, r: number) => r * 4096 + c;
    const light = (x: number, y: number, v: number) => {
      const c = Math.floor((x + 1) / S), r = Math.floor((y + 1) / S);
      if (c < 0 || r < 0 || c >= cols || r >= rows) return;
      const k = key(c, r);
      if ((heat.get(k) ?? 0) < v) heat.set(k, v);
    };
    const trail = (x0: number, y0: number, x1: number, y1: number) => {
      const n = Math.max(1, Math.ceil(Math.hypot(x1 - x0, y1 - y0) / (S / 3)));
      for (let i = 1; i <= n; i++) light(x0 + ((x1 - x0) * i) / n, y0 + ((y1 - y0) * i) / n, 1);
    };
    const corners = (x: number, y: number, s: number, a: number) => {
      const l = 10;
      g.globalAlpha = a; g.strokeStyle = ink; g.lineWidth = 1.5;
      g.beginPath();
      g.moveTo(x, y + l); g.lineTo(x, y); g.lineTo(x + l, y);
      g.moveTo(x + s - l, y); g.lineTo(x + s, y); g.lineTo(x + s, y + l);
      g.moveTo(x + s, y + s - l); g.lineTo(x + s, y + s); g.lineTo(x + s - l, y + s);
      g.moveTo(x + l, y + s); g.lineTo(x, y + s); g.lineTo(x, y + s - l);
      g.stroke();
    };
    const draw = (now: number) => {
      raf = 0;
      const dt = last ? Math.min(now - last, 64) : 16;
      last = now;
      for (let i = waves.length - 1; i >= 0; i--) {
        const wv = waves[i];
        const p = (now - wv.t) / 1100;
        if (p >= 1) { waves.splice(i, 1); continue; }
        const rad = p * Math.max(w, h) * 0.75;
        const v = 0.85 * (1 - p);
        for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) {
          const d = Math.hypot(c * S + S / 2 - wv.x, r * S + S / 2 - wv.y);
          if (Math.abs(d - rad) < S * 0.6) { const k = key(c, r); if ((heat.get(k) ?? 0) < v) heat.set(k, v); }
        }
      }
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.clearRect(0, 0, w, h);
      const hc = inside ? Math.floor((px + 1) / S) : -9, hr = inside ? Math.floor((py + 1) / S) : -9;
      for (const [k, v0] of heat) {
        const c = k % 4096, r = Math.floor(k / 4096);
        const head = c === hc && r === hr;
        const v = head ? 1 : v0 - dt / FADE;
        if (v <= 0) { heat.delete(k); continue; }
        heat.set(k, v);
        const x = c * S, y = r * S;
        g.globalAlpha = 0.07 * v; g.fillStyle = ink; g.fillRect(x, y, S - 1, S - 1);
        g.globalAlpha = 0.9 * v; g.strokeStyle = line; g.lineWidth = 1;
        g.strokeRect(x - 0.5, y - 0.5, S, S);
      }
      if (inside) corners(hc * S + 3, hr * S + 3, S - 7, 0.9);
      g.globalAlpha = 1;
      if (heat.size || waves.length || inside) raf = requestAnimationFrame(draw);
      else last = 0;
    };
    const kick = () => { if (!raf) raf = requestAnimationFrame(draw); };
    const at = (e: PointerEvent) => { const b = hero.getBoundingClientRect(); return [e.clientX - b.left, e.clientY - b.top]; };
    const blocked = (e: PointerEvent) => !!(e.target as Element).closest?.(SKIP);
    const move = (e: PointerEvent) => {
      if (e.pointerType !== 'mouse') return;
      const [x, y] = at(e);
      hero.style.setProperty('--mx', `${x}px`);
      hero.style.setProperty('--my', `${y}px`);
      hero.classList.add('lit');
      const over = !blocked(e);
      if (over && inside) trail(px, py, x, y); else if (over) light(x, y, 1);
      inside = over; px = x; py = y;
      kick();
    };
    const leave = () => { inside = false; hero.classList.remove('lit'); kick(); };
    const down = (e: PointerEvent) => {
      if (e.pointerType !== 'mouse' || e.button !== 0 || blocked(e)) return;
      const [x, y] = at(e);
      waves.push({ x, y, t: performance.now() });
      kick();
    };
    colours(); size();
    const ro = new ResizeObserver(size);
    ro.observe(hero);
    const scheme = window.matchMedia('(prefers-color-scheme: light)');
    scheme.addEventListener('change', colours);
    hero.addEventListener('pointermove', move);
    hero.addEventListener('pointerleave', leave);
    hero.addEventListener('pointerdown', down);
    return () => {
      cancelAnimationFrame(raf); ro.disconnect();
      scheme.removeEventListener('change', colours);
      hero.removeEventListener('pointermove', move);
      hero.removeEventListener('pointerleave', leave);
      hero.removeEventListener('pointerdown', down);
      hero.classList.remove('lit');
    };
  }, [mounted]);
  return mounted ? <canvas ref={ref} className="field" aria-hidden="true" /> : null;
}
