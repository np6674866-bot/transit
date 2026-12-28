'use strict';
// Übersetzt für alle Tabs in einem einzigen Worker. Er entsteht beim ersten Auftrag und
// verschwindet kurz nach dem letzten: arbeitend braucht er mehrere hundert MB, sonst nichts.
const translator = (() => {
  const REST = 8000;
  let worker = null;
  let loaded = new Set();
  let ready = Promise.resolve();
  let next = 1;
  let idle = 0;
  const open = new Map();
  const bytes = async path => {
    const answer = await fetch(path);
    if (!answer.ok) throw new Error(path);
    return answer.arrayBuffer();
  };
  const quit = () => {
    worker?.terminate();
    worker = null;
    loaded = new Set();
    for (const job of open.values()) job(null);
    open.clear();
  };
  const start = async () => {
    const [glue, own, wasm] = await Promise.all([bytes('bergamot.js'), bytes('translator-worker.js'), bytes('bergamot.wasm')]);
    const url = URL.createObjectURL(new Blob([own, '\n', glue], { type: 'text/javascript' }));
    worker = new Worker(url);
    URL.revokeObjectURL(url);
    worker.onmessage = ({ data }) => {
      const job = open.get(data.job);
      if (!job) { if (data.error) quit(); return; }
      open.delete(data.job);
      job(data.texts ?? null);
    };
    worker.onerror = quit;
    worker.postMessage({ wasm }, [wasm]);
  };
  const prepare = async pairs => {
    // Wechselt die Sprache, fliegt das alte Modell mitsamt dem Worker raus.
    if (worker && [...loaded].some(p => !pairs.includes(p))) quit();
    if (!worker) await start();
    for (const pair of pairs) {
      if (loaded.has(pair)) continue;
      const [model, lex, vocab] = await Promise.all(['model', 'lex', 'vocab'].map(f => bytes(`sprachen/${pair}/${f}`)));
      worker.postMessage({ pair, model, lex, vocab }, [model, lex, vocab]);
      loaded.add(pair);
    }
  };
  // Aufträge laufen der Reihe nach, damit nie zwei Sprachen zugleich geladen sind.
  return (pairs, texts) => {
    clearTimeout(idle);
    const result = ready.then(async () => {
      clearTimeout(idle);
      await prepare(pairs);
      const job = next++;
      return new Promise(done => { open.set(job, done); worker.postMessage({ job, pairs, texts }); });
    }).catch(() => { quit(); return null; });
    ready = result.then(() => { clearTimeout(idle); idle = setTimeout(quit, REST); });
    return result;
  };
})();
