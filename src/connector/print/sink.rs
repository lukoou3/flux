use crate::connector::Sink;
use crate::core::Row;
use crate::error::Result;
use crate::format::Encoder;

pub struct PrintSink {
    encoder: Box<dyn Encoder>,
}

impl PrintSink {
    pub fn new(encoder: Box<dyn Encoder>) -> Self {
        Self { encoder }
    }
}

impl Sink for PrintSink {
    fn invoke(&mut self, row: &dyn Row) -> Result<()> {
        let bytes = self.encoder.encode(row)?;
        println!("{}", String::from_utf8_lossy(bytes));
        Ok(())
    }
}
