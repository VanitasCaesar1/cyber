// The landing page's scroll controller: the header, the statement and the pinned story.
// The looks are in landing.css; without this file the page shows its static form.
// It sets data-* attributes, `inert` on the plates that are not on screen, and
// the transform of the five things that move (two plates, their contents and
// the spine). It copies the install command when Copy is pressed.
(() => {
	const $ = (s, el = document) => el.querySelector(s)
	const clamp = (v) => Math.max(0, Math.min(1, v))
	// eased share of the way from a to b
	const seg = (p, a, b) => { const t = clamp((p - a) / (b - a)); return t * t * (3 - 2 * t) }
	const reduce = matchMedia('(prefers-reduced-motion: reduce)')
	const tall = matchMedia('(min-height: 640px)')

	// The scroll budget. The story's track is 400svh, so the pinned stage travels 300svh;
	// p is the share of that travel. Each beat holds for at least 70svh and each
	// wipe takes 45svh, in which the edge crosses the whole screen.
	//   0     - .2333  Thursday holds                              70svh
	//   .2333 - .3833  night falls from the top                    45svh
	//                  (the spine changes face as the edge crosses it)
	//   .3833 - .6167  03:30 holds                                 70svh
	//   .6167 - .7667  Friday rises from the bottom                45svh
	//   .7667 - .8333  Friday holds, the rule waits                20svh
	//   .8333          Keep is pressed
	//   .8333 - .9     the rule travels into the start block       20svh
	//   .9    - 1      kept: Friday holds                          30svh
	const FALL = [0.2333, 0.3833], RISE = [0.6167, 0.7667], KEEP = 0.8333, LAND = 0.9
	// where a name in the story scrolls to: the middle of a hold; for Friday, the rule still waiting
	const hold = { thu: 0.1167, night: 0.5, fri: 0.8 }

	function start() {
		const root = document.documentElement
		const head = $('header.top'), say = $('[data-say]'), story = $('[data-story]'), copy = $('[data-copy]')
		const track = $('.track', story), stage = $('.stage', story), spine = $('.spine', story)
		const thu = $('#thu'), night = $('#night'), fri = $('#fri')
		const nightIn = $('.plate-in', night), friIn = $('.plate-in', fri)
		const slot = $('.slot', thu), land = $('.land', fri)
		const words = [...say.querySelectorAll('.w')]
		const fields = [...document.querySelectorAll('[data-field]')]
		// everything frame() needs to know about the layout, read in measure() and nowhere else
		let vh = 0, H = 0, storyTop = 0, travel = 1, sayTop = 0, sayH = 1, spans = []
		let sx = 0, sy = 0, tx = 0, ty = 0, ts = 1, cross = 0.5
		let read = 0, pinned = false, queued = 0, dirty = true, last = {}

		const measure = () => {
			dirty = false
			const y = scrollY
			vh = innerHeight
			const sr = track.getBoundingClientRect(), yr = say.getBoundingClientRect()
			storyTop = sr.top + y
			sayTop = yr.top + y
			sayH = yr.height
			// (a pinned plate is moved by transform, so there the wipes answer for it, in frame())
			spans = fields.filter((f) => !pinned || !f.matches('.plate')).map((f) => { const r = f.getBoundingClientRect(); return [f.dataset.field, r.top + y, r.bottom + y] })
			if (!pinned) return
			H = stage.offsetHeight
			travel = Math.max(1, sr.height - H)
			// the slot every pane keeps free (Thursday's never moves), and where the rule lands on Friday
			const st = stage.getBoundingClientRect(), sl = slot.getBoundingClientRect()
			sx = sl.left - st.left
			sy = sl.top - st.top
			ts = land.clientWidth ? (land.getBoundingClientRect().width - 14) / sl.width : 1
			story.style.setProperty('--land-h', (sl.height * ts).toFixed(2) + 'px')
			const fi = friIn.getBoundingClientRect(), ld = land.getBoundingClientRect()
			tx = ld.left + 14 - fi.left
			ty = ld.top - fi.top
			spine.style.width = sl.width + 'px'
			spine.style.height = sl.height + 'px'
			// the share of the first wipe at which night's edge reaches the middle of the spine
			cross = clamp((sy + sl.height / 2) / H)
		}

		const set = (el, k, v) => { if (last[k] !== v) { last[k] = v; v === null ? el.removeAttribute(k) : el.setAttribute(k, v) } }
		const move = (el, k, y) => { const v = `translate3d(0,${y.toFixed(1)}px,0)`; if (last[k] !== v) { last[k] = v; el.style.transform = v } }

		const frame = () => {
			queued = 0
			if (dirty) measure()
			const y = scrollY
			let over = 'ground'
			for (const [name, top, bottom] of spans) if (top <= y + 32 && bottom > y + 32) over = name
			if (pinned) {
				const p = clamp((y - storyTop) / travel)
				const n = seg(p, FALL[0], FALL[1]), m = seg(p, RISE[0], RISE[1]), k = seg(p, KEEP, LAND)
				move(night, 'n', (n - 1) * H)
				move(nightIn, 'ni', (1 - n) * H)
				move(fri, 'm', (1 - m) * H)
				move(friIn, 'mi', (m - 1) * H)
				const t = `translate3d(${(sx + k * (tx - sx)).toFixed(1)}px,${(sy + k * (ty - sy)).toFixed(1)}px,0) scale(${(1 + k * (ts - 1)).toFixed(4)})`
				if (last.sp !== t) { last.sp = t; spine.style.transform = t }
				set(spine, 'data-face', n > cross ? 'rule' : 'said')
				set(story, 'data-beat', m >= 1 ? 'fri' : m > 0 ? 'rise' : n >= 1 ? 'night' : n > 0 ? 'fall' : 'thu')
				set(story, 'data-kept', p >= KEEP ? '' : null)
				set(story, 'data-landed', p >= LAND ? '' : null)
				// only the plate that covers most of the screen takes focus
				const cur = m > 0.5 ? fri : n > 0.5 ? night : thu
				if (last.cur !== cur) { last.cur = cur; for (const pl of [thu, night, fri]) pl.inert = pl !== cur }
				// the header's tint follows the wipes while the stage is pinned under it
				if (y >= storyTop && y < storyTop + travel + H - 32) over = m * H > H - 32 ? 'you' : n * H > 32 ? 'night' : 'day'
			}
			set(head, 'data-over', over)
			set(head, 'data-scrolled', y > 40 ? '' : null)
			if (!reduce.matches && y + 2 * vh > sayTop && y < sayTop + sayH + vh) {
				const k = Math.round(clamp((0.8 * vh - (sayTop - y)) / (sayH + 0.35 * vh)) * words.length)
				for (let i = Math.min(k, read); i < Math.max(k, read); i++) words[i].toggleAttribute('data-read', i < k)
				read = k
			}
		}
		const queue = () => (queued ||= requestAnimationFrame(frame))
		const resized = () => { dirty = true; queue() }

		const setup = () => {
			say.toggleAttribute('data-say-on', !reduce.matches)
			for (const w of words) w.removeAttribute('data-read')
			read = 0
			pinned = !reduce.matches && tall.matches
			story.toggleAttribute('data-story-on', pinned)
			if (!pinned) {
				for (const el of [night, nightIn, fri, friIn, spine]) el.removeAttribute('style')
				for (const k of ['data-beat', 'data-kept', 'data-landed']) story.removeAttribute(k)
				spine.removeAttribute('data-face')
				story.style.removeProperty('--land-h')
				for (const pl of [thu, night, fri]) pl.inert = false
			}
			last = {}
			dirty = true
			frame()
		}

		root.dataset.js = ''
		head.setAttribute('data-fixed', '')
		addEventListener('scroll', queue, { passive: true })
		addEventListener('resize', resized)
		// anything that changes the page's height (an answer opening, the glass mounting) moves what is below it
		new ResizeObserver(resized).observe(document.body)
		reduce.addEventListener('change', setup)
		tall.addEventListener('change', setup)
		// A name in the pinned story scrolls to that plate's hold.
		story.addEventListener('click', (e) => {
			const a = e.target.closest('a.when')
			if (!a || !pinned) return
			e.preventDefault()
			scrollTo({ top: storyTop + hold[a.hash.slice(1)] * travel, behavior: 'smooth' })
		})
		// Copy says what happened. When the clipboard refuses, the command is selected instead.
		const cmd = $('.cmdrow .c'), status = $('[data-copy-say]')
		let timer = 0
		copy.addEventListener('click', async () => {
			let ok = true
			try { await navigator.clipboard.writeText(cmd.textContent) } catch { ok = false }
			if (ok) copy.dataset.copied = ''
			else {
				const r = document.createRange()
				r.selectNodeContents(cmd)
				const s = getSelection()
				s.removeAllRanges()
				s.addRange(r)
			}
			status.textContent = ok ? 'Copied' : 'Could not copy. The command is selected.'
			clearTimeout(timer)
			timer = setTimeout(() => { delete copy.dataset.copied; status.textContent = '' }, ok ? 1600 : 4000)
		})
		setup()
	}

	if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true })
	else start()
})()
