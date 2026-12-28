'use strict';
const query = new URLSearchParams(location.search);
const target = query.get('u') ?? '';
// Fehlt die Seite ganz, hilft auch HTTP nicht.
const upgraded = query.has('http') && !['dns', 'offline'].includes(query.get('c'));
let host = target;
try { host = new URL(target).host; } catch { /* dann eben die ganze Adresse */ }

const CAUSES = {
  offline: ['Du bist offline', ['Prüf WLAN oder Netzwerkkabel.', 'Sobald die Verbindung wieder da ist, lädt die Seite von selbst.']],
  dns: ['Diese Adresse gibt es nicht', ['Prüf, ob sie richtig geschrieben ist.', 'Stimmt sie, hilft oft ein paar Minuten warten.', 'Gehen andere Seiten auch nicht, liegt es an deiner Internetverbindung.']],
  timeout: ['Die Seite antwortet nicht', ['Der Server ist überlastet oder gerade nicht erreichbar.', 'Versuch es in ein paar Minuten noch einmal.']],
  tls: ['Keine sichere Verbindung möglich', ['Der Server bietet keine gültige Verschlüsselung an.']],
  connect: ['Die Seite ist nicht erreichbar', ['Der Server nimmt gerade keine Verbindung an.', 'Versuch es in ein paar Minuten noch einmal.', 'Eine Firewall oder ein VPN kann die Verbindung verhindern.']],
};
const [title, tips] = CAUSES[navigator.onLine ? query.get('c') : 'offline'] ?? CAUSES.connect;
if (upgraded && navigator.onLine) tips.unshift('Transit hat die Seite verschlüsselt (HTTPS) geöffnet. Manche alten Seiten können das nicht.');
$('h1').textContent = title;
$('#where').textContent = host;
$('ul').append(...tips.map(textContent => el('li', { textContent })));
$('#http').hidden = !upgraded;
$('#again').onclick = () => send('retry');
$('#http').onclick = () => send('insecure', { url: target });
addEventListener('online', () => send('retry'));
