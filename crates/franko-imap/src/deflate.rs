//! `COMPRESS=DEFLATE` (RFC 4978): rohes Deflate in beide Richtungen, unterhalb der Rahmung und
//! oberhalb von TLS. Jeder Schreibvorgang endet mit einem Sync-Flush, damit die Gegenseite den
//! Befehl sofort ganz lesen kann.

use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};

/// Zustand beider Richtungen einer Verbindung.
#[derive(Debug)]
pub(crate) struct Deflate {
    out: Compress,
    input: Decompress,
}

impl Default for Deflate {
    fn default() -> Self {
        Self {
            out: Compress::new(Compression::default(), false),
            input: Decompress::new(false),
        }
    }
}

fn invalid() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, "deflate")
}

impl Deflate {
    /// Packt einen Schreibvorgang.
    pub fn pack(&mut self, mut data: &[u8]) -> std::io::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(data.len() / 2 + 64);
        loop {
            let before = self.out.total_in();
            self.out
                .compress_vec(data, &mut out, FlushCompress::Sync)
                .map_err(|_| invalid())?;
            data = &data[(self.out.total_in() - before) as usize..];
            // Erst freier Platz am Ende zeigt, dass der Flush ganz draußen ist.
            if data.is_empty() && out.len() < out.capacity() {
                return Ok(out);
            }
            out.reserve(data.len() / 2 + 1024);
        }
    }

    /// Entpackt, was angekommen ist; angefangene Blöcke gehen beim nächsten Aufruf weiter.
    pub fn unpack(&mut self, mut data: &[u8], mut push: impl FnMut(&[u8])) -> std::io::Result<()> {
        let mut buf = vec![0u8; 32 * 1024];
        loop {
            let (total_in, total_out) = (self.input.total_in(), self.input.total_out());
            let status = self
                .input
                .decompress(data, &mut buf, FlushDecompress::Sync)
                .map_err(|_| invalid())?;
            let read = (self.input.total_in() - total_in) as usize;
            let written = (self.input.total_out() - total_out) as usize;
            data = &data[read..];
            push(&buf[..written]);
            if status == Status::StreamEnd || (data.is_empty() && written < buf.len()) {
                return Ok(());
            }
            if read == 0 && written == 0 {
                return Err(invalid());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn both_directions_survive_any_split() {
        let (mut a, mut b) = (Deflate::default(), Deflate::default());
        let mut noise = 1u32;
        let random: Vec<u8> = (0..200_000)
            .map(|_| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (noise >> 24) as u8
            })
            .collect();
        let zeros = vec![0u8; 3_000_000];
        let texts = [&b"F0001 NOOP\r\n"[..], b"", &random, &zeros, b"x"];
        for (text, step) in texts.into_iter().zip([1, 1, 7, 4096, 1]) {
            let packed = a.pack(text).unwrap();
            let mut out = Vec::new();
            for part in packed.chunks(step) {
                b.unpack(part, |d| out.extend_from_slice(d)).unwrap();
            }
            assert!(out == text, "{} Bytes in Stücken zu {step}", text.len());
        }
    }

    #[test]
    fn headers_shrink_and_garbage_is_an_error() {
        let line = "* 1 FETCH (UID 1 FLAGS (\\Seen) ENVELOPE (\"Mon, 7 Dec 2026\" \"Hallo\"))\r\n";
        let text = line.repeat(500);
        let packed = Deflate::default().pack(text.as_bytes()).unwrap();
        assert!(packed.len() * 10 < text.len(), "{}", packed.len());
        assert!(
            Deflate::default()
                .unpack(b"* OK kein Deflate\r\n", |_| {})
                .is_err()
        );
    }
}
