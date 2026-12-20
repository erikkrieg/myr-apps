use std::{env, error::Error, path::PathBuf};
use syntect::{dumps::dump_to_uncompressed_file, parsing::SyntaxSet};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=syntaxes");
    let mut builder = SyntaxSet::load_defaults_newlines().into_builder();
    builder.add_from_folder("syntaxes", true)?;
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("syntaxes.packdump");
    dump_to_uncompressed_file(&builder.build(), output)?;
    Ok(())
}
