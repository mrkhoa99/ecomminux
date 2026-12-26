use std::fmt;
use std::pin::Pin;
use std::sync::Arc;

use crate::access::Permission;
use crate::api::Read;
use crate::command::CommandError;

/// One megabyte, for [`FileKind::new`].
pub const MB: u64 = 1024 * 1024;

/// The largest size that a kind can allow.
pub const LARGEST_FILE: u64 = 1024 * MB;

/// What a module accepts, such as photos of up to 10 MB. The module lists it with [`Accept`], and its
/// commands use the same constant in [`Tx::use_file`](crate::command::Tx::use_file).
#[derive(Clone, Copy, Debug)]
pub struct FileKind {
    name: &'static str,
    permission: &'static Permission,
    types: &'static [FileType],
    largest: u64,
}

impl FileKind {
    /// `name` is `<module>.<name>`, such as `people.photo`. A caller needs `permission` to send a file.
    /// `largest` is in bytes.
    pub const fn new(
        name: &'static str,
        permission: &'static Permission,
        types: &'static [FileType],
        largest: u64,
    ) -> Self {
        Self {
            name,
            permission,
            types,
            largest,
        }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn permission(&self) -> &'static Permission {
        self.permission
    }

    pub const fn types(&self) -> &'static [FileType] {
        self.types
    }

    pub const fn largest(&self) -> u64 {
        self.largest
    }

    /// The type of a file that starts with these bytes, or `None` if this kind does not accept it.
    pub fn accepts(&self, start: &[u8]) -> Option<FileType> {
        let found = FileType::of(start);
        let accepted = self.types.contains(&found) || self.types.contains(&FileType::Any);
        accepted.then_some(found)
    }
}

/// A type that the platform recognises by the first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FileType {
    Jpeg,
    Png,
    Gif,
    WebP,
    Avif,
    Mp3,
    Mp4,
    Pdf,
    /// Also documents that are ZIP files inside, such as EPUB and DOCX.
    Zip,
    /// Everything, also files that could run code, such as SVG images and web pages. They can only be
    /// downloaded.
    Any,
}

impl FileType {
    /// How many bytes [`FileKind::accepts`] looks at.
    pub const START: usize = 32;

    /// The type of a file that starts with these bytes.
    pub fn of(start: &[u8]) -> Self {
        match start {
            [0xFF, 0xD8, 0xFF, ..] => Self::Jpeg,
            [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => Self::Png,
            [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Self::Gif,
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => Self::WebP,
            [_, _, _, _, b'f', b't', b'y', b'p', brands @ ..] => Self::of_brands(brands),
            [b'I', b'D', b'3', ..] => Self::Mp3,
            // The start of a frame of sound, with the bits for "layer 3".
            [0xFF, second, ..] if second & 0xE6 == 0xE2 => Self::Mp3,
            [b'%', b'P', b'D', b'F', b'-', ..] => Self::Pdf,
            [b'P', b'K', 3, 4, ..] => Self::Zip,
            _ => Self::Any,
        }
    }

    /// AVIF images and MP4 films start in the same way, and then say what they are.
    fn of_brands(brands: &[u8]) -> Self {
        const FILMS: [&[u8]; 10] = [
            b"isom", b"iso2", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"avc1", b"M4V ",
            b"MSNV",
        ];
        let main = brands.get(..4).unwrap_or_default();
        if FILMS.contains(&main) {
            Self::Mp4
        } else if brands.chunks(4).any(|brand| brand == b"avif") {
            Self::Avif
        } else {
            Self::Any
        }
    }

    /// For the header `Content-Type`.
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Gif => "image/gif",
            Self::WebP => "image/webp",
            Self::Avif => "image/avif",
            Self::Mp3 => "audio/mpeg",
            Self::Mp4 => "video/mp4",
            Self::Pdf => "application/pdf",
            Self::Zip => "application/zip",
            Self::Any => "application/octet-stream",
        }
    }
}

impl fmt::Display for FileType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::Gif => "GIF",
            Self::WebP => "WebP",
            Self::Avif => "AVIF",
            Self::Mp3 => "MP3",
            Self::Mp4 => "MP4",
            Self::Pdf => "PDF",
            Self::Zip => "ZIP",
            Self::Any => "any file",
        })
    }
}

type MayRead = Arc<dyn Fn(Read<i64>) -> Asking + Send + Sync>;
type Asking = Pin<Box<dyn Future<Output = Result<bool, CommandError>> + Send>>;

/// A kind in the list of a module, and who may read its files.
#[derive(Clone)]
pub struct Accept {
    kind: FileKind,
    may_read: Option<MayRead>,
}

impl fmt::Debug for Accept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Accept({})", self.kind.name)
    }
}

impl Accept {
    /// Anybody can read the files, and browsers can keep them.
    pub fn public(kind: FileKind) -> Self {
        Self {
            kind,
            may_read: None,
        }
    }

    /// `may_read` gets the ID of the file and the caller. It is asked each time, before anything is
    /// given out. For the caller, `false` looks like a file that does not exist, and so does the error
    /// of [`Database::check`](crate::command::Database::check).
    pub fn private<F, W>(kind: FileKind, may_read: F) -> Self
    where
        F: Fn(Read<i64>) -> W + Send + Sync + 'static,
        W: Future<Output = Result<bool, CommandError>> + Send + 'static,
    {
        Self {
            kind,
            may_read: Some(Arc::new(move |read| Box::pin(may_read(read)))),
        }
    }

    pub fn kind(&self) -> &FileKind {
        &self.kind
    }

    pub fn is_public(&self) -> bool {
        self.may_read.is_none()
    }

    /// Asks the module. A public file is always allowed.
    pub async fn allows(&self, read: Read<i64>) -> Result<bool, CommandError> {
        let Some(may_read) = &self.may_read else {
            return Ok(true);
        };
        match may_read(read).await {
            // Another answer than for an unknown file would say that the file exists.
            Err(
                CommandError::NotAllowed(_)
                | CommandError::NotFound(_)
                | CommandError::UnknownCaller,
            ) => Ok(false),
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_bytes_decide_the_type() {
        let cases: [(&[u8], FileType); 20] = [
            (b"\xFF\xD8\xFF\xE0\0\x10JFIF", FileType::Jpeg),
            (b"\x89PNG\r\n\x1a\n\0\0", FileType::Png),
            (b"GIF89a..", FileType::Gif),
            (b"RIFF\x10\0\0\0WEBPVP8 ", FileType::WebP),
            (b"\0\0\0\x1cftypavif\0\0\0\0avifmif1", FileType::Avif),
            (b"\0\0\0\x1cftypmif1\0\0\0\0mif1avif", FileType::Avif),
            (b"\0\0\0\x20ftypisom\0\0\x02\0isomiso2", FileType::Mp4),
            (b"ID3\x04\0\0", FileType::Mp3),
            (b"\xFF\xFB\x90\x64", FileType::Mp3),
            (b"%PDF-1.7\n", FileType::Pdf),
            (b"PK\x03\x04\x14\0", FileType::Zip),
            // Not on the list, or only similar.
            (b"", FileType::Any),
            (b"\xFF\xD8", FileType::Any),
            (b"\xFF\xFEh\0i\0", FileType::Any),
            (b"RIFF\x10\0\0\0WAVEfmt ", FileType::Any),
            (b"\0\0\0\x18ftypheic\0\0\0\0mif1heic", FileType::Any),
            (b"\0\0\0\x18ftyp", FileType::Any),
            (b"<svg xmlns=\"http://www.w3.org/2000/svg\">", FileType::Any),
            (b"MZ\x90\0\x03", FileType::Any),
            (b" \x89PNG\r\n\x1a\n", FileType::Any),
        ];
        for (start, expected) in cases {
            assert_eq!(FileType::of(start), expected, "{start:?}");
        }
    }

    #[test]
    fn a_kind_accepts_only_its_types() {
        const EDIT: Permission = Permission::new("people.edit", "Edit");
        const PHOTO: FileKind = FileKind::new("people.photo", &EDIT, &[FileType::Png], MB);
        const ALL: FileKind = FileKind::new("people.all", &EDIT, &[FileType::Any], MB);
        let png = b"\x89PNG\r\n\x1a\n";
        assert_eq!(PHOTO.accepts(png), Some(FileType::Png));
        assert_eq!(PHOTO.accepts(b"GIF89a"), None);
        assert_eq!(PHOTO.accepts(b"<html>"), None);
        assert_eq!(ALL.accepts(png), Some(FileType::Png));
        assert_eq!(ALL.accepts(b"<html>"), Some(FileType::Any));
    }
}
