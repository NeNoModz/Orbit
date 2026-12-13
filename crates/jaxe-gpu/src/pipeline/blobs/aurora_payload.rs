//! Orbit 0.5, 2026-12-13. Retain the validated file buffer until D3D12 returns.
//! The header and encoding are unchanged from Jaxe.
use std::sync::Arc;

/// An entry's header: [`TAG`], the blob's length (u64, little-endian) and
/// the first 16 bytes of its blake3 hash; the blob follows.
const TAG: &[u8; 8] = b"VICBLOB1";
pub(super) const HEADER: usize = 8 + 8 + 16;

pub(super) fn header(blob: &[u8]) -> [u8; HEADER] {
    let mut header = [0u8; HEADER];
    header[..8].copy_from_slice(TAG);
    header[8..16].copy_from_slice(&(blob.len() as u64).to_le_bytes());
    header[16..].copy_from_slice(&blake3::hash(blob).as_bytes()[..16]);
    header
}

pub(super) struct Payload(Storage);

enum Storage {
    File(Vec<u8>),
    Queue(Arc<[u8]>),
}

impl Payload {
    pub(super) fn from_disk(file: Vec<u8>) -> Option<Self> {
        let body = file.get(HEADER..)?;
        if file.get(..8)? != TAG || file[8..16] != (body.len() as u64).to_le_bytes()
            || file[16..HEADER] != blake3::hash(body).as_bytes()[..16]
        {
            return None;
        }
        Some(Self(Storage::File(file)))
    }

    pub(super) fn queued(blob: Arc<[u8]>) -> Self {
        Self(Storage::Queue(blob))
    }

    pub(super) fn bytes(&self) -> &[u8] {
        match &self.0 {
            Storage::File(file) => &file[HEADER..],
            Storage::Queue(blob) => blob,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_keeps_original_allocation() {
        let body = vec![0x5a; 1024 * 1024];
        let file = [header(&body).as_slice(), &body].concat();
        let address = file[HEADER..].as_ptr();
        let loaded = Payload::from_disk(file).unwrap();
        assert_eq!(loaded.bytes().as_ptr(), address);
        assert_eq!(loaded.bytes(), body);
    }

    #[test]
    fn queued_bytes_have_no_header_and_outlive_writer() {
        let blob: Arc<[u8]> = Arc::from(&b"queued"[..]);
        let loaded = Payload::queued(blob.clone());
        let address = blob.as_ptr();
        drop(blob);
        assert_eq!(loaded.bytes().as_ptr(), address);
        assert_eq!(loaded.bytes(), b"queued");
    }

    #[test]
    fn rejects_corrupt_header_body_and_truncation() {
        let body = b"driver cache";
        let file = [header(body).as_slice(), body].concat();
        for n in 0..file.len() {
            assert!(Payload::from_disk(file[..n].to_vec()).is_none());
        }
        for pos in 0..file.len() {
            let mut bad = file.clone();
            bad[pos] ^= 1;
            assert!(Payload::from_disk(bad).is_none());
        }
    }
}
