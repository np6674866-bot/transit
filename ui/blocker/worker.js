'use strict';
// Setzt Ausnahmen und den Hauptschalter und prüft, ob die Engine die Regeln wirklich anwendet.
const dnr = chrome.declarativeNetRequest;
const apply = async ({ enabled, exceptions }) => {
  const old = await dnr.getDynamicRules();
  const rules = [];
  if (!enabled) rules.push({ id: 1, priority: 1000, action: { type: 'allow' }, condition: {} });
  if (exceptions.length) {
    rules.push({ id: 2, priority: 1000, action: { type: 'allowAllRequests' },
      condition: { requestDomains: exceptions, resourceTypes: ['main_frame', 'sub_frame'] } });
  }
  await dnr.updateDynamicRules({ removeRuleIds: old.map(r => r.id), addRules: rules });
  // Nur bei entpackten Erweiterungen verfügbar, also genau bei uns.
  const probe = await dnr.testMatchOutcome({ url: 'https://ad.doubleclick.net/ddm/ad.js', initiator: 'https://beispiel.de', type: 'script' });
  return probe.matchedRules.length > 0;
};
chrome.runtime.onMessage.addListener((config, _, answer) => {
  apply(config).then(working => answer({ working }), error => answer({ working: false, error: String(error) }));
  return true;
});
