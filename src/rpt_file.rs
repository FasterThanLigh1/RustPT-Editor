//! Opening a `.rpt`: its CFB streams, and one decoded [`ReportPart`] per `Contents` stream.

use std::io::{Cursor, Read, Write};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use rpt_reader::Rpt;

pub const MAIN_CONTENTS: &str = "Contents";

/// A whole `.rpt` file held in memory.
pub struct RptFile {
    pub bytes: Vec<u8>,
    /// Every stream path in the container, without a leading `/`, in container order.
    pub stream_paths: Vec<String>,
    /// `main` first, then each subreport in ascending `Subdocument N` order.
    pub parts: Vec<ReportPart>,
    /// True when the subdocument streams match the subreport list one to one, so parts after the
    /// first are labelled with subreport names in subreport order.
    pub names_line_up: bool,
}

/// One report definition: the main report or one subreport.
pub struct ReportPart {
    /// `main`, or the subreport's name.
    pub label: String,
    /// `Contents` or `Subdocument N/Contents`.
    pub stream_path: String,
    pub subdocument_index: Option<u32>,
    /// The stream decoded on its own, wrapped in a one-stream container (see design.md D1).
    pub rpt: Rpt,
}

impl RptFile {
    pub fn open(path: &Path) -> Result<RptFile> {
        let bytes = std::fs::read(path).map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => anyhow!("file not found"),
            _ => anyhow!("cannot read file: {error}"),
        })?;
        RptFile::from_bytes(bytes)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<RptFile> {
        if bytes.is_empty() {
            bail!("not a Crystal Reports file: the file is empty");
        }
        let whole = Rpt::read(bytes.as_slice()).map_err(describe_open_error)?;
        let stream_paths = list_streams(&bytes)?;
        let subreport_names: Vec<String> = whole
            .report()
            .subreports
            .iter()
            .map(|subreport| subreport.name.clone())
            .collect();

        let mut parts = vec![ReportPart::decode(&bytes, MAIN_CONTENTS, "main".into(), None)?];
        let subdocument_indexes = subdocument_contents_indexes(&stream_paths);
        let names_line_up = subdocument_indexes.len() == subreport_names.len();
        for (position, index) in subdocument_indexes.into_iter().enumerate() {
            let label = if names_line_up {
                subreport_names[position].clone()
            } else {
                format!("Subdocument {index}")
            };
            let path = format!("Subdocument {index}/Contents");
            parts.push(ReportPart::decode(&bytes, &path, label, Some(index))?);
        }
        Ok(RptFile { bytes, stream_paths, parts, names_line_up })
    }

    pub fn stream_bytes(&self, path: &str) -> Result<Vec<u8>> {
        read_stream(&self.bytes, path)
    }

    /// Counts streams or storages (such as `Embedding N`) whose name starts with `prefix`, at any depth.
    pub fn count_entries(&self, prefix: &str) -> usize {
        let mut seen = std::collections::HashSet::new();
        for path in &self.stream_paths {
            let components: Vec<&str> = path.split('/').collect();
            if let Some(end) = components.iter().position(|name| name.starts_with(prefix)) {
                seen.insert(components[..=end].join("/"));
            }
        }
        seen.len()
    }

    /// Finds a part by `main`, subreport name, `Subdocument N` or `N`.
    pub fn part(&self, selector: &str) -> Result<&ReportPart> {
        let wanted = selector.trim();
        self.parts
            .iter()
            .find(|part| {
                part.label == wanted
                    || part.subdocument_index.is_some_and(|index| {
                        wanted == index.to_string() || wanted == format!("Subdocument {index}")
                    })
            })
            .ok_or_else(|| {
                let choices: Vec<&str> = self.parts.iter().map(|part| part.label.as_str()).collect();
                anyhow!("no report named `{wanted}`; choose one of: {}", choices.join(", "))
            })
    }
}

impl ReportPart {
    fn decode(bytes: &[u8], stream_path: &str, label: String, index: Option<u32>) -> Result<ReportPart> {
        let raw = read_stream(bytes, stream_path)?;
        let rpt = open_wrapped_contents(&raw).with_context(|| format!("stream {stream_path}"))?;
        Ok(ReportPart { label, stream_path: stream_path.to_string(), subdocument_index: index, rpt })
    }

    pub fn display_name(&self) -> String {
        match self.subdocument_index {
            None => "main".to_string(),
            Some(index) => format!("\"{}\" (Subdocument {index})", self.label),
        }
    }
}

/// Decodes raw `Contents` stream bytes by placing them as the only stream of a new container.
pub fn open_wrapped_contents(raw_contents: &[u8]) -> Result<Rpt> {
    let mut container = cfb::CompoundFile::create(Cursor::new(Vec::new()))?;
    container.create_stream(MAIN_CONTENTS)?.write_all(raw_contents)?;
    container.flush()?;
    let wrapped = container.into_inner().into_inner();
    Rpt::read(wrapped.as_slice()).map_err(describe_open_error)
}

/// The root `Contents` stream of a container produced by rpt-rs's write path.
pub fn contents_of(file_bytes: &[u8]) -> Result<Vec<u8>> {
    read_stream(file_bytes, MAIN_CONTENTS)
}

pub fn list_streams(bytes: &[u8]) -> Result<Vec<String>> {
    let container = cfb::CompoundFile::open(Cursor::new(bytes))
        .map_err(|error| anyhow!("not a Crystal Reports file: {error}"))?;
    Ok(container
        .walk()
        .filter(|entry| entry.is_stream())
        .map(|entry| entry.path().to_string_lossy().trim_start_matches('/').to_string())
        .collect())
}

pub fn read_stream(bytes: &[u8], path: &str) -> Result<Vec<u8>> {
    let mut container = cfb::CompoundFile::open(Cursor::new(bytes))
        .map_err(|error| anyhow!("not a Crystal Reports file: {error}"))?;
    let mut stream = container
        .open_stream(format!("/{path}"))
        .map_err(|error| anyhow!("stream {path}: {error}"))?;
    let mut out = Vec::new();
    stream
        .read_to_end(&mut out)
        .map_err(|error| anyhow!("stream {path} is damaged: {error}"))?;
    Ok(out)
}

fn subdocument_contents_indexes(stream_paths: &[String]) -> Vec<u32> {
    let mut indexes: Vec<u32> = stream_paths
        .iter()
        .filter_map(|path| {
            let (storage, stream) = path.split_once('/')?;
            if stream != MAIN_CONTENTS {
                return None;
            }
            storage.strip_prefix("Subdocument ")?.trim().parse().ok()
        })
        .collect();
    indexes.sort_unstable();
    indexes
}

pub fn describe_open_error(error: rpt_reader::Error) -> anyhow::Error {
    // rpt-rs suggests its own CLI's `rpt streams`, which this tool does not have.
    let message = error.to_string().replace("; `rpt streams <file>` shows what did decode", "");
    match error {
        rpt_reader::Error::Container(_) => anyhow!("not a Crystal Reports file: {message}"),
        _ => anyhow!("{message}"),
    }
}
