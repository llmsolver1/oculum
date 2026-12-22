// Browser transport only. Reuse the compiled module, not a second download.
import { initSync, eye_job, eye_cancel, render_message } from './app.js';
import { expect } from './loader.js';
const coming = new Map();
self.onmessage = ({ data }) => {
  if (data instanceof WebAssembly.Module) {
    // Both come from the same b/<build>/ folder. If they still do not match, the page says so.
    try { initSync({ module: data }); }
    catch (error) {
      self.onmessage = null;
      self.postMessage('incompatible');
      return;
    }
    // The page knows its two workers apart by name; each answers in its own form.
    self.postMessage(self.name === 'OCULUM renderer' ? ['"Ready"'] : 'ready');
  } else if (data === null || typeof data === 'number') {
    eye_cancel(data ?? 0);
  } else if (Array.isArray(data) && data[0] === 'file') {
    // ['file', path]: the page will send this file. ['file', path, buffer or null]: here it is.
    if (data.length === 2) coming.set(data[1], expect(data[1]));
    else { coming.get(data[1])?.(data[2]); coming.delete(data[1]); }
  } else if (Array.isArray(data) && typeof data[0] === 'string') {
    // A `ToWorker` message (body/wire.rs): JSON first, then its large parts.
    render_message(data);
  } else {
    eye_job(data);
  }
};
