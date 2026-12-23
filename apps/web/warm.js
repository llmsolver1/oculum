// Runs the start of the app here first, so that its code is compiled when the window needs it.
import { initSync, unpacked_fonts, warm_up } from './app.js';

// The app writes its measurements to `window`. Here they go nowhere.
self.window = self;
console.warn = () => {};  // There is no renderer here, which is no fault.

self.onmessage = ({ data: { module, width, height, scale, cpu } }) => {
  initSync({ module });
  let step = 0;
  const next = () => {
    const more = warm_up(step, width, height, scale, cpu);
    if (step++ === 0) {
      const fonts = unpacked_fonts();
      self.postMessage(fonts, fonts.map(f => f.buffer));
    }
    if (more) setTimeout(next);
    else self.close();
  };
  next();
};
