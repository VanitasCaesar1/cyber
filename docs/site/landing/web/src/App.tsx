import { useEffect, useState } from 'react';
import { HeroCtx, Safe, useSmoothScroll } from './lib';
import { Header } from './sections/Header';
import { Cursor } from './sections/Cursor';
import { Hero } from './sections/Hero';
import { Agents, Safety } from './sections/Features';
import { Compare } from './sections/Compare';
import { Install } from './sections/Install';
import { Band, Faq, Footer } from './sections/End';

export function App() {
  const [paused, setPaused] = useState(false);
  useEffect(() => { document.documentElement.classList.add('ready'); }, []);
  useSmoothScroll();
  return (
    <HeroCtx.Provider value={{ paused, setPaused }}>
      <a className="skip" href="#install">Skip to install</a>
      <Safe sel="header.top"><Header /></Safe>
      <main>
        <Safe sel="section.hero"><Hero /></Safe>
        <Safe sel="#agents"><Agents /></Safe>
        <Safe sel="#safety"><Safety /></Safe>
        <Safe sel="#compare"><Compare /></Safe>
        <Safe sel="#install"><Install /></Safe>
        <Safe sel="#faq"><Faq /></Safe>
        <Safe sel=".band"><Band /></Safe>
      </main>
      <Safe sel="footer.foot"><Footer /></Safe>
      <Cursor />
    </HeroCtx.Provider>
  );
}
