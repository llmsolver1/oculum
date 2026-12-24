// Browser transport only. Reuse the compiled module, not a second download.
import { initSync, eye_job, eye_cancel, prepare_message, render_message, render_pipelines } from './app.js';
// Counts the pipelines the renderer waits for, for the progress bar. They begin again at 0 when all are finished.
if (self.name === 'OCULUM renderer' && self.GPUDevice) {
  const make = GPUDevice.prototype.createRenderPipelineAsync;
  let done = 0, of = 0;
  GPUDevice.prototype.createRenderPipelineAsync = function (...a) {
    if (done === of) done = of = 0;
    of++;
    const pipeline = make.apply(this, a), ended = () => { done++; render_pipelines(done, of); };
    pipeline.then(ended, ended);
    return pipeline;
  };
}
self.onmessage = ({ data }) => {
  if (data instanceof WebAssembly.Module) {
    // Both come from the same b/<build>/ folder. If they still do not match, the page says so.
    try { initSync({ module: data }); }
    catch (error) {
      self.onmessage = null;
      self.postMessage('incompatible');
      return;
    }
    // The page knows its two workers apart by name; each answers in its own form. The preparer
    // (body/preparer.rs) belongs to the renderer and only speaks when it has something.
    if (self.name === 'OCULUM preparer') return;
    self.postMessage(self.name === 'OCULUM renderer' ? ['"Ready"'] : 'ready');
  } else if (data === null || typeof data === 'number') {
    eye_cancel(data ?? 0);
  } else if (self.name === 'OCULUM preparer') {
    prepare_message(data);
  } else if (Array.isArray(data) && typeof data[0] === 'string') {
    // A `ToWorker` message (body/wire.rs): JSON first, then its large parts.
    render_message(data);
  } else {
    eye_job(data);
  }
};
