import { expect, test } from 'bun:test';
import { css, place, type Start, studio } from '../start.ts';

const start: Start = await Bun.file(new URL('../../apps/web/start/start.json', import.meta.url)).json();

test('the logo and the body have a place at every width', () => {
  for (const [w, h] of [[320, 568], [390, 844], [800, 600], [1280, 800], [1920, 1080], [3840, 2160]] as [number, number][]) {
    const { logo, body } = place(start, w, h);
    expect(logo[0]).toBeGreaterThanOrEqual(0);
    expect(logo[0] + logo[2]).toBeLessThan(w / 2);
    // The body is in the middle, and nothing of it is cut off above or below.
    expect(body[0] + body[2] / 2).toBeCloseTo(w / 2);
    // Head and feet are at 8 and 94% of the picture; the rest is empty.
    expect(body[1] + body[3] * .08).toBeGreaterThan(0);
    expect(body[1] + body[3] * .94).toBeLessThan(h);
  }
});

test('the style sheet has a rule for each place, the first without a condition', () => {
  const rules = css(start);
  expect(rules.startsWith(':root{--wide:__LOGO_WIDE__;--phone:__LOGO_PHONE__}#logo{')).toBe(true);
  expect(rules.match(/@media/g)?.length ?? 0).toBe(start.places.length - 1);
  expect(rules).not.toContain('NaN');
});

test('the background gets darker from the middle to the corners', () => {
  const light = [...studio().matchAll(/rgb\(([\d.]+) /g)].map(m => Number(m[1]));
  expect(light.length).toBe(17);
  expect(light.every((v, i) => !i || v <= light[i - 1]!)).toBe(true);
  expect([light[0], light[16]!]).toEqual([34.4, expect.any(Number)]);
});

test('the pictures of the logo are exactly as large as its box', async () => {
  for (const [kind, sizes] of [['wide', [1, 2, 3]], ['phone', [2, 3]]] as ['wide' | 'phone', number[]][]) for (const size of sizes) {
    const png = Buffer.from(await Bun.file(new URL(`../../apps/web/start/logo-${kind}-${size}.png`, import.meta.url)).bytes());
    // Else the page would stretch and blur them.
    expect([png.readUInt32BE(16), png.readUInt32BE(20)]).toEqual(start.logos[kind].map(v => v * size));
  }
});
