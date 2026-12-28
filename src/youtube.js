// YouTube lädt weitere Videos erst, wenn das Ende der Liste schon zu sehen ist, und
// Vorschaubilder erst kurz vor dem Erscheinen. Hier erfährt es davon früher, sodass beim
// Scrollen immer eine Ladung im Voraus da ist. Alle anderen Beobachtungen bleiben unberührt:
// an ihnen hängt etwa, welches Short gerade läuft.
(() => {
  'use strict';
  if (window.top !== window) return;
  const AHEAD = { 'YTD-CONTINUATION-ITEM-RENDERER': 3200, 'YT-IMG-SHADOW': 1600, IMG: 1600 };
  const Native = window.IntersectionObserver;
  const inside = new WeakMap();
  const Early = class IntersectionObserver extends Native {
    constructor(callback, options = {}) {
      super(callback, options);
      inside.set(this, { callback, options, early: new Map() });
    }
    observe(target) {
      const { callback, options, early } = inside.get(this);
      const ahead = AHEAD[target?.tagName];
      if (!ahead || options.root || location.pathname.startsWith('/shorts')) return super.observe(target);
      if (!early.has(ahead)) {
        early.set(ahead, new Native(entries => callback.call(this, entries, this),
          { threshold: options.threshold ?? 0, rootMargin: `${ahead}px 0px` }));
      }
      early.get(ahead).observe(target);
    }
    unobserve(target) {
      super.unobserve(target);
      for (const o of inside.get(this).early.values()) o.unobserve(target);
    }
    disconnect() {
      super.disconnect();
      for (const o of inside.get(this).early.values()) o.disconnect();
    }
    takeRecords() {
      return [super.takeRecords(), ...[...inside.get(this).early.values()].map(o => o.takeRecords())].flat();
    }
  };
  Object.defineProperty(window, 'IntersectionObserver', { value: Early, writable: true, configurable: true });
})();
