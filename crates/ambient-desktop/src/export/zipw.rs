//! A zip file written with nothing in it squeezed. A Word file and an ePub are both a zip of
//! small files, and neither needs the files made smaller, so this keeps each as it is and
//! writes the lists a reader looks for. No other library is needed, and an ePub's first entry
//! has to be stored plain, which this does.

/// The checksum a zip entry carries.
pub(crate) fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = crc_table();
    let mut crc = 0xFFFF_FFFF_u32;
    for byte in data {
        let index = usize::try_from((crc ^ u32::from(*byte)) & 0xFF).unwrap_or(0);
        crc = TABLE.get(index).copied().unwrap_or(0) ^ (crc >> 8);
    }
    !crc
}

/// The table the checksum looks bytes up in, made when the program is built. The index is under
/// 256 in a table of 256, so a mistake would stop the build and not a person's export.
#[allow(clippy::cast_possible_truncation, clippy::indexing_slicing)]
const fn crc_table() -> [u32; 256] {
    let mut table = [0_u32; 256];
    let mut at = 0;
    while at < 256 {
        let mut value = at as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                0xEDB8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[at] = value;
        at += 1;
    }
    table
}

struct Entry {
    name: String,
    crc: u32,
    size: u32,
    offset: u32,
}

/// A zip being written, in memory.
pub(crate) struct Zip {
    out: Vec<u8>,
    entries: Vec<Entry>,
}

fn put16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// 1 January 1980, the first date a zip can say, so the same book is the same bytes.
const DATE: u16 = 0x0021;

impl Zip {
    pub(crate) fn new() -> Self {
        Self {
            out: Vec::new(),
            entries: Vec::new(),
        }
    }

    /// Add a file, as it is. A name that is not plain text, or a file too big for a zip, is an
    /// error.
    pub(crate) fn add(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        let too_big = || "That is too big to put in one file.".to_owned();
        let size = u32::try_from(data.len()).map_err(|_| too_big())?;
        let offset = u32::try_from(self.out.len()).map_err(|_| too_big())?;
        let name_len = u16::try_from(name.len()).map_err(|_| too_big())?;
        let crc = crc32(data);
        put32(&mut self.out, 0x0403_4B50);
        put16(&mut self.out, 20);
        // Bit 11: the name is UTF-8.
        put16(&mut self.out, 0x0800);
        put16(&mut self.out, 0);
        put16(&mut self.out, 0);
        put16(&mut self.out, DATE);
        put32(&mut self.out, crc);
        put32(&mut self.out, size);
        put32(&mut self.out, size);
        put16(&mut self.out, name_len);
        put16(&mut self.out, 0);
        self.out.extend_from_slice(name.as_bytes());
        self.out.extend_from_slice(data);
        self.entries.push(Entry {
            name: name.to_owned(),
            crc,
            size,
            offset,
        });
        Ok(())
    }

    /// The file, with the list of what is in it at the end.
    pub(crate) fn finish(mut self) -> Result<Vec<u8>, String> {
        let too_big = || "That is too big to put in one file.".to_owned();
        let list_at = u32::try_from(self.out.len()).map_err(|_| too_big())?;
        let count = u16::try_from(self.entries.len()).map_err(|_| too_big())?;
        let mut list = Vec::new();
        for entry in &self.entries {
            let name_len = u16::try_from(entry.name.len()).map_err(|_| too_big())?;
            put32(&mut list, 0x0201_4B50);
            put16(&mut list, 20);
            put16(&mut list, 20);
            put16(&mut list, 0x0800);
            put16(&mut list, 0);
            put16(&mut list, 0);
            put16(&mut list, DATE);
            put32(&mut list, entry.crc);
            put32(&mut list, entry.size);
            put32(&mut list, entry.size);
            put16(&mut list, name_len);
            put16(&mut list, 0);
            put16(&mut list, 0);
            put16(&mut list, 0);
            put16(&mut list, 0);
            put32(&mut list, 0);
            put32(&mut list, entry.offset);
            list.extend_from_slice(entry.name.as_bytes());
        }
        let list_len = u32::try_from(list.len()).map_err(|_| too_big())?;
        self.out.extend_from_slice(&list);
        put32(&mut self.out, 0x0605_4B50);
        put16(&mut self.out, 0);
        put16(&mut self.out, 0);
        put16(&mut self.out, count);
        put16(&mut self.out, count);
        put32(&mut self.out, list_len);
        put32(&mut self.out, list_at);
        put16(&mut self.out, 0);
        Ok(self.out)
    }
}

#[cfg(test)]
mod tests {
    use super::{Zip, crc32};

    #[test]
    fn the_checksum_is_the_one_every_zip_reader_expects() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(
            crc32(b"The quick brown fox jumps over the lazy dog"),
            0x414F_A339
        );
    }

    #[test]
    fn a_zip_has_its_files_in_order_and_a_list_at_the_end() {
        let mut zip = Zip::new();
        zip.add("mimetype", b"application/epub+zip").expect("add");
        zip.add("a/b.txt", b"hello").expect("add");
        let bytes = zip.finish().expect("finish");
        // The first entry begins the file, plain, with its name and then its words.
        assert_eq!(&bytes[..4], &[0x50, 0x4B, 0x03, 0x04]);
        assert_eq!(&bytes[30..38], b"mimetype");
        assert_eq!(&bytes[38..58], b"application/epub+zip");
        // It ends with the list's end, which says two files.
        let end = bytes.len() - 22;
        assert_eq!(&bytes[end..end + 4], &[0x50, 0x4B, 0x05, 0x06]);
        assert_eq!(&bytes[end + 10..end + 12], &[2, 0]);
    }
}
