// Full-screen passes after the geometry. Unused inputs are bound to a 1x1 texture.
@group(1) @binding(0) var image_a: texture_2d<f32>;
@group(1) @binding(1) var image_b: texture_2d<f32>;
@group(1) @binding(2) var image_c: texture_2d<f32>;
@group(1) @binding(3) var image_d: texture_2d<f32>;
@group(1) @binding(4) var half_depth: texture_depth_2d;
@group(1) @binding(5) var smooth_clamp: sampler;

const PI = 3.14159265;
struct Screen { @builtin(position) at: vec4f, @location(0) uv: vec2f };
@vertex fn screen(@builtin(vertex_index) i: u32) -> Screen {
  let p = vec2f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1));
  // Depth 0 is the far end, so the backdrop only fills what is still empty.
  return Screen(vec4f(p, 0., 1.), vec2f(p.x, -p.y) * .5 + .5);
}
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(.2126, .7152, .0722)); }
fn distance_at(q: vec2i) -> f32 {
  let last = vec2i(textureDimensions(half_depth)) - 1;
  return frame.back.w / max(textureLoad(half_depth, clamp(q, vec2i(0), last), 0), 1e-7);
}

// ---- backdrop

struct Target { @location(0) color: vec4f, @location(1) soft: vec4f };
fn backdrop_color(uv: vec2f) -> vec3f {
  let aspect = frame.size.x / frame.size.y;
  let p = (uv - vec2f(.5, .46)) * vec2f(min(aspect, 1.), min(1. / aspect, 1.)) * 2.;
  return mix(frame.centre.rgb, frame.edge.rgb, smoothstep(0., 1.05, length(p)));
}
@fragment fn backdrop(in: Screen) -> @location(0) vec4f { return vec4f(backdrop_color(in.uv), 0.); }
@fragment fn backdrop_soft(in: Screen) -> Target {
  return Target(vec4f(backdrop_color(in.uv), 0.), vec4f(0.));
}

// ---- ambient occlusion (half size): horizon search along AO_SLICES directions

fn view_at(p: vec2f, z: f32) -> vec3f {
  let ndc = vec2f(p.x * 2. / frame.size.x * 2. - 1., 1. - p.y * 2. / frame.size.y * 2.);
  return vec3f(ndc.x * frame.right.w * z, ndc.y * frame.up.w * z, -z);
}
@fragment fn occlusion(in: Screen) -> @location(0) vec4f {
  let q = vec2i(in.at.xy);
  let raw = textureLoad(half_depth, q, 0);
  if (raw <= 0.) { return vec4f(1.); }
  let z = frame.back.w / raw;
  let here = view_at(in.at.xy, z);
  let v = normalize(-here);
  let n = normalize(textureLoad(image_a, q, 0).xyz * 2. - 1.);
  let origin = here + n * z * .0012;
  let reach = min(frame.ao.x * frame.ao.y / z, 110.);
  if (reach < 1.5) { return vec4f(1.); }
  let turn = dither(in.at.xy);
  let shift = fract(dither(in.at.yx + 17.) * 1.618034);
  var total = 0.;
  for (var s = 0; s < AO_SLICES; s++) {
    let angle = PI * (f32(s) + turn) / f32(AO_SLICES);
    let dir = vec2f(cos(angle), sin(angle));
    let flat_ = vec3f(dir, 0.);
    let axis = normalize(cross(flat_, v));
    let tangent = cross(v, axis);
    let projected = n - axis * dot(n, axis);
    let size = max(length(projected), 1e-4);
    let cos_n = clamp(dot(projected, v) / size, -1., 1.);
    let gamma = sign(dot(projected, tangent)) * acos(cos_n);
    var best = vec2f(cos(gamma + PI * .5), cos(gamma - PI * .5));
    for (var k = 0; k < AO_STEPS; k++) {
      let t = (f32(k) + shift) / f32(AO_STEPS);
      let o = dir * max(t * t * reach, 1. + f32(k)) * vec2f(1., -1.);
      for (var side = 0; side < 2; side++) {
        let p = floor(in.at.xy + select(-o, o, side == 0)) + .5;
        let d = view_at(p, distance_at(vec2i(p))) - origin;
        let len = max(length(d), 1e-4);
        let fade = saturate(1. - pow(len / frame.ao.x, 2.));
        let c = mix(best[side], dot(d / len, v), fade);
        best[side] = max(best[side], c);
      }
    }
    let h1 = min(acos(clamp(best.x, -1., 1.)), gamma + PI * .5);
    let h2 = max(-acos(clamp(best.y, -1., 1.)), gamma - PI * .5);
    let arc = (cos_n + 2. * h1 * sin(gamma) - cos(2. * h1 - gamma)) + (cos_n + 2. * h2 * sin(gamma) - cos(2. * h2 - gamma));
    total += size * arc * .25;
  }
  return vec4f(pow(saturate(total / f32(AO_SLICES)), frame.ao.z));
}
@fragment fn occlusion_blur(in: Screen) -> @location(0) vec4f {
  let q = vec2i(in.at.xy);
  let raw = textureLoad(half_depth, q, 0);
  if (raw <= 0.) { return vec4f(1.); }
  let z = frame.back.w / raw;
  let last = vec2i(textureDimensions(half_depth)) - 1;
  var sum = 0.;
  var weight = 0.;
  for (var y = -2; y <= 2; y++) {
    for (var x = -2; x <= 2; x++) {
      let p = clamp(q + vec2i(x, y), vec2i(0), last);
      let d = (distance_at(p) - z) / z * 90.;
      let w = exp(-f32(x * x + y * y) * .16) / (1. + d * d * 30.);
      sum += textureLoad(image_a, p, 0).x * w;
      weight += w;
    }
  }
  return vec4f(sum / weight);
}

// ---- light diffusion in tissue (half size, two directions)

const TISSUE = vec3f(1., .42, .24);
// Texels hold light times distance, and distance. Sums of both divide back to light whatever
// mix of materials and empty background a texel covers.
fn diffuse_along(in: Screen, dir: vec2f) -> vec4f {
  let texel = 2. / frame.size.xy;
  let here = textureSampleLevel(image_a, smooth_clamp, in.at.xy * texel, 0.);
  if (here.w < 1e-3) { return here; }
  let z = distance_at(vec2i(in.at.xy));
  // Half-size pixels per mm at this depth.
  let red = min(here.w * frame.ao.y / z, 26.);
  if (red < .35) { return here; }
  let neutral = textureSampleLevel(image_b, smooth_clamp, in.at.xy * texel, 0.).w < 0.;
  let spread = select(TISSUE, vec3f(.94, .94, 1.), neutral);
  var sum = vec3f(0.);
  var weight = vec3f(0.);
  let jitter = (dither(in.at.xy) - .5) * .6;
  for (var i = -SOFT_TAPS; i <= SOFT_TAPS; i++) {
    let u = (f32(i) + select(0., jitter, i != 0)) / f32(SOFT_TAPS);
    let t = u * abs(u) * 2.4;     // in units of the red distance
    let p = in.at.xy + dir * t * red;
    let s = textureSampleLevel(image_a, smooth_clamp, p * texel, 0.);
    let gap = (distance_at(vec2i(p)) - z) * 1.2 / max(here.w, .3);
    // Wide taps count for the stretch they stand for.
    let area = abs(u) + .5 / f32(SOFT_TAPS);
    let k = t / spread;
    let w = (exp(-k * k * .5) * .55 / spread + exp(-k * k * 3.) * 1.1 / spread) * area / (1. + gap * gap);
    sum += s.rgb * w;
    weight += s.w * w;
  }
  return vec4f(sum / max(weight, vec3f(1e-6)) * here.w, here.w);
}
@fragment fn soften_x(in: Screen) -> @location(0) vec4f { return diffuse_along(in, vec2f(1., 0.)); }
@fragment fn soften_y(in: Screen) -> @location(0) vec4f { return diffuse_along(in, vec2f(0., 1.)); }

// ---- bloom

@fragment fn shrink_first(in: Screen) -> @location(0) vec4f {
  let texel = 1. / vec2f(textureDimensions(image_a));
  var sum = vec3f(0.);
  var weight = 0.;
  for (var i = 0; i < 4; i++) {
    let o = vec2f(f32(i & 1) * 2. - 1., f32(i >> 1) * 2. - 1.) * texel;
    let c = textureSampleLevel(image_a, smooth_clamp, in.uv + o, 0.).rgb;
    let w = 1. / (1. + luma(c));
    sum += max(c - 1.2, vec3f(0.)) * w;
    weight += w;
  }
  return vec4f(sum / weight, 1.);
}
@fragment fn shrink(in: Screen) -> @location(0) vec4f {
  let texel = 1. / vec2f(textureDimensions(image_a));
  var sum = vec3f(0.);
  for (var i = 0; i < 4; i++) {
    let o = vec2f(f32(i & 1) * 2. - 1., f32(i >> 1) * 2. - 1.) * texel;
    sum += textureSampleLevel(image_a, smooth_clamp, in.uv + o, 0.).rgb;
  }
  return vec4f(sum * .25, 1.);
}
fn tent(image: texture_2d<f32>, uv: vec2f) -> vec3f {
  let texel = 1. / vec2f(textureDimensions(image));
  var sum = textureSampleLevel(image, smooth_clamp, uv, 0.).rgb * 2.;
  for (var i = 0; i < 4; i++) {
    let o = vec2f(f32(i & 1) * 2. - 1., f32(i >> 1) * 2. - 1.) * texel;
    sum += textureSampleLevel(image, smooth_clamp, uv + o, 0.).rgb;
  }
  return sum / 6.;
}
@fragment fn grow(in: Screen) -> @location(0) vec4f {
  return vec4f(textureSampleLevel(image_a, smooth_clamp, in.uv, 0.).rgb * .6 + tent(image_b, in.uv) * .7, 1.);
}

// ---- finish

fn diffused(uv: vec2f) -> vec3f {
  let color = textureSampleLevel(image_a, smooth_clamp, uv, 0.);
  if (!SCATTER || color.w == 0.) { return color.rgb; }
  let received = textureSampleLevel(image_b, smooth_clamp, uv, 0.);
  if (received.w < 1e-3) { return color.rgb; }
  // The four half-size pixels around this one, favouring those of the same material.
  let p = uv * frame.size.xy * .5 - .5;
  let f = fract(p);
  let last = vec2i(textureDimensions(image_c)) - 1;
  var sum = vec4f(0.);
  for (var i = 0; i < 4; i++) {
    let o = vec2i(i & 1, i >> 1);
    let s = textureLoad(image_c, clamp(vec2i(floor(p)) + o, vec2i(0), last), 0);
    let k = mix(1. - f, f, vec2f(o));
    sum += s * (k.x * k.y * (saturate(1. - abs(s.w - received.w) / max(s.w, received.w)) + .02));
  }
  if (sum.w < 1e-4) { return color.rgb; }
  let ratio = clamp((sum.rgb / sum.w + .002) / (received.rgb / received.w + .002), vec3f(0.), vec3f(6.));
  let share = saturate(abs(color.w) / max(luma(color.rgb), 1e-5));
  return color.rgb * (1. + share * (ratio - 1.));
}
// Averages pictures of a scene that stands still. The weight is the blend factor.
@fragment fn gather(in: Screen) -> @location(0) vec4f {
  return vec4f(diffused(in.uv), frame.sample.z);
}
// Compresses the brightest channel and lets very bright light turn white, so blood stays red
// and bone keeps its tone instead of clipping one channel at a time.
fn tone(c: vec3f) -> vec3f {
  let peak = max(c.r, max(c.g, c.b));
  if (peak <= 1e-6) { return vec3f(0.); }
  // Slight toe, straight middle, and a long shoulder that still separates 2 from 10 times white.
  let x = peak * peak / (peak + .025);
  let y = select(x, 1. - .48 * pow(1. + max(x - .52, 0.) / (.48 * 1.15), -1.15), x > .52);
  let bleach = saturate(1. - 1. / (1. + max(peak - .72, 0.) * .20));
  return mix(c / peak, vec3f(1.), bleach) * y;
}
fn encode(c: vec3f) -> vec3f {
  let v = saturate(c);
  return select(1.055 * pow(v, vec3f(1. / 2.4)) - .055, v * 12.92, v <= vec3f(.0031308));
}
fn noise(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(12.9898, 78.233)) + frame.eye.w * 7.13) * 43758.5453); }
fn finish(uv: vec2f, at: vec2f, scene: vec3f) -> vec4f {
  let bloom = tent(image_d, uv) * frame.sample.w;
  let aspect = frame.size.z / frame.size.w;
  let p = (uv - .5) * vec2f(min(aspect, 1.), min(1. / aspect, 1.));
  let shade = 1. - frame.edge.w * smoothstep(.1, .95, dot(p, p) * 2.6);
  var c = encode(tone((scene + bloom) * frame.key_color.w * shade));
  // Grain is strongest in the mid tones; the last part hides 8-bit steps.
  let g = noise(at) + noise(at + 31.7) - 1.;
  let l = luma(c);
  c += g * (frame.centre.w * (.25 + l * (1. - l) * 3.) + 1. / 255.);
  return vec4f(c, 1.);
}
@fragment fn present(in: Screen) -> @location(0) vec4f { return finish(in.uv, in.at.xy, diffused(in.uv)); }
@fragment fn present_gathered(in: Screen) -> @location(0) vec4f {
  return finish(in.uv, in.at.xy, textureSampleLevel(image_a, smooth_clamp, in.uv, 0.).rgb);
}
// Copies the finished picture to a canvas.
@fragment fn copy(in: Screen) -> @location(0) vec4f {
  return textureSampleLevel(image_a, smooth_clamp, in.uv, 0.);
}
