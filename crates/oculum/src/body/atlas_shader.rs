//! The text of the atlas's shaders, for the app, for the check of all shaders and for the native test
//! of edges (`oculum-preview`), which include this file.

/// Coverage samples of a pixel in the geometry pass. Light is worked out once for each pixel.
pub const EDGE_SAMPLES: u32 = 4;

/// `model.wgsl` and `look.wgsl` are written for several samples of a pixel. With `edges` off the same
/// text reads plain textures: the last argument of a load is then the mip level instead of the sample.
pub fn variant(text: &str, edges: bool) -> String {
    if edges {
        return text.replace("var depth: texture_depth_2d", "var depth: texture_depth_multisampled_2d");
    }
    text.replace("texture_multisampled_2d<", "texture_2d<")
        .replace("texture_depth_multisampled_2d", "texture_depth_2d")
        .replace("const SAMPLES = 4;", "const SAMPLES = 1;")
}
