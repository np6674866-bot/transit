'use strict';
// Verbindet die Leiste von Transit mit dem Blocker in der Engine.
addEventListener('message', e => {
  if (e.origin !== 'http://transit.localhost' || !e.data?.blocker) return;
  chrome.runtime.sendMessage(e.data.blocker, answer => {
    parent.postMessage({ blockerAnswer: answer ?? { working: false, error: chrome.runtime.lastError?.message } }, e.origin);
  });
});
parent.postMessage({ blockerHere: true }, 'http://transit.localhost');
