// The hero's motion, with Motion (motion.dev, MIT). The hero is complete without it:
// the still frame of the clip, the seal and the hills are in the HTML. With it:
//
//   arrival  the headline a line at a time, then the words, then the night is set out
//            layer by layer: the paper disc, the window, the hills, the stars, and the
//            seal pressed on last like a stamp
//   the clip a young hippo walks out of the dark toward you, once, and stays there
//            looking at you; pointing at the window walks it out again
//   scroll   the layers part at their own speeds as the hero leaves, and the words dim
//   the seal turns once a minute; the page's scroll turns it faster, either way
//   pointer  the layers lean toward a fine pointer, a little each, like paper cut-outs
//
// Under prefers-reduced-motion none of this runs and the page shows the still.

import { animate, hover, motionValue, scroll, spring, springValue, stagger } from 'motion'

const EXPO = [0.16, 1, 0.3, 1] as const

export function startHero(hero: HTMLElement) {
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return
  const fig = hero.querySelector<HTMLElement>('[data-montage]')
  if (!fig) return
  const $ = <T extends Element = HTMLElement>(sel: string, root: ParentNode = hero) => root.querySelector<T>(sel)
  const $$ = <T extends Element = HTMLElement>(sel: string, root: ParentNode = hero) => [...root.querySelectorAll<T>(sel)]

  const lines = $$('h1 .h1a, h1 .h1b')
  const words = $$('.intro, .act')
  const back = $<SVGSVGElement>('.mt-back')
  const rim = $<SVGCircleElement>('.p-rim')
  const stars = $$<SVGElement>('.p-stars > *')
  const moon = $('[data-moon]')
  const frame = $('[data-frame]')
  const still = $<HTMLImageElement>('.mt-still')
  const hills = $$<SVGPathElement>('.mt-front path')
  const seal = $('[data-seal]')
  const ring = $<SVGSVGElement>('.seal-ring')
  const mark = $<SVGSVGElement>('.seal-mark')
  const cap = $('.mt-cap')
  if (!back || !rim || !moon || !frame || !still || !seal || !ring || !mark || !cap) return

  // The starting state, set in the same frame that turns off the CSS fallback (landing.css: .hero:not([data-motion])).
  const set = (els: (Element | null)[], style: Partial<Record<string, string>>) =>
    els.forEach((el) => el && Object.assign((el as HTMLElement).style, style))
  set(lines, { opacity: '0', transform: 'translateY(.3em)', filter: 'blur(10px)' })
  set(words, { opacity: '0', transform: 'translateY(16px)' })
  set([moon], { opacity: '0', transform: 'scale(.86)' })
  set([back, cap], { opacity: '0' })
  set([seal], { opacity: '0', transform: 'scale(1.7) rotate(-28deg)' })
  for (const p of [rim, ...stars, ...hills]) p.style.transformBox = 'fill-box'
  rim.style.transformOrigin = '50% 50%'
  hero.setAttribute('data-motion', '')

  // The clip: loaded now, played when the window opens. If it is not ready by then, the still stays
  // and the clip waits for a pointer.
  const video = document.createElement('video')
  video.muted = true
  video.defaultMuted = true
  video.playsInline = true
  video.preload = 'auto'
  video.setAttribute('aria-hidden', 'true')
  video.setAttribute('tabindex', '-1')
  video.src = 'media/hippo-night.mp4'
  frame.append(video)
  let ready = false
  video.addEventListener('canplaythrough', () => (ready = true), { once: true })
  const walk = () => {
    if (!ready) return
    video.currentTime = 0
    void video.play().then(
      () => {
        animate(video, { opacity: 1 }, { duration: 0.35 })
        animate(still, { opacity: 0 }, { duration: 0.35 })
      },
      () => {},
    )
  }

  // Arrival.
  animate(lines, { opacity: 1, y: ['.3em', '0em'], filter: 'blur(0px)' }, { duration: 0.9, ease: EXPO, delay: stagger(0.11) })
  animate(words, { opacity: 1, y: [16, 0] }, { duration: 0.8, ease: EXPO, delay: stagger(0.1, { startDelay: 0.26 }) })
  animate(back, { opacity: 1 }, { duration: 0.5, delay: 0.2 })
  animate(rim, { scale: [0.6, 1] }, { type: spring, stiffness: 90, damping: 14, delay: 0.2 })
  animate(hills, { y: [70, 0] }, { duration: 1.1, ease: EXPO, delay: stagger(0.12, { startDelay: 0.3 }) })
  animate(stars, { opacity: [0, 1], scale: [0, 1] }, { type: spring, stiffness: 260, damping: 12, delay: stagger(0.08, { startDelay: 0.9, from: 'center' }) })
  animate(moon, { opacity: 1, scale: [0.86, 1] }, { duration: 1.1, ease: EXPO, delay: 0.35 }).then(() => {
    if (ready) walk()
    else video.addEventListener('canplaythrough', walk, { once: true })
    // past 2.5s a late clip would start over the still on its own; leave it for the pointer instead
    setTimeout(() => video.removeEventListener('canplaythrough', walk), 2500)
  })
  animate(seal, { opacity: 1, scale: [1.7, 1], rotate: [-28, 0] }, { type: spring, stiffness: 320, damping: 17, delay: 1.05 })
  animate(cap, { opacity: [0, 1], y: [14, 0] }, { duration: 0.7, ease: EXPO, delay: 1.3 })

  // Pointing at the window walks the hippo out again, once it has finished.
  hover(fig, () => {
    if (video.ended) walk()
  })

  // The seal: once a minute on its own; the page's scroll turns it faster, backwards when you scroll up.
  const turn = animate(ring, { rotate: [0, 360] }, { duration: 60, ease: 'linear', repeat: Infinity })
  const push = motionValue(0)
  const pushed = springValue(push, { stiffness: 140, damping: 26 })
  pushed.on('change', (v) => (turn.speed = 1 + v))
  let rest = 0
  scroll((_: number, info: { y: { velocity: number } }) => {
    push.set(Math.max(-14, Math.min(14, info.y.velocity / 120)))
    clearTimeout(rest)
    rest = window.setTimeout(() => push.set(0), 90)
  })
  hover(seal, () => {
    animate(mark, { rotate: [0, -14, 11, -6, 3, 0] }, { duration: 0.7, ease: 'easeOut' })
  })

  // Leaving: each layer at its own speed, the words dimming first.
  const out = { target: hero, offset: ['start start', 'end start'] as ['start start', 'end start'] }
  scroll(animate(back, { y: [0, 90] }, { ease: 'linear' }), out)
  scroll(animate(frame, { y: ['0%', '9%'], scale: [1, 1.08] }, { ease: 'linear' }), out)
  scroll(animate(seal, { y: [0, -70] }, { ease: 'linear' }), out)
  scroll(animate([...lines, ...words], { opacity: [1, 0.15] }, { ease: 'linear' }), { target: hero, offset: ['start start', 'end 20%'] })

  // Leaning toward a fine pointer: the far layers least, the stamp most.
  if (matchMedia('(pointer: fine)').matches) {
    const px = motionValue(0)
    const py = motionValue(0)
    const sx = springValue(px, { stiffness: 120, damping: 20 })
    const sy = springValue(py, { stiffness: 120, damping: 20 })
    const layers: [HTMLElement | SVGElement, number][] = [[back, 6], [moon, 12], [seal, 22], [cap, 8]]
    const lean = () => {
      for (const [el, k] of layers) el.style.translate = `${(sx.get() * k).toFixed(2)}px ${(sy.get() * k).toFixed(2)}px`
    }
    sx.on('change', lean)
    sy.on('change', lean)
    hero.addEventListener('pointermove', (e) => {
      const r = fig.getBoundingClientRect()
      px.set(Math.max(-1, Math.min(1, (e.clientX - (r.left + r.width / 2)) / r.width)))
      py.set(Math.max(-1, Math.min(1, (e.clientY - (r.top + r.height / 2)) / r.height)))
    })
    hero.addEventListener('pointerleave', () => {
      px.set(0)
      py.set(0)
    })
  }
}
