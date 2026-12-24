// Minimal client for Marionette, the remote control built into Firefox and Zen.
import net from 'node:net';
import { setTimeout as sleep } from 'node:timers/promises';

export class Marionette {
  static async connect(port, attempts = 100) {
    for (let i = 0; ; i++) {
      try {
        return await new Promise((resolve, reject) => {
          const socket = net.connect(port, '127.0.0.1');
          socket.once('error', reject);
          socket.once('data', (hello) => resolve(new Marionette(socket, hello)));
        });
      } catch (error) {
        if (i >= attempts) throw error;
        await sleep(200);
      }
    }
  }

  constructor(socket) {
    this.socket = socket;
    this.buffer = Buffer.alloc(0);
    this.waiting = new Map();
    this.nextId = 1;
    socket.on('data', (chunk) => this.receive(chunk));
    socket.on('close', () => {
      for (const { reject } of this.waiting.values()) reject(new Error('browser closed'));
    });
  }

  receive(chunk) {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    for (;;) {
      const colon = this.buffer.indexOf(':');
      if (colon < 0) return;
      const end = colon + 1 + Number(this.buffer.subarray(0, colon));
      if (this.buffer.length < end) return;
      const [, id, error, result] = JSON.parse(this.buffer.subarray(colon + 1, end));
      this.buffer = this.buffer.subarray(end);
      const { resolve, reject } = this.waiting.get(id);
      this.waiting.delete(id);
      if (error) reject(new Error(`${error.error}: ${error.message}`));
      else resolve(result);
    }
  }

  send(command, params = {}) {
    const id = this.nextId++;
    const text = JSON.stringify([0, id, command, params]);
    this.socket.write(`${Buffer.byteLength(text)}:${text}`);
    return new Promise((resolve, reject) => this.waiting.set(id, { resolve, reject }));
  }

  // Runs in the current page, on its real window rather than a sandboxed view.
  async run(body, ...args) {
    const { value } = await this.send('WebDriver:ExecuteScript', {
      script: `const page = window.wrappedJSObject ?? window; ${body}`, args,
    });
    return value;
  }

  windows() {
    return this.send('WebDriver:GetWindowHandles');
  }

  focus(handle) {
    return this.send('WebDriver:SwitchToWindow', { handle, focus: true });
  }
}
