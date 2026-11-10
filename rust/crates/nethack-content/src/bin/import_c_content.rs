//! Regenerates `rust/content/*.ron` from the C sources.
//!
//! Usage: `import-c-content [NETHACK_SOURCE_ROOT] [OUTPUT_DIR]`

use std::path::PathBuf;

use nethack_content::import::{import_all, CSources};

fn main() {
    let mut args = std::env::args().skip(1);
    let src = args.next().map(CSources::new).unwrap_or_else(CSources::this_repository);
    let out = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content"));
    let catalog = match import_all(&src) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("import failed: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = catalog.write_dir(&out) {
        eprintln!("write failed: {e}");
        std::process::exit(1);
    }
    println!(
        "wrote {} monsters, {} objects, {} artifacts, {} roles, {} races to {}",
        catalog.monsters.len(),
        catalog.objects.len(),
        catalog.artifacts.len(),
        catalog.roles.len(),
        catalog.races.len(),
        out.display()
    );
}
