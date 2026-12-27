//! Pages of PDF documents, drawn by Windows. The document is untrusted, so
//! call this only in a restricted process.

use std::io;

use windows::{
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
};

pub struct PdfPages {
    document: PdfDocument,
}

impl PdfPages {
    /// Fails for damaged documents and for those with a password.
    pub fn open(bytes: &[u8]) -> io::Result<Self> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(bytes)?;
        writer.StoreAsync()?.join()?;
        // Otherwise the writer closes the stream.
        writer.DetachStream()?;
        stream.Seek(0)?;
        let document = PdfDocument::LoadFromStreamAsync(&stream)?.join()?;
        Ok(Self { document })
    }

    pub fn count(&self) -> u32 {
        self.document.PageCount().unwrap_or(0)
    }

    /// Width and height of a page, in units of 1/96 inch.
    pub fn size(&self, index: u32) -> io::Result<(f32, f32)> {
        let size = self.document.GetPage(index)?.Size()?;
        Ok((size.Width, size.Height))
    }

    /// A page as a PNG file, `width` pixels wide.
    pub fn draw(&self, index: u32, width: u32) -> io::Result<Vec<u8>> {
        let page = self.document.GetPage(index)?;
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth(width)?;
        // Paper is white, whatever the colors of Windows are.
        options.SetIsIgnoringHighContrast(true)?;
        let stream = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&stream, &options)?
            .join()?;
        let length = u32::try_from(stream.Size()?).map_err(io::Error::other)?;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(length)?.join()?;
        let mut file = vec![0; length as usize];
        reader.ReadBytes(&mut file)?;
        Ok(file)
    }
}
