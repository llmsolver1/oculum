// Reuse the compiled module, with a separate instance and memory for raster work.
import { initSync, vision_job } from './app.js';

self.onmessage = ({ data }) => {
  if (data instanceof WebAssembly.Module) {
    try { initSync({ module: data }); }
    catch (error) {
      self.onmessage = null;
      self.postMessage('incompatible');
    }
    return;
  }
  const result = vision_job(data);
  self.postMessage(result, result.filter(value => value instanceof ArrayBuffer));
};
