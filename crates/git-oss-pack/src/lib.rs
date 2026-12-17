//! Git packfile v2 and pack index v2 generation, parsing, and verification.

use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use git_oss_core::{CoreError, HashAlgorithm, ObjectId};
use git_oss_objects::{ObjectType, RawObject};
use thiserror::Error;

const PACK_MAGIC: &[u8; 4] = b"PACK";
const IDX_MAGIC: &[u8; 4] = b"\xfftOc";

/// Packfile object type codes.
fn object_type_code(kind: ObjectType) -> u8 {
    match kind {
        ObjectType::Commit => 1,
        ObjectType::Tree => 2,
        ObjectType::Blob => 3,
        ObjectType::Tag => 4,
    }
}

fn code_to_object_type(code: u8) -> Result<ObjectType, PackError> {
    match code {
        1 => Ok(ObjectType::Commit),
        2 => Ok(ObjectType::Tree),
        3 => Ok(ObjectType::Blob),
        4 => Ok(ObjectType::Tag),
        other => Err(PackError::UnsupportedObjectType(other)),
    }
}

/// Entry metadata recorded during packfile generation for `.idx` creation.
#[derive(Debug, Clone)]
pub struct PackedEntry {
    pub id: ObjectId,
    pub offset: u64,
    pub crc32: u32,
}

/// Builds a Git packfile v2 from a list of `RawObject`s, returning `(pack_bytes, entries, pack_checksum)`.
pub fn build_pack(
    objects: &[RawObject],
    algo: HashAlgorithm,
) -> Result<(Vec<u8>, Vec<PackedEntry>, ObjectId), PackError> {
    let mut out = Vec::new();
    out.extend_from_slice(PACK_MAGIC);
    out.extend_from_slice(&2u32.to_be_bytes());
    out.extend_from_slice(&(objects.len() as u32).to_be_bytes());

    let mut entries = Vec::with_capacity(objects.len());

    for obj in objects {
        let offset = out.len() as u64;
        let id = obj.id(algo);

        // Encode type (bits 6..4) + size (bits 3..0, then 7 bits per byte)
        let type_code = object_type_code(obj.kind);
        let mut size = obj.data.len();
        let mut first_byte = (type_code << 4) | ((size & 0x0F) as u8);
        size >>= 4;
        if size > 0 {
            first_byte |= 0x80;
        }
        let entry_start = out.len();
        out.push(first_byte);
        while size > 0 {
            let mut b = (size & 0x7F) as u8;
            size >>= 7;
            if size > 0 {
                b |= 0x80;
            }
            out.push(b);
        }

        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&obj.data)?;
        let compressed = encoder.finish()?;
        out.extend_from_slice(&compressed);

        let crc32 = crc32_ieee(&out[entry_start..]);
        entries.push(PackedEntry { id, offset, crc32 });
    }

    let pack_checksum = algo.hash(&out);
    out.extend_from_slice(pack_checksum.as_bytes());
    Ok((out, entries, pack_checksum))
}

/// Builds a Git pack index v2 (`.idx`) for `entries` and `pack_checksum`.
pub fn build_pack_index(
    entries: &[PackedEntry],
    pack_checksum: &ObjectId,
    algo: HashAlgorithm,
) -> Vec<u8> {
    let mut sorted = entries.to_vec();
    sorted.sort_by_key(|a| a.id);

    let mut out = Vec::new();
    out.extend_from_slice(IDX_MAGIC);
    out.extend_from_slice(&2u32.to_be_bytes());

    // 256-entry fanout table
    let mut fanout = [0u32; 256];
    for e in &sorted {
        let first_byte = e.id.as_bytes()[0] as usize;
        for count in &mut fanout[first_byte..] {
            *count += 1;
        }
    }
    for count in fanout {
        out.extend_from_slice(&count.to_be_bytes());
    }

    // Sorted object IDs
    for e in &sorted {
        out.extend_from_slice(e.id.as_bytes());
    }

    // CRC32s
    for e in &sorted {
        out.extend_from_slice(&e.crc32.to_be_bytes());
    }

    // 4-byte offsets
    for e in &sorted {
        out.extend_from_slice(&(e.offset as u32).to_be_bytes());
    }

    // Packfile checksum
    out.extend_from_slice(pack_checksum.as_bytes());

    // Index checksum
    let idx_checksum = algo.hash(&out);
    out.extend_from_slice(idx_checksum.as_bytes());
    out
}

/// Unpacks all objects from a packfile v2, resolving `OFS_DELTA` (6) and `REF_DELTA` (7) entries.
pub fn unpack_pack_with_deltas(
    data: &[u8],
    algo: HashAlgorithm,
) -> Result<Vec<(ObjectId, RawObject)>, PackError> {
    use std::collections::HashMap;

    let hash_len = algo.digest_len();
    if data.len() < 12 + hash_len {
        return Err(PackError::Truncated);
    }
    if &data[0..4] != PACK_MAGIC {
        return Err(PackError::InvalidMagic);
    }
    let version = u32::from_be_bytes(data[4..8].try_into().unwrap());
    if version != 2 {
        return Err(PackError::UnsupportedVersion(version));
    }
    let count = u32::from_be_bytes(data[8..12].try_into().unwrap()) as usize;
    let content_end = data.len() - hash_len;

    let mut pos = 12;
    let mut by_offset: HashMap<usize, usize> = HashMap::with_capacity(count);
    let mut by_id: HashMap<ObjectId, usize> = HashMap::with_capacity(count);
    let mut out: Vec<(ObjectId, RawObject)> = Vec::with_capacity(count);

    for _ in 0..count {
        if pos >= content_end {
            return Err(PackError::Truncated);
        }
        let entry_offset = pos;
        let mut b = data[pos];
        pos += 1;
        let type_code = (b >> 4) & 0x07;
        let mut size = (b & 0x0F) as usize;
        let mut shift = 4;
        while b & 0x80 != 0 {
            if pos >= content_end {
                return Err(PackError::Truncated);
            }
            b = data[pos];
            pos += 1;
            size |= ((b & 0x7F) as usize) << shift;
            shift += 7;
        }

        let raw = match type_code {
            1..=4 => {
                let kind = code_to_object_type(type_code)?;
                let mut decoder = ZlibDecoder::new(&data[pos..content_end]);
                let mut payload = Vec::with_capacity(size);
                decoder.read_to_end(&mut payload)?;
                pos += decoder.total_in() as usize;
                RawObject::new(kind, payload)
            }
            6 => {
                // OFS_DELTA: negative offset varint
                let mut c = data[pos];
                pos += 1;
                let mut neg_offset = (c & 0x7F) as usize;
                while c & 0x80 != 0 {
                    c = data[pos];
                    pos += 1;
                    neg_offset = ((neg_offset + 1) << 7) | (c & 0x7F) as usize;
                }
                let base_offset = entry_offset
                    .checked_sub(neg_offset)
                    .ok_or(PackError::Truncated)?;
                let &base_idx = by_offset.get(&base_offset).ok_or(PackError::Truncated)?;
                let base = &out[base_idx].1;
                let mut decoder = ZlibDecoder::new(&data[pos..content_end]);
                let mut delta = Vec::with_capacity(size);
                decoder.read_to_end(&mut delta)?;
                pos += decoder.total_in() as usize;
                let reconstructed = apply_delta(&base.data, &delta)?;
                RawObject::new(base.kind, reconstructed)
            }
            7 => {
                // REF_DELTA: base ObjectId
                if pos + hash_len > content_end {
                    return Err(PackError::Truncated);
                }
                let base_id = ObjectId::from_bytes(&data[pos..pos + hash_len])?;
                pos += hash_len;
                let &base_idx = by_id.get(&base_id).ok_or(PackError::Truncated)?;
                let base = &out[base_idx].1;
                let mut decoder = ZlibDecoder::new(&data[pos..content_end]);
                let mut delta = Vec::with_capacity(size);
                decoder.read_to_end(&mut delta)?;
                pos += decoder.total_in() as usize;
                let reconstructed = apply_delta(&base.data, &delta)?;
                RawObject::new(base.kind, reconstructed)
            }
            other => return Err(PackError::UnsupportedObjectType(other)),
        };

        let id = raw.id(algo);
        let idx = out.len();
        by_offset.insert(entry_offset, idx);
        by_id.insert(id, idx);
        out.push((id, raw));
    }

    Ok(out)
}

/// Verifies a packfile v2 header, trailing checksum, and all object entries.
pub fn verify_pack(
    data: &[u8],
    algo: HashAlgorithm,
) -> Result<Vec<(ObjectId, RawObject)>, PackError> {
    let hash_len = algo.digest_len();
    if data.len() < 12 + hash_len {
        return Err(PackError::Truncated);
    }
    if &data[0..4] != PACK_MAGIC {
        return Err(PackError::InvalidMagic);
    }
    let version = u32::from_be_bytes(data[4..8].try_into().unwrap());
    if version != 2 {
        return Err(PackError::UnsupportedVersion(version));
    }
    let count = u32::from_be_bytes(data[8..12].try_into().unwrap()) as usize;

    let content_end = data.len() - hash_len;
    let expected = algo.hash(&data[..content_end]);
    let actual = ObjectId::from_bytes(&data[content_end..])?;
    if expected != actual {
        return Err(PackError::ChecksumMismatch);
    }

    let mut pos = 12;
    let mut objects = Vec::with_capacity(count);
    for _ in 0..count {
        if pos >= content_end {
            return Err(PackError::Truncated);
        }
        let mut b = data[pos];
        pos += 1;
        let type_code = (b >> 4) & 0x07;
        let kind = code_to_object_type(type_code)?;
        let mut size = (b & 0x0F) as usize;
        let mut shift = 4;
        while b & 0x80 != 0 {
            if pos >= content_end {
                return Err(PackError::Truncated);
            }
            b = data[pos];
            pos += 1;
            size |= ((b & 0x7F) as usize) << shift;
            shift += 7;
        }

        let mut decoder = ZlibDecoder::new(&data[pos..content_end]);
        let mut payload = Vec::with_capacity(size);
        decoder.read_to_end(&mut payload)?;
        let consumed = decoder.total_in() as usize;
        pos += consumed;

        let raw = RawObject::new(kind, payload);
        let id = raw.id(algo);
        objects.push((id, raw));
    }

    Ok(objects)
}

/// Applies a Git packfile delta instruction stream to `base` to reconstruct the target object.
pub fn apply_delta(base: &[u8], delta: &[u8]) -> Result<Vec<u8>, PackError> {
    let (base_size, mut pos) = read_varint(delta, 0)?;
    if base_size != base.len() {
        return Err(PackError::DeltaSizeMismatch {
            expected: base_size,
            actual: base.len(),
        });
    }
    let (target_size, p) = read_varint(delta, pos)?;
    pos = p;

    let mut out = Vec::with_capacity(target_size);
    while pos < delta.len() {
        let cmd = delta[pos];
        pos += 1;
        if cmd & 0x80 != 0 {
            // Copy from base
            let mut offset = 0usize;
            let mut size = 0usize;
            if cmd & 0x01 != 0 {
                offset |= usize::from(delta[pos]);
                pos += 1;
            }
            if cmd & 0x02 != 0 {
                offset |= usize::from(delta[pos]) << 8;
                pos += 1;
            }
            if cmd & 0x04 != 0 {
                offset |= usize::from(delta[pos]) << 16;
                pos += 1;
            }
            if cmd & 0x08 != 0 {
                offset |= usize::from(delta[pos]) << 24;
                pos += 1;
            }
            if cmd & 0x10 != 0 {
                size |= usize::from(delta[pos]);
                pos += 1;
            }
            if cmd & 0x20 != 0 {
                size |= usize::from(delta[pos]) << 8;
                pos += 1;
            }
            if cmd & 0x40 != 0 {
                size |= usize::from(delta[pos]) << 16;
                pos += 1;
            }
            if size == 0 {
                size = 0x10000;
            }
            if offset + size > base.len() {
                return Err(PackError::Truncated);
            }
            out.extend_from_slice(&base[offset..offset + size]);
        } else if cmd != 0 {
            // Insert literal bytes
            let len = usize::from(cmd);
            if pos + len > delta.len() {
                return Err(PackError::Truncated);
            }
            out.extend_from_slice(&delta[pos..pos + len]);
            pos += len;
        } else {
            return Err(PackError::UnsupportedObjectType(0));
        }
    }
    if out.len() != target_size {
        return Err(PackError::DeltaSizeMismatch {
            expected: target_size,
            actual: out.len(),
        });
    }
    Ok(out)
}

fn read_varint(data: &[u8], mut pos: usize) -> Result<(usize, usize), PackError> {
    let mut val = 0usize;
    let mut shift = 0;
    loop {
        if pos >= data.len() {
            return Err(PackError::Truncated);
        }
        let b = data[pos];
        pos += 1;
        val |= usize::from(b & 0x7F) << shift;
        if b & 0x80 == 0 {
            return Ok((val, pos));
        }
        shift += 7;
    }
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[derive(Debug, Error)]
pub enum PackError {
    #[error("packfile is truncated")]
    Truncated,
    #[error("invalid packfile magic")]
    InvalidMagic,
    #[error("unsupported packfile version: {0}")]
    UnsupportedVersion(u32),
    #[error("unsupported packfile object type: {0}")]
    UnsupportedObjectType(u8),
    #[error("packfile checksum mismatch")]
    ChecksumMismatch,
    #[error("delta size mismatch: expected {expected}, got {actual}")]
    DeltaSizeMismatch { expected: usize, actual: usize },
    #[error(transparent)]
    Core(#[from] CoreError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
