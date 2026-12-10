// Cyber's landing page script (docs/designs/landing.md). It is loaded with
// defer, so it never holds up the first paint; what the CSS needs before it
// runs sits under @media (scripting: enabled). Once the page is parsed, React
// hydrates the prerendered page (landing.html) and the parts come alive. The
// page is complete without it.
import './styles.css';
import { hydrateRoot } from 'react-dom/client';
import { App } from './App';
import { Safe, keepSnapshot } from './lib';

function start() {
  const root = document.getElementById('root');
  if (!root) return;
  keepSnapshot(root);
  hydrateRoot(root, <Safe><App /></Safe>, {
    // A mismatch between the server's HTML and the first client render: React
    // recovers by rendering on the client. Say so, so the browser pass fails.
    onRecoverableError: (err) => {
      document.documentElement.dataset.hydration = 'recovered';
      console.error('landing: hydration recovered', err);
    },
  });
}
if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start);
else start();
