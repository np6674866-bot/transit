'use strict';
const query = new URLSearchParams(location.search);
const target = query.get('u') ?? '';
// Fehlt die Seite ganz, hilft auch HTTP nicht.
const upgraded = query.has('http') && !['dns', 'offline'].includes(query.get('c'));
let host = target;
try { host = new URL(target).host; } catch { /* dann eben die ganze Adresse */ }

const CAUSES = {
  offline: [T('Du bist offline'), [T('Prüf WLAN oder Netzwerkkabel.'), T('Sobald die Verbindung wieder da ist, lädt die Seite von selbst.')]],
  dns: [T('Diese Adresse gibt es nicht'), [T('Prüf, ob sie richtig geschrieben ist.'), T('Stimmt sie, hilft oft ein paar Minuten warten.'), T('Gehen andere Seiten auch nicht, liegt es an deiner Internetverbindung.')]],
  timeout: [T('Die Seite antwortet nicht'), [T('Der Server ist überlastet oder gerade nicht erreichbar.'), T('Versuch es in ein paar Minuten noch einmal.')]],
  tls: [T('Keine sichere Verbindung möglich'), [T('Der Server bietet keine gültige Verschlüsselung an.')]],
  connect: [T('Die Seite ist nicht erreichbar'), [T('Der Server nimmt gerade keine Verbindung an.'), T('Versuch es in ein paar Minuten noch einmal.'), T('Eine Firewall oder ein VPN kann die Verbindung verhindern.')]],
};
const [title, tips] = CAUSES[navigator.onLine ? query.get('c') : 'offline'] ?? CAUSES.connect;
if (upgraded && navigator.onLine) tips.unshift(T('Transit hat die Seite verschlüsselt (HTTPS) geöffnet. Manche alten Seiten können das nicht.'));
$('h1').textContent = title;
$('#where').textContent = host;
$('ul').append(...tips.map(textContent => el('li', { textContent })));
$('#http').hidden = !upgraded;
$('#again').onclick = () => send('retry');
$('#http').onclick = () => send('insecure', { url: target });
addEventListener('online', () => send('retry'));
