// Runs inside the page. Replaces navigator.credentials.get() and create() for
// passkey requests and hands them to bridge.js. Anything the extension cannot
// or should not handle goes to the browser's own implementation.
(() => {
  'use strict';
  if (!window.PublicKeyCredential || !window.CredentialsContainer) return;

  const REQUEST = 'passkey-qr:request';
  const RESPONSE = 'passkey-qr:response';

  const proto = CredentialsContainer.prototype;
  const nativeGet = proto.get;
  const nativeCreate = proto.create;
  const nativeCapabilities = PublicKeyCredential.getClientCapabilities;

  // ------------------------------------------------------------- encoding

  const isBuffer = (value) =>
    ArrayBuffer.isView(value) || Object.prototype.toString.call(value) === '[object ArrayBuffer]';

  function toBase64url(source) {
    const bytes = ArrayBuffer.isView(source)
      ? new Uint8Array(source.buffer, source.byteOffset, source.byteLength)
      : new Uint8Array(source);
    let binary = '';
    for (const byte of bytes) binary += String.fromCharCode(byte);
    return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }

  function fromBase64url(text) {
    const binary = atob(text.replace(/-/g, '+').replace(/_/g, '/'));
    return Uint8Array.from(binary, (c) => c.charCodeAt(0)).buffer;
  }

  // Copies request options, with binary values as base64url text.
  function encode(value) {
    if (isBuffer(value)) return toBase64url(value);
    if (Array.isArray(value)) return value.map(encode);
    if (value && typeof value === 'object') {
      const copy = {};
      for (const key in value) {
        if (value[key] !== undefined && value[key] !== null) copy[key] = encode(value[key]);
      }
      return copy;
    }
    return value;
  }

  // ------------------------------------------------------------- response

  // Writable, because some sites (GitHub) replace toJSON() on the result.
  function define(target, values) {
    for (const [name, value] of Object.entries(values)) {
      Object.defineProperty(target, name, {
        value, enumerable: typeof value !== 'function', configurable: true, writable: true,
      });
    }
    return target;
  }

  const bufferOrNull = (text) => (text === undefined ? null : fromBase64url(text));

  function extensionResults(json) {
    const results = structuredClone(json);
    const values = results.prf?.results;
    if (values) {
      values.first = fromBase64url(values.first);
      if (values.second !== undefined) values.second = fromBase64url(values.second);
    }
    if (results.largeBlob?.blob !== undefined) {
      results.largeBlob.blob = fromBase64url(results.largeBlob.blob);
    }
    return results;
  }

  // Builds the object a page expects from the helper's JSON.
  function toCredential(json) {
    const r = json.response;
    const common = { clientDataJSON: fromBase64url(r.clientDataJSON) };
    const response = r.attestationObject !== undefined
      ? define(Object.create(AuthenticatorAttestationResponse.prototype), {
          ...common,
          attestationObject: fromBase64url(r.attestationObject),
          getAuthenticatorData: () => fromBase64url(r.authenticatorData),
          getPublicKey: () => bufferOrNull(r.publicKey),
          getPublicKeyAlgorithm: () => r.publicKeyAlgorithm,
          getTransports: () => [...r.transports],
        })
      : define(Object.create(AuthenticatorAssertionResponse.prototype), {
          ...common,
          authenticatorData: fromBase64url(r.authenticatorData),
          signature: fromBase64url(r.signature),
          userHandle: bufferOrNull(r.userHandle),
        });
    return define(Object.create(PublicKeyCredential.prototype), {
      id: json.id,
      type: json.type,
      rawId: fromBase64url(json.rawId),
      response,
      authenticatorAttachment: json.authenticatorAttachment ?? null,
      getClientExtensionResults: () => extensionResults(json.clientExtensionResults),
      toJSON: () => structuredClone(json),
    });
  }

  function toError({ name, message }) {
    return name === 'TypeError' ? new TypeError(message) : new DOMException(message, name);
  }

  // -------------------------------------------------------------- request

  function requestFromPhone(type, options, useNative) {
    const { signal } = options;
    if (signal?.aborted) return Promise.reject(signal.reason);

    let publicKey;
    try {
      publicKey = encode(options.publicKey);
    } catch (error) {
      return Promise.reject(error);
    }

    const id = crypto.randomUUID();
    return new Promise((resolve, reject) => {
      let accepted = false;

      const post = (message) =>
        window.dispatchEvent(new CustomEvent(REQUEST, { detail: JSON.stringify({ id, ...message }) }));
      const finish = () => {
        window.removeEventListener(RESPONSE, onResponse);
        signal?.removeEventListener('abort', onAbort);
      };
      const onAbort = () => {
        finish();
        post({ type: 'cancel' });
        reject(signal.reason);
      };
      const onResponse = (event) => {
        const message = JSON.parse(event.detail);
        if (message.id !== id) return;
        if (message.type === 'accepted') {
          accepted = true;
          return;
        }
        finish();
        if (message.type === 'result') resolve(toCredential(message.credential));
        else if (message.type === 'error') reject(toError(message));
        else regainFocus().then(useNative).then(resolve, reject);
      };

      window.addEventListener(RESPONSE, onResponse);
      signal?.addEventListener('abort', onAbort);
      post({ type, publicKey });

      // Events are delivered synchronously, so by now bridge.js has answered,
      // unless the extension was removed while this page stayed open.
      if (!accepted) {
        finish();
        useNative().then(resolve, reject);
      }
    });
  }

  // The browser refuses requests from a window without focus, which this one
  // may still lack if the dialog has only just closed.
  async function regainFocus() {
    for (let waited = 0; waited < 3000 && !window.top.document.hasFocus(); waited += 50) {
      await new Promise((resolve) => { setTimeout(resolve, 50); });
    }
  }

  // Passkey suggestions in form fields ("conditional" requests) wait in the
  // background, so they must never open a QR code.
  const wanted = (options) =>
    Boolean(options?.publicKey) && options.mediation !== 'conditional';

  function wrap(type, native) {
    // Method syntax keeps the function non-constructible, like the original.
    const wrapped = {
      [type](options) {
        const useNative = () => native.apply(this, arguments);
        return wanted(options) ? requestFromPhone(type, options, useNative) : useNative();
      },
    }[type];
    Object.defineProperty(proto, type, {
      value: wrapped, enumerable: true, configurable: true, writable: true,
    });
  }
  wrap('get', nativeGet);
  wrap('create', nativeCreate);

  // Tells sites that passkeys on a phone work here.
  if (typeof nativeCapabilities === 'function') {
    PublicKeyCredential.getClientCapabilities = async function getClientCapabilities() {
      const capabilities = await nativeCapabilities.call(PublicKeyCredential);
      return { ...capabilities, hybridTransport: true };
    };
  }
})();
