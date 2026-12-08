// The landing page's glass. landing.html is complete without this script: every
// part below is an island that reads its words and links from the plain HTML it
// replaces (an element with a data-glass attribute), so the text lives in one
// place, and a browser without JavaScript or WebGL2 shows the page as written.
// Nothing here loads anything: no fetch, no font, no image from another host.
//
//   nav     the header's links, each a glass button
//   cta     the hero's two links: a glass button in the page's --you and a clear one
//   copy    a copy button at the end of a command line (an empty span in the HTML)
//   install the install methods: glass tabs over one card of commands
//   cards   a list of cards, each a glass card
//   links   related links in one glass capsule (a button group)
//   badge   one short word in glass
//   faq     questions: <details> become glass tiles that part to open
//
// And Motion moves the paper: the hero (hero.ts: the clip, the seal, the layers) and the rest
// of the page (art.ts: the peeking hippos, the cards' arrival, the drifting discs).
//
// The components are Liquid Glass (src/components/liquid-glass, MIT, copied
// verbatim from github.com/bilalgursen/liquid-glass; see LICENSE there).

import './glass.css'

import { StrictMode, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'

import { startArt } from './art'
import { startHero } from './hero'
import { Cards, Copy, Cta, Faq, GlassBadge, GlassToaster, Install, Links, Nav, type Link, type Method } from './islands'

const links = (root: Element): Link[] =>
  [...root.querySelectorAll('a')].map((a) => ({
    href: a.getAttribute('href') ?? '#',
    html: a.innerHTML,
    label: a.getAttribute('aria-label') ?? a.textContent?.trim() ?? '',
    go: a.classList.contains('go'),
    btn: a.classList.contains('btn'),
  }))

function mount(el: Element, node: ReactNode) {
  el.setAttribute('data-glass-on', '')
  createRoot(el).render(<StrictMode>{node}</StrictMode>)
}

function start() {
  const hero = document.querySelector<HTMLElement>('.hero')
  if (hero) startHero(hero)
  for (const el of document.querySelectorAll('[data-glass]')) {
    const kind = el.getAttribute('data-glass')
    if (kind === 'nav' || kind === 'cta') {
      const items = links(el)
      mount(el, kind === 'nav' ? <Nav items={items} /> : <Cta items={items} />)
    } else if (kind === 'copy') {
      const line = el.parentElement?.querySelector('.cmdline')
      const text = line?.querySelector('.c')?.textContent?.trim()
      if (text) mount(el, <Copy text={text} label={line?.getAttribute('aria-label') ?? text} />)
    } else if (kind === 'install') {
      const methods: Method[] = [...el.querySelectorAll('[data-tab]')].map((row) => ({
        tab: row.getAttribute('data-tab') ?? '',
        label: row.querySelector('.in-k')?.innerHTML ?? '',
        commands: [...row.querySelectorAll('.cmdline')].map((c) => ({
          text: c.querySelector('.c')?.textContent?.trim() ?? '',
          prompt: !!c.querySelector('.p'),
        })),
      }))
      const heading = el.querySelector('h2')?.textContent ?? 'Install'
      const more = el.querySelector('.in-more')?.innerHTML ?? ''
      if (methods.length) mount(el, <Install heading={heading} methods={methods} more={more} />)
    } else if (kind === 'cards') {
      const items = [...el.children].map((li) => li.innerHTML)
      mount(el, <Cards items={items} />)
    } else if (kind === 'links') {
      mount(el, <Links label={el.getAttribute('aria-label') ?? 'Links'} items={links(el)} />)
    } else if (kind === 'badge') {
      const word = el.textContent?.trim()
      if (word) mount(el, <GlassBadge className="g-badge w-20! bg-[var(--you)]! text-[var(--you-ink)]">{word}</GlassBadge>)
    } else if (kind === 'faq') {
      const items = [...el.querySelectorAll('details')].map((d) => ({
        q: d.querySelector('summary')?.textContent?.trim() ?? '',
        a: [...d.children].filter((c) => c.tagName !== 'SUMMARY').map((c) => c.outerHTML).join(''),
        open: d.open,
      }))
      mount(el, <Faq items={items} />)
    }
  }
  // One toaster for the page, for the rare copy that fails.
  const host = document.createElement('div')
  host.setAttribute('data-glass-toaster', '')
  document.body.append(host)
  createRoot(host).render(<GlassToaster side="bottom" align="end" aria-label="Notifications" />)
  startArt()
}

if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true })
else start()
