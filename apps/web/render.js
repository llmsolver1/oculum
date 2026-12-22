// Browser transport only. Reuse the compiled module, not a second download.
import { initSync, eye_job, eye_cancel, scene_job, scene_cancel, scene_warm, body_message } from './app.js';
import { expect } from './loader.js';
const coming = new Map();
self.onmessage = ({ data }) => {
  if (data instanceof WebAssembly.Module) {
    // Both come from the same b/<build>/ folder. If they still do not match, Rust draws in the window.
    try { initSync({ module: data }); }
    catch (error) {
      self.onmessage = null;
      self.postMessage('incompatible');
      return;
    }
    self.postMessage('ready');
  } else if (data === null || typeof data === 'number') {
    eye_cancel(data ?? 0);
  } else if (Array.isArray(data) && data[0] === 'scene') {
    // Background anatomy scene renderer: op 0 cancels, op 1 renders one frame,
    // op 2 renders the annotation probe, op 3 warms the shader pipeline.
    if (data[1] === 0) scene_cancel(data[2] | 0);
    else if (data[1] === 3) scene_warm(data[3] || '');
    else scene_job(data[1] | 0, data[2] | 0, data[3] || '', data[4], data[5] | 0, data[6] | 0);
  } else if (Array.isArray(data) && data[0] === 'file') {
    // ['file', path]: the page will send this file. ['file', path, buffer or null]: here it is.
    if (data.length === 2) coming.set(data[1], expect(data[1]));
    else { coming.get(data[1])?.(data[2]); coming.delete(data[1]); }
  } else if (Array.isArray(data) && data[0] === 'body') {
    // Background whole-body mesh renderer: jobs, requests and status.
    body_message(data);
  } else {
    eye_job(data);
  }
};
