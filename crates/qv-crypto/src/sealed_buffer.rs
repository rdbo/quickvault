// SPDX-License-Identifier: AGPL-3.0-or-later

//! Sealed scratch memory for plaintext too large to lock (spec 0008 §1.2,
//! 0003 §6.5; plan 0075): an in-app photo or recording held until it is
//! saved into the vault.
//!
//! Content is appended and read back by offset. Each full 64 KiB block is
//! sealed with XChaCha20-Poly1305 under a random key that lives in a locked
//! [`SecretArray`]. The nonce is the buffer's random ID followed by the
//! block's index, and the associated data names this use, so a block that
//! is altered, moved or taken from another buffer fails to open. Only the
//! block being filled is plaintext, in a locked [`SecretBytes`]; a block is
//! sealed in place there and only its ciphertext is copied out, so the
//! ciphertext in ordinary memory (which may be swapped) is all that leaves
//! locked memory. Reading opens one block at a time into a locked buffer.
//! Dropping the buffer wipes the key and the open block, which leaves the
//! ciphertext unreadable. Nothing here is persisted or a storage format: the
//! vault encrypts saved content again under its own keys (0004 §3.3).

use core::fmt;

use zeroize::Zeroize;

use crate::error::CryptoError;
use crate::memory::{SecretArray, SecretBytes};
use crate::primitives::{NONCE_LEN, TAG_LEN, xchacha_open_in_place, xchacha_seal_in_place};
use crate::rng::random_array;

/// Associated data of every block.
const AAD: &[u8] = b"qv-sealed-buffer/1";

/// Plaintext bytes per sealed block.
pub const SEALED_BLOCK: usize = 64 * 1024;

/// Append-only sealed memory with random-access reads.
pub struct SealedBuffer {
    key: SecretArray<32>,
    id: [u8; 16],
    /// Sealed full blocks: ciphertext followed by the tag.
    blocks: Vec<Box<[u8]>>,
    /// The block being filled, plaintext.
    tail: SecretBytes,
    tail_len: usize,
    limit: u64,
}

impl fmt::Debug for SealedBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SealedBuffer(<redacted>)")
    }
}

impl SealedBuffer {
    /// An empty buffer that holds at most `limit` bytes. Fails closed if the
    /// OS random number generator fails.
    pub fn new(limit: u64) -> Result<Self, CryptoError> {
        Ok(Self {
            key: SecretArray::random()?,
            id: random_array()?,
            blocks: Vec::new(),
            tail: SecretBytes::zeroed(SEALED_BLOCK),
            tail_len: 0,
            limit,
        })
    }

    /// Bytes held.
    pub fn len(&self) -> u64 {
        // At most `limit`, which is a u64; the block count fits.
        self.blocks.len() as u64 * SEALED_BLOCK as u64 + self.tail_len as u64
    }

    /// Whether nothing is held.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `false` if the key's or the open block's pages could not be locked
    /// (reduced protection, reported by [`crate::memory_protection`]).
    pub fn is_locked(&self) -> bool {
        self.key.is_locked() && self.tail.is_locked()
    }

    fn nonce(&self, index: usize) -> [u8; NONCE_LEN] {
        let mut nonce = [0u8; NONCE_LEN];
        nonce[..16].copy_from_slice(&self.id);
        nonce[16..].copy_from_slice(&(index as u64).to_le_bytes());
        nonce
    }

    /// Appends `data`. Past the limit nothing is appended and
    /// `LimitExceeded` is returned.
    pub fn push(&mut self, mut data: &[u8]) -> Result<(), CryptoError> {
        let fits = self
            .len()
            .checked_add(data.len() as u64)
            .is_some_and(|n| n <= self.limit);
        if !fits {
            return Err(CryptoError::LimitExceeded);
        }
        while !data.is_empty() {
            let room = SEALED_BLOCK - self.tail_len;
            let take = room.min(data.len());
            let (now, rest) = data.split_at(take);
            self.tail.expose_secret_mut()[self.tail_len..self.tail_len + take].copy_from_slice(now);
            self.tail_len += take;
            data = rest;
            if self.tail_len == SEALED_BLOCK {
                self.seal_tail()?;
            }
        }
        Ok(())
    }

    /// Seals the full open block in place and keeps only its ciphertext.
    fn seal_tail(&mut self) -> Result<(), CryptoError> {
        let nonce = self.nonce(self.blocks.len());
        let tag = xchacha_seal_in_place(
            self.key.expose_secret(),
            &nonce,
            AAD,
            self.tail.expose_secret_mut(),
        )?;
        let mut sealed = vec![0u8; SEALED_BLOCK + TAG_LEN].into_boxed_slice();
        sealed[..SEALED_BLOCK].copy_from_slice(self.tail.expose_secret());
        sealed[SEALED_BLOCK..].copy_from_slice(&tag);
        self.tail.expose_secret_mut().zeroize();
        self.tail_len = 0;
        self.blocks.push(sealed);
        Ok(())
    }

    /// Fills `out` with the bytes at `offset`. A range past the end is
    /// `LimitExceeded`; a block that fails to open is `Integrity`, and `out`
    /// is wiped.
    pub fn read(&self, offset: u64, out: &mut [u8]) -> Result<(), CryptoError> {
        let end = offset
            .checked_add(out.len() as u64)
            .ok_or(CryptoError::LimitExceeded)?;
        if end > self.len() {
            return Err(CryptoError::LimitExceeded);
        }
        let mut open: Option<(usize, SecretBytes)> = None;
        let mut done = 0;
        while done < out.len() {
            let at = offset + done as u64;
            // Below `len`, so the index is a valid block or the open tail.
            let index = usize::try_from(at / SEALED_BLOCK as u64)
                .map_err(|_| CryptoError::LimitExceeded)?;
            let within = (at % SEALED_BLOCK as u64) as usize;
            let take = (SEALED_BLOCK - within).min(out.len() - done);
            let source: &[u8] = if index < self.blocks.len() {
                if open.as_ref().is_none_or(|(i, _)| *i != index) {
                    match self.open_block(index) {
                        Ok(block) => open = Some((index, block)),
                        Err(e) => {
                            out.zeroize();
                            return Err(e);
                        }
                    }
                }
                match open.as_ref() {
                    Some((_, block)) => block.expose_secret(),
                    None => return Err(CryptoError::Internal),
                }
            } else {
                self.tail.expose_secret()
            };
            out[done..done + take].copy_from_slice(&source[within..within + take]);
            done += take;
        }
        Ok(())
    }

    /// Opens one sealed block into a locked buffer.
    fn open_block(&self, index: usize) -> Result<SecretBytes, CryptoError> {
        let sealed = self.blocks.get(index).ok_or(CryptoError::Internal)?;
        let mut tag = [0u8; TAG_LEN];
        tag.copy_from_slice(&sealed[SEALED_BLOCK..]);
        let mut block = SecretBytes::zeroed(SEALED_BLOCK);
        block
            .expose_secret_mut()
            .copy_from_slice(&sealed[..SEALED_BLOCK]);
        xchacha_open_in_place(
            self.key.expose_secret(),
            &self.nonce(index),
            AAD,
            block.expose_secret_mut(),
            &tag,
        )?;
        Ok(block)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn pattern(len: usize, seed: u8) -> Vec<u8> {
        (0..len)
            .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
            .collect()
    }

    // 0012 §1: Swap/hibernation leaks
    #[test]
    fn sealed_buffer_round_trips_across_blocks_and_reads_any_range() {
        for len in [
            0,
            1,
            SEALED_BLOCK - 1,
            SEALED_BLOCK,
            SEALED_BLOCK + 1,
            3 * SEALED_BLOCK + 17,
        ] {
            let data = pattern(len, 7);
            let mut b = SealedBuffer::new(1 << 30).unwrap();
            // Uneven pieces, so blocks fill across several pushes.
            for piece in data.chunks(10_007) {
                b.push(piece).unwrap();
            }
            assert_eq!(b.len(), len as u64);
            assert_eq!(b.blocks.len(), len / SEALED_BLOCK);
            let mut all = vec![0u8; len];
            b.read(0, &mut all).unwrap();
            assert_eq!(all, data);
            for (start, n) in [(0, 1), (SEALED_BLOCK - 3, 7), (len / 2, len / 3)] {
                if start + n <= len {
                    let mut out = vec![0u8; n];
                    b.read(start as u64, &mut out).unwrap();
                    assert_eq!(out, data[start..start + n]);
                }
            }
        }
    }

    #[test]
    fn sealed_buffer_keeps_only_ciphertext_outside_the_open_block() {
        let data = pattern(2 * SEALED_BLOCK, 3);
        let mut b = SealedBuffer::new(1 << 20).unwrap();
        b.push(&data).unwrap();
        for (i, sealed) in b.blocks.iter().enumerate() {
            let plain = &data[i * SEALED_BLOCK..(i + 1) * SEALED_BLOCK];
            assert_ne!(&sealed[..SEALED_BLOCK], plain);
        }
        assert_eq!(b.tail_len, 0);
        assert!(b.tail.expose_secret().iter().all(|&x| x == 0));
    }

    #[test]
    fn sealed_buffer_refuses_past_its_limit_and_past_its_end() {
        let mut b = SealedBuffer::new(10).unwrap();
        b.push(&[1; 6]).unwrap();
        assert!(matches!(b.push(&[2; 5]), Err(CryptoError::LimitExceeded)));
        assert_eq!(b.len(), 6, "a refused push appends nothing");
        b.push(&[2; 4]).unwrap();
        let mut out = [0u8; 2];
        assert!(matches!(
            b.read(9, &mut out),
            Err(CryptoError::LimitExceeded)
        ));
        assert!(matches!(
            b.read(u64::MAX, &mut out),
            Err(CryptoError::LimitExceeded)
        ));
    }

    // 0012 §1: Swap/hibernation leaks
    #[test]
    fn sealed_buffer_blocks_fail_when_altered_moved_or_foreign() {
        let data = pattern(3 * SEALED_BLOCK, 9);
        let mut a = SealedBuffer::new(1 << 20).unwrap();
        a.push(&data).unwrap();
        let mut out = vec![0u8; SEALED_BLOCK];

        let mut altered = SealedBuffer::new(1 << 20).unwrap();
        altered.push(&data).unwrap();
        altered.blocks[1][100] ^= 1;
        assert!(matches!(
            altered.read(SEALED_BLOCK as u64, &mut out),
            Err(CryptoError::Integrity)
        ));
        assert!(
            out.iter().all(|&x| x == 0),
            "a failed read wipes the output"
        );
        altered.read(0, &mut out).unwrap();

        let mut moved = SealedBuffer::new(1 << 20).unwrap();
        moved.push(&data).unwrap();
        moved.blocks.swap(0, 2);
        assert!(matches!(
            moved.read(0, &mut out),
            Err(CryptoError::Integrity)
        ));

        let mut foreign = SealedBuffer::new(1 << 20).unwrap();
        foreign.push(&data).unwrap();
        foreign.blocks[0] = a.blocks[0].clone();
        assert!(matches!(
            foreign.read(0, &mut out),
            Err(CryptoError::Integrity)
        ));
        assert_eq!(format!("{a:?}"), "SealedBuffer(<redacted>)");
    }
}
