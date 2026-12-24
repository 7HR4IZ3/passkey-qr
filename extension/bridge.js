// Runs next to the page, out of its reach. Passes messages between page.js and
// background.js, and vouches for facts that the page could lie about.
'use strict';

const REQUEST = 'passkey-qr:request';
const RESPONSE = 'passkey-qr:response';

const ports = new Map();

function respond(message) {
  window.dispatchEvent(new CustomEvent(RESPONSE, { detail: JSON.stringify(message) }));
}

// A frame from another site could show its request under the wrong address, so
// only pages, and frames that share the page's origin, are handled.
function sharesOriginWithAncestors() {
  try {
    for (let w = window; w !== w.parent; w = w.parent) {
      if (w.parent.location.origin !== window.location.origin) return false;
    }
    return true;
  } catch {
    return false; // reading another origin's location throws
  }
}

window.addEventListener(REQUEST, (event) => {
  let message;
  try {
    message = JSON.parse(event.detail);
  } catch {
    return;
  }
  const { id, type, publicKey } = message;

  if (type === 'cancel') {
    ports.get(id)?.disconnect();
    ports.delete(id);
    return;
  }
  if ((type !== 'get' && type !== 'create') || typeof id !== 'string' || ports.has(id)) return;
  if (!sharesOriginWithAncestors() || document.visibilityState !== 'visible') return;

  let port;
  try {
    port = browser.runtime.connect({ name: 'request' });
  } catch {
    return; // the extension was updated or removed
  }
  ports.set(id, port);
  port.onMessage.addListener((answer) => {
    ports.delete(id);
    port.disconnect();
    respond({ ...answer, id });
  });
  port.onDisconnect.addListener(() => {
    if (ports.delete(id)) respond({ id, type: 'native' });
  });
  respond({ id, type: 'accepted' });
  port.postMessage({ type, publicKey });
});
