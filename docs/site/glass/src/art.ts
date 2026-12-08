// The page's paper, moved with Motion (motion.dev, MIT). Everything here is caused by the
// reader's scroll or pointer, and none of it runs under prefers-reduced-motion:
//
//   peeks   the hippo over the statement's horizon and the one over the footer's edge rise
//           into view as you reach them, and their eyes follow a fine pointer
//   cards   the agents' and 1.0's glass cards arrive one after another
//   discs   the paper suns and moons drift a little slower than the page

import { animate, inView, motionValue, scroll, spring, springValue, stagger } from 'motion'

export function startArt() {
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return

  // Peeks: hidden below their horizon until the reader gets there.
  for (const peek of document.querySelectorAll<SVGGElement>('[data-peek]')) {
    peek.style.transformBox = 'fill-box'
    animate(peek, { y: 70 }, { duration: 0 })
    inView(
      peek.closest('svg') ?? peek,
      () => {
        animate(peek, { y: 0 }, { type: spring, stiffness: 170, damping: 13, delay: 0.15 })
      },
      { amount: 0.6 },
    )
  }

  // Eyes that follow a fine pointer, a few units at most.
  if (matchMedia('(pointer: fine)').matches) {
    const eyes = [...document.querySelectorAll<SVGGElement>('.sh-eyes, .sh-glint, .fp-eyes, .fp-glint')]
    const lx = motionValue(0)
    const ly = motionValue(0)
    const sx = springValue(lx, { stiffness: 200, damping: 22 })
    const sy = springValue(ly, { stiffness: 200, damping: 22 })
    const look = () => {
      for (const e of eyes) e.style.translate = `${sx.get().toFixed(2)}px ${sy.get().toFixed(2)}px`
    }
    sx.on('change', look)
    sy.on('change', look)
    addEventListener(
      'pointermove',
      (ev) => {
        // the nearest pair on screen decides where both look; far away they look straight ahead
        const head = eyes.find((e) => {
          const r = e.getBoundingClientRect()
          return r.bottom > 0 && r.top < innerHeight
        })
        if (!head) return
        const r = head.getBoundingClientRect()
        const dx = ev.clientX - (r.left + r.width / 2)
        const dy = ev.clientY - (r.top + r.height / 2)
        const d = Math.hypot(dx, dy) || 1
        const k = Math.min(1, d / 240) * 3.2
        lx.set((dx / d) * k)
        ly.set((dy / d) * k)
      },
      { passive: true },
    )
  }

  // Cards: one after another, the first time they come into view.
  for (const list of document.querySelectorAll<HTMLElement>('.ag-grid, .plan')) {
    inView(
      list,
      () => {
        animate([...list.children], { opacity: [0, 1], y: [28, 0] }, { duration: 0.7, ease: [0.16, 1, 0.3, 1], delay: stagger(0.07) })
      },
      { amount: 0 },
    )
  }

  // Discs: a little slower than the page.
  const drift: [string, string, number][] = [
    ['.agents', '.aa-disc, .aa-ring', 90],
    ['.agents', '.aa-disc2', 50],
    ['.next', '.na-sun', 80],
    ['.next', '.na-sun2', 40],
  ]
  for (const [sel, parts, dist] of drift) {
    const section = document.querySelector<HTMLElement>(sel)
    if (!section) continue
    for (const el of section.querySelectorAll<SVGElement>(parts)) {
      scroll(animate(el, { y: [dist, -dist] }, { ease: 'linear' }), { target: section, offset: ['start end', 'end start'] })
    }
  }
}
