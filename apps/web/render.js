// Browser transport only. Reuse the compiled module, not a second download.
import { initSync, eye_job, eye_cancel } from './app.js';
self.onmessage = ({ data }) => {
  if (data instanceof WebAssembly.Module) {
    // A previous tab can outlive a deployment and pass an older compiled module.
    // Let Rust fall back to the window renderer when its imports no longer match.
    try { initSync({ module: data }); }
    catch (error) {
      self.onmessage = null;
      self.postMessage('incompatible');
      return;
    }
    self.postMessage('ready');
  } else if (data === null || typeof data === 'number') {
    eye_cancel(data ?? 0);
  } else {
    eye_job(data);
  }
};
