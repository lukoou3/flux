use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;

use crate::connector::{Source, SourcePollResult};
use crate::error::{Error, Result};
use crate::format::Decoder;
use crate::runtime::RuntimeContext;

pub struct FileSource {
    path: PathBuf,
    decoder: Box<dyn Decoder>,
    reader: Option<BufReader<File>>,
    line: Vec<u8>,
}

impl FileSource {
    pub fn new(path: PathBuf, decoder: Box<dyn Decoder>) -> Self {
        Self {
            path,
            decoder,
            reader: None,
            line: Vec::new(),
        }
    }
}

impl Source for FileSource {
    fn open(&mut self, _context: &RuntimeContext) -> Result<()> {
        let file = File::open(&self.path)
            .map_err(|err| Error::message(format!("failed to open source file '{}': {err}", self.path.display())))?;
        self.reader = Some(BufReader::new(file));
        Ok(())
    }

    fn poll_next(&mut self) -> Result<SourcePollResult> {
        let reader = self
            .reader
            .as_mut()
            .ok_or_else(|| Error::message("file source is not open"))?;

        self.line.clear();
        let bytes = reader.read_until(b'\n', &mut self.line)?;
        if bytes == 0 {
            return Ok(SourcePollResult::End);
        }
        while matches!(self.line.last(), Some(b'\n' | b'\r')) {
            self.line.pop();
        }
        if self.line.is_empty() {
            return Err(Error::message("empty source line"));
        }
        self.decoder.decode(&self.line).map(SourcePollResult::Data)
    }

    fn close(&mut self) -> Result<()> {
        self.reader = None;
        Ok(())
    }
}
