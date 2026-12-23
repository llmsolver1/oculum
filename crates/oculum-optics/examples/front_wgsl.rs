//! Writes the numbers of the front of the eye into the shaders that draw it, and the shape functions
//! into the guides: `cargo run -p oculum-optics --example front_wgsl`. A test compares them.
use oculum_optics::front::shaders;

fn main() -> std::io::Result<()> {
    for (path, wanted) in shaders()? {
        if std::fs::read_to_string(&path)? != wanted {
            std::fs::write(&path, wanted)?;
            println!("wrote {}", path.display());
        }
    }
    Ok(())
}
