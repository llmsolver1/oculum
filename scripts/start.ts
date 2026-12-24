// The start page: where its logo and its picture of the body are, in CSS, and its background. The
// numbers come from the app itself (apps/web/start/start.json, made by
// crates/oculum/src/body/start_tests.rs), so that nothing moves when the app takes over.

export type Start = {
  places: { from: number; at: { half: number; drop: number; logo: 'wide' | 'phone'; x: number; y: number } }[];
  logos: Record<'wide' | 'phone', [number, number]>;
  body: { half: number; aspect: number; outlines: [number, number][][] };
};

/** Position of the logo and the body picture in a window, in CSS pixels: left, top, width, height. */
export function place(start: Start, w: number, h: number) {
  const { at } = start.places.findLast(p => w >= p.from) ?? start.places[0];
  const height = h * start.body.half / at.half, width = height * start.body.aspect;
  return { logo: [at.x, at.y, ...start.logos[at.logo]], body: [(w - width) / 2, h * (.5 + at.drop) - height / 2, width, height] };
}

/** The same as CSS. The first place holds for narrower windows too. */
export function css(start: Start): string {
  const round = (v: number) => String(+v.toFixed(4));
  // Safari knows image-set since 17. Before that, one picture for all.
  return ':root{--wide:__LOGO_WIDE_ONE__;--phone:__LOGO_PHONE_ONE__}@supports(background-image:image-set(url(a) 1x)){:root{--wide:__LOGO_WIDE__;--phone:__LOGO_PHONE__}}' + start.places.map(({ from, at }, i) => {
    const size = start.body.half / at.half * 100, [lw, lh] = start.logos[at.logo];
    const rules = `#logo{left:${round(at.x)}px;top:${round(at.y)}px;width:${lw}px;height:${lh}px;background-image:var(--${at.logo})}`
      + `#body{height:${round(size)}%;top:${round(50 + at.drop * 100 - size / 2)}%}`;
    return i ? `@media(min-width:${from}px){${rules}}` : rules;
  }).join('');
}

/** The background of the atlas as an ellipse through the corners of the window: the studio of
 * crates/oculum-soft/src/lib.rs with the darker border of the whole body. */
export function studio(): string {
  const stops = [];
  for (let i = 0; i <= 16; i++) {
    const r2 = 2 * (i / 16) ** 2, glow = Math.exp(-1.32 * r2), shade = Math.max(.7, 1 - .15 * r2);
    const color = [[.043, .092], [.050, .098], [.058, .101]].map(([base, more]) => Math.round((base + more * glow) * shade * 2550) / 10);
    stops.push(`rgb(${color.join(' ')}) ${i * 6.25}%`);
  }
  return `radial-gradient(70.711% 70.711% at 50% 50%,${stops.join(',')})`;
}
