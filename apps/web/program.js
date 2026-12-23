// Fetches, unpacks and compiles the program, away from the page. Answers with the bytes received
// so far and, at the end, with the module.
self.onmessage = async ({ data: { file, brotli } }) => {
  try {
    const url = new URL(file, self.location);
    const unpacker = brotli ? Promise.resolve(native() ?? own()) : null;
    unpacker?.catch(() => {});  // Its failure is met below, where it is awaited.
    const response = await fetch(url, { priority: 'high' });
    if (!response.ok) throw new Error(`HTTP ${response.status} for ${file}`);
    let received = 0, told = 0;
    const counted = response.body.pipeThrough(new TransformStream({
      transform(chunk, out) {
        received += chunk.byteLength;
        if (received - told > 100000) self.postMessage({ received: told = received });
        out.enqueue(chunk);
      },
    }));
    const stream = unpacker ? counted.pipeThrough(await unpacker) : counted;
    const module = await WebAssembly.compileStreaming(new Response(stream, { headers: { 'Content-Type': 'application/wasm' } }));
    self.postMessage({ received, module });
  } catch (error) {
    self.postMessage({ failed: String(error?.message ?? error) });
  }
  self.close();
};

function native() {
  try { return new DecompressionStream('brotli'); } catch { return null; }
}

// crates/oculum-unpack
async function own() {
  const { instance } = await WebAssembly.instantiateStreaming(fetch(new URL('unpack.wasm', self.location), { priority: 'high' }));
  const { memory, input, give, take, output, done } = instance.exports;
  const PIECE = 1 << 18;
  return new TransformStream({
    transform(chunk, out) {
      for (let at = 0; at < chunk.length; at += PIECE) {
        const part = chunk.subarray(at, at + PIECE);
        const to = input();  // May grow the memory, which replaces its buffer.
        new Uint8Array(memory.buffer, to, part.length).set(part);
        give(part.length);
        for (;;) {
          const n = take();
          if (n < 0) throw new Error('The program is damaged');
          if (!n) break;
          out.enqueue(new Uint8Array(memory.buffer, output(), n).slice());
        }
      }
    },
    flush() { if (!done()) throw new Error('The program is cut short'); },
  });
}
