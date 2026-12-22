//! Writing an edited copy: replace only the changed streams in a copy of the input container,
//! check the result, then move it into place. The input file is never opened for writing.

use std::io::{Cursor, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

/// New bytes for one stream, addressed by its path without a leading `/`.
pub struct StreamReplacement {
    pub stream_path: String,
    pub bytes: Vec<u8>,
}

/// Refuses an existing output without `force`, and refuses the input itself even with `force`.
pub fn check_output_path(input: &Path, output: &Path, force: bool) -> Result<()> {
    if same_file(input, output) {
        bail!("{}: the output is the input file; choose another output path", output.display());
    }
    if output.exists() && !force {
        bail!("{}: output file already exists; pass --force to overwrite it", output.display());
    }
    Ok(())
}

/// Copies `original` and overwrites each replaced stream in place, keeping every other stream and
/// the directory entries as they were (design.md D3).
pub fn replace_streams(original: &[u8], replacements: &[StreamReplacement]) -> Result<Vec<u8>> {
    let mut container = cfb::CompoundFile::open(Cursor::new(original.to_vec()))?;
    for replacement in replacements {
        let path = format!("/{}", replacement.stream_path);
        let mut stream = container
            .open_stream(&path)
            .with_context(|| format!("stream {}", replacement.stream_path))?;
        stream.set_len(0)?;
        stream.seek(SeekFrom::Start(0))?;
        stream.write_all(&replacement.bytes)?;
        stream.flush()?;
    }
    container.flush()?;
    Ok(container.into_inner().into_inner())
}

/// Builds the output, runs `check` on it, and only then writes it to `output`.
pub fn write_output(
    input: &Path,
    input_bytes: &[u8],
    replacements: &[StreamReplacement],
    output: &Path,
    force: bool,
    check: impl FnOnce(&[u8]) -> Result<()>,
) -> Result<()> {
    check_output_path(input, output, force)?;
    let new_bytes = if replacements.is_empty() {
        input_bytes.to_vec()
    } else {
        replace_streams(input_bytes, replacements)?
    };
    check(&new_bytes)?;
    write_atomically(output, &new_bytes)
}

/// Writes to a temporary file next to `output`, then renames it, so a failure leaves no partial file.
pub fn write_atomically(output: &Path, bytes: &[u8]) -> Result<()> {
    let temp = temp_path_for(output);
    let result = std::fs::write(&temp, bytes)
        .and_then(|()| std::fs::rename(&temp, output))
        .map_err(|error| anyhow!("{}: cannot write output: {error}", output.display()));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn temp_path_for(output: &Path) -> PathBuf {
    let name = output.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    output.with_file_name(format!(".{name}.rpt-tmp-{}", std::process::id()))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (canonical(a), canonical(b)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// The canonical path, also for a file that does not exist yet (canonicalizing its directory).
fn canonical(path: &Path) -> Option<PathBuf> {
    if let Ok(found) = path.canonicalize() {
        return Some(found);
    }
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.canonicalize().ok()?,
        _ => std::env::current_dir().ok()?,
    };
    Some(parent.join(path.file_name()?))
}
