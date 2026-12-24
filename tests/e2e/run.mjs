// End-to-end test: a real browser with the real extension and helper, where
// only the phone is simulated. Uses a throwaway home folder and profile.
//
//   tests/run.sh
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import {
  generateAuthenticationOptions, generateRegistrationOptions,
  verifyAuthenticationResponse, verifyRegistrationResponse,
} from '@simplewebauthn/server';
import jsQR from 'jsqr';
import { PNG } from 'pngjs';
import { Marionette } from './marionette.mjs';

const root = path.resolve(import.meta.dirname, '../..');
const BROWSER = process.env.BROWSER_BIN ?? 'zen-browser';
const XPI = `${root}/dist/passkey-qr.xpi`;
const SHOTS = process.env.SHOTS; // folder for screenshots of the dialog
// "SHARD=0/2" runs every second test, so that two runs can share the work.
const [shard, shards] = (process.env.SHARD ?? '0/1').split('/').map(Number);
const PORT = 8471 + 10 * shard;
const OTHER_PORT = PORT + 1;
const MARIONETTE_PORT = 2929 + shard;
const ORIGIN = `http://localhost:${PORT}`;

const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'passkey-qr-'));
const phone = `${temp}/phone`;
const HELPER = `${temp}/passkey-qr-host`; // its own copy, to tell its processes apart
fs.copyFileSync(`${root}/host/target/test/passkey-qr-host`, HELPER);
const profile = `${temp}/profile`;
const manifests = `${temp}/.mozilla/native-messaging-hosts`;
for (const dir of [phone, profile, manifests]) fs.mkdirSync(dir, { recursive: true });

const manifest = `${manifests}/passkey_qr.json`;
fs.writeFileSync(manifest, JSON.stringify({
  name: 'passkey_qr', description: 'test', path: HELPER, type: 'stdio',
  allowed_extensions: ['passkey-qr@local'],
}));
fs.writeFileSync(`${profile}/user.js`, Object.entries({
  'marionette.port': MARIONETTE_PORT,
  'xpinstall.signatures.required': false, // our extension is not signed by Mozilla
  'zen.welcome-screen.seen': true,
  'browser.aboutwelcome.enabled': false,
  'browser.shell.checkDefaultBrowser': false,
  'datareporting.policy.dataSubmissionEnabled': false,
  'app.update.disabledForTesting': true,
  // Lets the test give the browser its own authenticator, which then answers
  // the requests that the extension passes on.
  'security.webauth.webauthn_enable_softtoken': true,
  'security.webauth.webauthn_enable_usbtoken': false,
}).map(([k, v]) => `user_pref(${JSON.stringify(k)}, ${JSON.stringify(v)});`).join('\n'));

const behave = (how) => fs.writeFileSync(`${phone}/behaviour`, how);

const page = fs.readFileSync(`${import.meta.dirname}/page.html`);
const serve = (port) => http.createServer((_, res) => {
  res.setHeader('content-type', 'text/html');
  res.end(page);
}).listen(port, 'localhost');
const servers = [serve(PORT), serve(OTHER_PORT)];

const browser = spawn(BROWSER, ['--headless', '--marionette', '--no-remote', '--profile', profile], {
  env: {
    ...process.env, HOME: temp, XDG_CONFIG_HOME: `${temp}/config`, XDG_CACHE_HOME: `${temp}/cache`,
    XDG_DATA_HOME: `${temp}/data`, PASSKEY_QR_VIRTUAL_PHONE: phone,
    MOZ_REMOTE_ALLOW_SYSTEM_ACCESS: '1', // to read the extension's dialog
  },
  stdio: ['ignore', fs.openSync(`${temp}/browser.log`, 'w'), fs.openSync(`${temp}/browser.log`, 'a')],
  detached: true,
});

let m;
let site;
let startPage;

async function until(what, check, limit = 5000) {
  const end = Date.now() + limit;
  for (;;) {
    const value = await check();
    if (value) return value;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await sleep(100);
  }
}

const dialogHandle = async () => (await m.windows()).find((h) => h !== site && h !== startPage);
const noDialog = () => until('the dialog to close', async () => !(await dialogHandle()));
const helperRuns = () => {
  try { return execFileSync('pgrep', ['-f', `^${HELPER}`]).length > 0; } catch { return false; }
};

async function openSite(handle = site) {
  await m.focus(handle);
  await m.send('WebDriver:Navigate', { url: ORIGIN });
}

async function start(type, options, extra, handle = site) {
  await m.focus(handle);
  await m.run('page.start(arguments[0], page.JSON.parse(arguments[1]), page.JSON.parse(arguments[2]));',
    type, JSON.stringify(options), JSON.stringify(extra ?? {}));
}

async function outcome(handle = site) {
  await m.focus(handle);
  return JSON.parse(await until('the page to get an answer',
    () => m.run('return page.outcome ? page.JSON.stringify(page.outcome) : null;')));
}

async function dialogIn(state) {
  const handle = await until('the dialog', dialogHandle);
  await m.focus(handle);
  await until(`the dialog to show "${state}"`,
    () => m.run('return document.body?.dataset.state === arguments[0];', state));
  if (SHOTS) {
    const { value } = await m.send('WebDriver:TakeScreenshot', { full: false });
    fs.writeFileSync(`${SHOTS}/${state}.png`, Buffer.from(value, 'base64'));
  }
  return handle;
}

const click = (id) => m.run('document.getElementById(arguments[0]).click();', id);

const user = { userName: 'alice@example.com', userDisplayName: 'Alice', userID: Buffer.from('user-1') };
const registration = (extra) => generateRegistrationOptions({
  rpName: 'Test site', rpID: 'localhost', ...user, ...extra,
});
const authentication = (extra) => generateAuthenticationOptions({ rpID: 'localhost', ...extra });

let passkey;

async function checkSignIn(options, handle) {
  const { ok, error, message } = await outcome(handle);
  assert.ok(ok, `${error}: ${message}`);
  assert.ok(ok.own, 'handled by the extension');
  assert.deepEqual(ok.types, [true, true, true, true, true]);
  assert.ok(ok.replaceable, 'sites can replace toJSON');
  const result = await verifyAuthenticationResponse({
    response: ok.json, expectedChallenge: options.challenge, expectedOrigin: ORIGIN,
    expectedRPID: 'localhost', credential: passkey, requireUserVerification: true,
  });
  assert.ok(result.verified);
  assert.equal(Buffer.from(ok.json.response.userHandle, 'base64url').toString(), 'user-1');
}

const tests = {
  async 'shows a code that a phone can read'() {
    behave('unseen');
    await start('get', await authentication());
    await dialogIn('scan');
    const { value } = await m.send('WebDriver:TakeScreenshot', { full: false });
    const { data, width, height } = PNG.sync.read(Buffer.from(value, 'base64'));
    const code = jsQR(new Uint8ClampedArray(data), width, height);
    assert.equal(code?.data, fs.readFileSync(`${phone}/qr.txt`, 'utf8'));
    assert.match(code.data, /^FIDO:\/\d+$/);
    assert.equal(await m.run('return document.getElementById("site").textContent;'), `localhost:${PORT}`);
    await click('cancel').catch(() => {});
    assert.equal((await outcome()).error, 'NotAllowedError');
    await noDialog();
    await until('the helper to exit', () => !helperRuns());
  },

  async 'saves a passkey that a server accepts'() {
    behave('approve');
    const options = await registration();
    await start('create', options);
    const { ok, error, message } = await outcome();
    assert.ok(ok, `${error}: ${message}`);
    assert.ok(ok.own, 'handled by the extension');
    assert.deepEqual(ok.types, [true, true, true, true, true]);
    assert.ok(ok.replaceable, 'sites can replace toJSON');
    assert.ok(ok.transports.includes('hybrid'));
    assert.equal(ok.attachment, 'cross-platform');
    const { verified, registrationInfo } = await verifyRegistrationResponse({
      response: ok.json, expectedChallenge: options.challenge, expectedOrigin: ORIGIN, expectedRPID: 'localhost',
    });
    assert.ok(verified);
    passkey = registrationInfo.credential;
    await noDialog();
  },

  async 'signs in without naming a passkey'() {
    const options = await authentication();
    await start('get', options);
    await checkSignIn(options);
    await noDialog();
  },

  async 'signs in with a named passkey'() {
    const options = await authentication({ allowCredentials: [{ id: passkey.id, transports: ['internal', 'hybrid'] }] });
    await start('get', options);
    await checkSignIn(options);
    await noDialog();
  },

  async 'refuses a second passkey for the same account'() {
    await start('create', await registration({ excludeCredentials: [{ id: passkey.id }] }));
    assert.equal((await outcome()).error, 'InvalidStateError');
    await noDialog();
  },

  async 'refuses a passkey of another site'() {
    await start('get', await authentication({ rpID: 'example.com' }));
    assert.equal((await outcome()).error, 'SecurityError');
    assert.equal(await dialogHandle(), undefined);
  },

  async 'cancels from the dialog'() {
    behave('wait');
    await start('get', await authentication());
    await dialogIn('connected');
    await click('cancel').catch(() => {}); // the window closes under the script
    assert.equal((await outcome()).error, 'NotAllowedError');
    await noDialog();
    await until('the helper to exit', () => !helperRuns());
  },

  async 'cancels when the dialog window is closed'() {
    await start('get', await authentication());
    await dialogIn('connected');
    await m.send('WebDriver:CloseWindow');
    assert.equal((await outcome()).error, 'NotAllowedError');
    await until('the helper to exit', () => !helperRuns());
  },

  async 'cancels when the site aborts'() {
    await start('get', await authentication());
    await dialogIn('connected');
    await m.focus(site);
    await m.run('page.eval("controller.abort()");');
    assert.equal((await outcome()).error, 'AbortError');
    await noDialog();
    await until('the helper to exit', () => !helperRuns());
  },

  async 'cancels when the page goes away'() {
    await start('get', await authentication());
    await dialogIn('connected');
    await openSite();
    await noDialog();
    await until('the helper to exit', () => !helperRuns());
  },

  async 'lets a newer request from the same tab win'() {
    await start('get', await authentication());
    await dialogIn('connected');
    behave('approve');
    const options = await authentication();
    await start('get', options);
    await checkSignIn(options);
    await noDialog();
  },

  async 'offers another try after the phone declined'() {
    behave('decline');
    const options = await authentication();
    await start('get', options);
    await dialogIn('failed');
    assert.match(await m.run('return document.getElementById("detail").textContent;'), /declined/);
    behave('approve');
    await click('retry');
    await checkSignIn(options);
    await noDialog();
  },

  async 'offers another try after the connection dropped'() {
    behave('lost');
    const options = await authentication();
    await start('get', options);
    await dialogIn('failed');
    assert.match(await m.run('return document.getElementById("detail").textContent;'), /connection to the phone/);
    behave('approve');
    await click('retry');
    await checkSignIn(options);
    await noDialog();
  },

  async 'hands over to a security key on request'() {
    behave('wait');
    await start('create', await registration({ attestationType: 'none' }));
    await dialogIn('connected');
    await click('native').catch(() => {});
    const { ok, error } = await outcome();
    assert.ok(ok ? !ok.own : error, 'answered by the browser itself');
    assert.ok(ok, `the browser's own authenticator answered with ${error}`);
    await noDialog();
  },

  async 'leaves autofill requests to the browser'() {
    await start('get', await authentication(), { mediation: 'conditional' });
    await sleep(1500);
    assert.equal(await dialogHandle(), undefined);
    assert.equal(helperRuns(), false);
    await openSite();
  },

  async 'leaves frames of other sites to the browser'() {
    behave('approve');
    await m.run(`const f = document.createElement('iframe');
      f.allow = 'publickey-credentials-get *; publickey-credentials-create *';
      f.src = arguments[0]; document.body.append(f);`, `http://localhost:${OTHER_PORT}/`);
    await sleep(700);
    await m.send('WebDriver:SwitchToFrame', { id: 0 });
    await m.run('page.start("get", page.JSON.parse(arguments[0]), {});', JSON.stringify(await authentication()));
    await sleep(1500);
    assert.equal(await dialogHandle(), undefined);
    assert.equal(helperRuns(), false);
    await openSite();
  },

  async 'handles frames of the same site'() {
    const options = await authentication();
    await m.run('const f = document.createElement("iframe"); f.src = "/"; document.body.append(f);');
    await sleep(700);
    await m.send('WebDriver:SwitchToFrame', { id: 0 });
    await m.run('page.start("get", page.JSON.parse(arguments[0]), page.JSON.parse("{}"));', JSON.stringify(options));
    await until('the dialog', dialogHandle);
    await noDialog();
    await m.focus(site);
    await m.run('page.outcome = page.document.querySelector("iframe").contentWindow.outcome;');
    await checkSignIn(options);
    await openSite();
  },

  // Zen does not report its start page as a tab; panels behave the same way.
  async 'works where the browser reports no tab'() {
    await openSite(startPage);
    const options = await authentication();
    await start('get', options, {}, startPage);
    await checkSignIn(options, startPage);
    await noDialog();
    await m.focus(site);
  },

  async 'allows one request at a time across tabs'() {
    behave('wait');
    await start('get', await authentication());
    await dialogIn('connected');
    await openSite(startPage);
    await start('get', await authentication(), {}, startPage);
    const { error, message } = await outcome(startPage);
    assert.equal(error, 'NotAllowedError');
    assert.match(message, /in progress/);
    await m.focus(await dialogHandle());
    await click('cancel').catch(() => {});
    await noDialog();
    behave('approve');
  },

  async 'reports phone support to sites'() {
    await m.run('page.eval("PublicKeyCredential.getClientCapabilities().then((c) => { outcome = c; })");');
    assert.equal((await outcome()).hybridTransport, true);
  },

  async 'steps aside when the helper is not installed'() {
    fs.renameSync(manifest, `${manifest}.off`);
    await start('create', await registration());
    const { ok, error } = await outcome();
    fs.renameSync(`${manifest}.off`, manifest);
    assert.ok(ok && !ok.own, `expected the browser's own answer, got ${error}`);
    assert.equal(await dialogHandle(), undefined);
  },
};

let failed = 0;
try {
  m = await Marionette.connect(MARIONETTE_PORT);
  await m.send('WebDriver:NewSession', { capabilities: {} });
  await m.send('WebAuthn:AddVirtualAuthenticator', {
    protocol: 'ctap2', transport: 'usb', hasResidentKey: true,
    hasUserVerification: true, isUserConsenting: true, isUserVerified: true,
  });
  await m.send('Addon:Install', { path: XPI, temporary: false });
  [startPage] = await m.windows();
  site = (await m.send('WebDriver:NewWindow', { type: 'tab' })).handle;
  await openSite();
  const only = process.argv[2] ?? '';
  const chosen = Object.entries(tests).filter(([name], index) =>
    // Most tests sign in with the passkey that "saves a passkey" creates.
    name.startsWith('saves') || (index % shards === shard && name.includes(only)));
  for (const [name, test] of chosen) {
    const begin = Date.now();
    try {
      await test();
      console.log(`ok      ${name} (${Date.now() - begin} ms)`);
    } catch (error) {
      failed++;
      if (name.startsWith('saves')) throw error; // the others need its passkey
      console.log(`FAILED  ${name}\n        ${error.stack.split('\n').slice(0, 4).join('\n        ')}`);
      const stray = await dialogHandle();
      if (stray) { await m.focus(stray); await m.send('WebDriver:CloseWindow'); }
      await openSite();
    }
  }
} catch (error) {
  failed++;
  console.log(error);
} finally {
  try { process.kill(-browser.pid); } catch {}
  for (const server of servers) { server.close(); server.closeAllConnections(); }
  if (failed || process.env.KEEP) console.log(`browser files: ${temp}`);
  else { await sleep(1000); fs.rmSync(temp, { recursive: true, force: true, maxRetries: 3 }); }
}
console.log(failed ? `${failed} failed` : 'all passed');
process.exit(failed ? 1 : 0);
