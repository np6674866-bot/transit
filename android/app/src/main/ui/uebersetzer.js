'use strict';
// Rechnet Übersetzungen für alle Tabs; die Seite selbst ist nie zu sehen.
window.transit = {
  async compute({ job, pairs, texts }) { send('computed', { job, texts: await translator(pairs, texts) }); },
};
send('ready');
