//! Reads the attached-header NRRD volumes used by 3D Slicer atlases.
use std::io::Read;

/// 16-bit volume. `origin + i * step[0] + j * step[1] + k * step[2]` is the voxel centre in mm,
/// in the file's own axes (`space`).
pub struct Volume {
    pub size: [usize; 3],
    pub step: [[f32; 3]; 3],
    pub origin: [f32; 3],
    pub space: String,
    pub data: Vec<i16>,
}

fn numbers(s: &str) -> Vec<f32> {
    s.split(|c: char| "(), ".contains(c)).filter_map(|v| v.parse().ok()).collect()
}

pub fn read(bytes: &[u8]) -> Result<Volume, String> {
    let end = bytes.windows(2).position(|w| w == b"\n\n").ok_or("no header end")?;
    let header = std::str::from_utf8(&bytes[..end]).map_err(|e| e.to_string())?;
    if !header.starts_with("NRRD") {
        return Err("not an NRRD file".into());
    }
    let field = |name: &str| {
        header.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':').map(|v| v.trim_start_matches('=').trim()))
    };
    let kind = field("type").unwrap_or_default();
    if !matches!(kind, "short" | "int16" | "signed short") || field("endian") != Some("little") {
        return Err(format!("unsupported type {kind}"));
    }
    let size: Vec<usize> = numbers(field("sizes").ok_or("sizes")?).iter().map(|&v| v as usize).collect();
    let step = numbers(field("space directions").ok_or("space directions")?);
    let origin = numbers(field("space origin").ok_or("space origin")?);
    if size.len() != 3 || step.len() != 9 || origin.len() != 3 {
        return Err("expected a 3D volume".into());
    }
    let body = &bytes[end + 2..];
    let raw = match field("encoding") {
        Some("raw") => body.to_vec(),
        Some("gzip" | "gz") => {
            let mut out = vec![];
            flate2::read::GzDecoder::new(body).read_to_end(&mut out).map_err(|e| e.to_string())?;
            out
        }
        e => return Err(format!("unsupported encoding {e:?}")),
    };
    let n = size.iter().product::<usize>();
    if raw.len() < n * 2 {
        return Err("truncated".into());
    }
    Ok(Volume {
        size: [size[0], size[1], size[2]],
        step: std::array::from_fn(|i| std::array::from_fn(|j| step[i * 3 + j])),
        origin: [origin[0], origin[1], origin[2]],
        space: field("space").unwrap_or_default().into(),
        data: raw[..n * 2].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect(),
    })
}
