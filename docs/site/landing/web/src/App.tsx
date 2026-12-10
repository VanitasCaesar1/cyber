import { useEffect, useState } from 'react';
import { HeroCtx, Safe, useSmoothScroll } from './lib';
import { Header } from './sections/Header';
import { Hero } from './sections/Hero';
import { Story } from './sections/Story';
import { Agents, Safety } from './sections/Features';
import { Compare } from './sections/Compare';
import { Install } from './sections/Install';
import { Band, Faq, Footer } from './sections/End';

export function App() {
  const [paused, setPaused] = useState(false);
  // `ready` goes on <html> once every part has set itself up after
  // hydration: only under it is anything hidden or unlit until shown.
  useEffect(() => { document.documentElement.classList.add('ready'); }, []);
  useSmoothScroll();
  return (
    <HeroCtx.Provider value={{ paused, setPaused }}>
      <a className="skip" href="#install">Skip to install</a>
      <Safe sel="header.top"><Header /></Safe>
      <main>
        <Safe sel="section.hero"><Hero /></Safe>
        <Safe sel="#story"><Story /></Safe>
        <Safe sel="#agents"><Agents /></Safe>
        <Safe sel="#safety"><Safety /></Safe>
        <Safe sel="#compare"><Compare /></Safe>
        <Safe sel="#install"><Install /></Safe>
        <Safe sel="#faq"><Faq /></Safe>
        <Safe sel=".band"><Band /></Safe>
      </main>
      <Safe sel="footer.foot"><Footer /></Safe>
    </HeroCtx.Provider>
  );
}
