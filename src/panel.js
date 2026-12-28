// Läuft nur in der Claude-Seitenleiste. Legt Text oder Bilder in Claudes Eingabefeld
// (abgeschickt wird vom Nutzer) und erkennt die Aufforderung "@bildschirm".
(() => {
  'use strict';
  const KEY = '$MARKER';
  if (location.hostname !== 'claude.ai' || window.top !== window || window[KEY + 'p']) return;
  const post = window.ipc.postMessage;
  const { stringify } = JSON;
  // Der Schlüssel zeigt dem Browser, dass die Bitte von hier kommt und nicht von der Seite.
  const send = msg => post(stringify({ ...msg, key: KEY }));
  const wait = ms => new Promise(done => setTimeout(done, ms));

  const composer = async () => {
    for (let i = 0; i < 80; i++) {
      const box = document.querySelector('div[contenteditable="true"], textarea');
      if (box) return box;
      await wait(250);
    }
    return null;
  };
  const pictureFile = async base64 => {
    const bytes = Uint8Array.from(atob(base64), c => c.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes]));
    const scale = Math.min(1, 1600 / Math.max(image.width, image.height));
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(image.width * scale);
    canvas.height = Math.round(image.height * scale);
    canvas.getContext('2d').drawImage(image, 0, 0, canvas.width, canvas.height);
    image.close();
    const blob = await new Promise(done => canvas.toBlob(done, 'image/jpeg', .88));
    canvas.width = canvas.height = 0;
    return new File([blob], 'Bildschirm.jpg', { type: 'image/jpeg' });
  };
  const attach = (box, file) => {
    const data = new DataTransfer();
    data.items.add(file);
    // Wie Einfügen mit Strg+V. Nimmt die Seite es an, unterdrückt sie die Standardwirkung.
    const paste = new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true });
    if (!box.dispatchEvent(paste)) return true;
    const input = document.querySelector('input[type="file"]');
    if (!input) return false;
    input.files = data.files;
    input.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  };

  Object.defineProperty(window, KEY + 'p', {
    value: Object.freeze({
      async give(kind, content) {
        let ok = false;
        try {
          const box = await composer();
          if (box) {
            box.focus();
            ok = kind === 'text'
              ? document.execCommand('insertText', false, content)
              : attach(box, await pictureFile(content));
          }
        } catch { /* ok bleibt false */ }
        send({ t: 'given', ok, kind });
      },
    }),
  });

  let asked = false;
  addEventListener('input', e => {
    if (!e.isTrusted) return;
    const box = e.target.closest?.('[contenteditable="true"], textarea');
    if (!box) return;
    const wants = /@(bildschirm|screen)\b/i.test(box.value ?? box.innerText);
    if (wants && !asked) send({ t: 'screen' });
    asked = wants;
  }, true);
})();
