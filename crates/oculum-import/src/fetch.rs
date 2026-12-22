//! Originals that are not kept in the repository. Each is downloaded once into a folder the
//! caller chooses, and accepted only with the digest it had when it was reviewed.
use crate::{blend::Result, manifest::hex};
use std::{fs, ops::Range, path::Path, process::Command};

pub fn file(folder: &Path, name: &str, url: &str, sha256: &str) -> Result<Vec<u8>> {
    get(folder, name, url, None, sha256)
}

pub fn range(
    folder: &Path,
    name: &str,
    url: &str,
    r: Range<usize>,
    sha256: &str,
) -> Result<Vec<u8>> {
    get(folder, name, url, Some(r), sha256)
}

fn get(
    folder: &Path,
    name: &str,
    url: &str,
    range: Option<Range<usize>>,
    sha256: &str,
) -> Result<Vec<u8>> {
    let path = folder.join(name);
    if !path.exists() {
        fs::create_dir_all(folder)?;
        let part = folder.join(format!("{name}.part"));
        let mut curl = Command::new("curl");
        curl.args(["-fsSL", "--retry", "3", "--max-time", "900", "-o"])
            .arg(&part);
        if let Some(r) = range {
            curl.arg("-r").arg(format!("{}-{}", r.start, r.end - 1));
        }
        if !curl.arg(url).status()?.success() {
            return Err(format!("could not download {url}").into());
        }
        fs::rename(part, &path)?;
        // One request per second is what the public archives ask for.
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    let data = fs::read(&path)?;
    if hex(&data) != sha256 {
        return Err(format!("{} differs from the reviewed original", path.display()).into());
    }
    Ok(data)
}

/// Write a derived file, unless the one in place already has the same content. `plain` undoes the
/// packing: another encoder gives other bytes for the same content.
pub fn keep_or_write(
    path: &Path,
    data: &[u8],
    plain: impl Fn(&[u8]) -> Result<Vec<u8>>,
) -> Result<Vec<u8>> {
    if let Ok(old) = fs::read(path)
        && plain(&old).ok() == plain(data).ok()
    {
        println!("{}: unchanged", path.display());
        return Ok(old);
    }
    fs::write(path, data)?;
    println!("{}: written, {} bytes", path.display(), data.len());
    Ok(data.to_vec())
}
