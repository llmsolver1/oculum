//! Sheets of small pictures: what the app and the tool that makes them have to agree on.

/// Side of a picture in pixels, and how many stand in a row.
pub const CELL: usize = 60;
pub const COLUMNS: usize = 8;

/// The sheets of a recipe: the path of each and the text that says what stands in it.
pub fn sheets(recipe: &str) -> impl Iterator<Item = (&str, &str)> {
    const START: &str = "{\"path\":\"";
    recipe.split(START).skip(1).map(|t| (t.split('"').next().unwrap_or(""), t.trim_end().trim_end_matches([',', ']', '\n'])))
}
/// Width and height of a sheet in pixels.
pub fn size(count: usize) -> [usize; 2] {
    [COLUMNS * CELL, count.div_ceil(COLUMNS).max(1) * CELL]
}
/// Front view of the parts with these bounds: centre and half height, with a margin.
pub fn frame(bounds: impl IntoIterator<Item = [[f32; 3]; 2]>) -> Option<([f32; 3], f32)> {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for [a, b] in bounds {
        for k in 0..3 {
            (lo[k], hi[k]) = (lo[k].min(a[k]), hi[k].max(b[k]));
        }
    }
    let centre = [0, 1, 2].map(|k| (lo[k] + hi[k]) * 0.5);
    let half = ((hi[0] - lo[0]).max(hi[1] - lo[1]) * 0.5 * 1.12).max(0.004);
    (lo[0] <= hi[0]).then_some((centre, half))
}
/// The part of a cornea's surface under which its iris is painted: for `Job::irises`.
pub fn iris([lo, hi]: [[f32; 3]; 2]) -> [f32; 4] {
    [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, 1. / (hi[0] - lo[0]).max(1e-6), 1. / (hi[1] - lo[1]).max(1e-6)]
}
