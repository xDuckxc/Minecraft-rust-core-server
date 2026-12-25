//! Async, bounded Anvil (`.mca`) region-file access.
//!
//! The public operations always execute file and compression work through
//! `tokio::task::spawn_blocking`; callers on the simulation tick must await the
//! returned future from a background task, never directly in the tick loop.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use flate2::read::{GzDecoder, ZlibDecoder};
use flate2::write::{GzEncoder, ZlibEncoder};
use flate2::Compression;
use tokio::sync::Mutex;

use crate::error::RegionError;

const SECTOR_BYTES: usize = 4096;
const HEADER_SECTORS: usize = 2;
const HEADER_BYTES: usize = HEADER_SECTORS * SECTOR_BYTES;
const CHUNKS_PER_REGION_SIDE: i32 = 32;
const CHUNKS_PER_REGION: usize = 1024;
const MAX_SECTORS_PER_CHUNK: usize = u8::MAX as usize;

/// Largest decompressed NBT payload accepted from or written to one chunk.
/// This bounds memory use when opening hostile or damaged region files.
pub const MAX_CHUNK_NBT_BYTES: usize = 8 * 1024 * 1024;

/// Compression marker stored in the Anvil chunk record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkCompression {
    Gzip,
    Zlib,
    None,
}

impl ChunkCompression {
    const fn marker(self) -> u8 {
        match self {
            Self::Gzip => 1,
            Self::Zlib => 2,
            Self::None => 3,
        }
    }

    fn from_marker(x: i32, z: i32, marker: u8) -> Result<Self, RegionError> {
        match marker {
            1 => Ok(Self::Gzip),
            2 => Ok(Self::Zlib),
            3 => Ok(Self::None),
            _ => Err(RegionError::UnknownCompression {
                x,
                z,
                compression: marker,
            }),
        }
    }
}

/// Decompressed NBT bytes and the on-disk compression format for a chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkData {
    pub compression: ChunkCompression,
    pub nbt: Vec<u8>,
}

impl ChunkData {
    /// Build a zlib-compressed chunk, the modern Anvil default.
    #[must_use]
    pub fn zlib(nbt: Vec<u8>) -> Self {
        Self {
            compression: ChunkCompression::Zlib,
            nbt,
        }
    }
}

/// One Anvil region. Operations on the same handle are serialized so location
/// table updates cannot race. The handle itself contains no world data cache.
#[derive(Debug, Clone)]
pub struct RegionFile {
    path: Arc<PathBuf>,
    lock: Arc<Mutex<()>>,
}

impl RegionFile {
    /// Construct a handle for an explicit `.mca` path.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Arc::new(path.into()),
            lock: Arc::new(Mutex::new(())),
        }
    }

    /// Construct the canonical region filename for world chunk coordinates.
    #[must_use]
    pub fn for_region(world_dir: impl AsRef<Path>, region_x: i32, region_z: i32) -> Self {
        Self::new(
            world_dir
                .as_ref()
                .join("region")
                .join(format!("r.{region_x}.{region_z}.mca")),
        )
    }

    /// Filesystem path used by this region handle.
    #[must_use]
    pub fn path(&self) -> &Path {
        self.path.as_ref()
    }

    /// Read and decompress a chunk. `Ok(None)` means the region/file has no
    /// record for the requested chunk.
    pub async fn read_chunk(
        &self,
        chunk_x: i32,
        chunk_z: i32,
    ) -> Result<Option<ChunkData>, RegionError> {
        let _guard = self.lock.lock().await;
        let path = Arc::clone(&self.path);
        tokio::task::spawn_blocking(move || read_chunk_blocking(&path, chunk_x, chunk_z)).await?
    }

    /// Synchronously read and decompress a chunk. Callers must already be on a
    /// blocking thread (for example inside `spawn_blocking`); the tick loop
    /// must never call this directly.
    pub fn read_chunk_blocking(
        &self,
        chunk_x: i32,
        chunk_z: i32,
    ) -> Result<Option<ChunkData>, RegionError> {
        read_chunk_blocking(self.path.as_ref(), chunk_x, chunk_z)
    }

    /// Compress and write one chunk. Payload sectors are fully written before
    /// the header location entry changes, so an interrupted append leaves the
    /// prior chunk address intact.
    pub async fn write_chunk(
        &self,
        chunk_x: i32,
        chunk_z: i32,
        chunk: ChunkData,
    ) -> Result<(), RegionError> {
        let _guard = self.lock.lock().await;
        let path = Arc::clone(&self.path);
        tokio::task::spawn_blocking(move || write_chunk_blocking(&path, chunk_x, chunk_z, &chunk))
            .await?
    }
}

fn region_coord(chunk: i32) -> i32 {
    chunk.div_euclid(CHUNKS_PER_REGION_SIDE)
}

fn location_index(chunk_x: i32, chunk_z: i32) -> usize {
    let local_x = chunk_x.rem_euclid(CHUNKS_PER_REGION_SIDE) as usize;
    let local_z = chunk_z.rem_euclid(CHUNKS_PER_REGION_SIDE) as usize;
    local_x + local_z * CHUNKS_PER_REGION_SIDE as usize
}

fn ensure_in_region(path: &Path, x: i32, z: i32) -> Result<usize, RegionError> {
    let name = path
        .file_name()
        .and_then(|x| x.to_str())
        .unwrap_or_default();
    let mut parts = name.strip_suffix(".mca").unwrap_or_default().split('.');
    let (Some("r"), Some(rx), Some(rz), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Ok(location_index(x, z));
    };
    let (Ok(rx), Ok(rz)) = (rx.parse::<i32>(), rz.parse::<i32>()) else {
        return Ok(location_index(x, z));
    };
    if region_coord(x) != rx || region_coord(z) != rz {
        return Err(RegionError::ChunkOutsideRegion {
            x,
            z,
            region_x: rx,
            region_z: rz,
        });
    }
    Ok(location_index(x, z))
}

fn open_existing(path: &Path) -> Result<Option<File>, RegionError> {
    match File::open(path) {
        Ok(file) => Ok(Some(file)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn read_chunk_blocking(path: &Path, x: i32, z: i32) -> Result<Option<ChunkData>, RegionError> {
    let location_index = ensure_in_region(path, x, z)?;
    let Some(mut file) = open_existing(path)? else {
        return Ok(None);
    };
    let file_len = file.metadata()?.len();
    if file_len < HEADER_BYTES as u64 {
        return Err(RegionError::InvalidLocation {
            x,
            z,
            detail: "file is shorter than the 8192-byte header".into(),
        });
    }
    let location = read_location(&mut file, location_index)?;
    let (sector_offset, sector_count) = location;
    if sector_offset == 0 && sector_count == 0 {
        return Ok(None);
    }
    if sector_offset < HEADER_SECTORS || sector_count == 0 {
        return Err(RegionError::InvalidLocation {
            x,
            z,
            detail: "invalid sector offset or count".into(),
        });
    }
    let offset_bytes =
        sector_offset
            .checked_mul(SECTOR_BYTES)
            .ok_or_else(|| RegionError::InvalidLocation {
                x,
                z,
                detail: "sector offset overflow".into(),
            })?;
    let allocation_bytes =
        sector_count
            .checked_mul(SECTOR_BYTES)
            .ok_or_else(|| RegionError::InvalidLocation {
                x,
                z,
                detail: "sector count overflow".into(),
            })?;
    let allocation_end =
        offset_bytes
            .checked_add(allocation_bytes)
            .ok_or_else(|| RegionError::InvalidLocation {
                x,
                z,
                detail: "sector range overflow".into(),
            })?;
    if allocation_end as u64 > file_len {
        return Err(RegionError::InvalidLocation {
            x,
            z,
            detail: "sector range exceeds file size".into(),
        });
    }
    file.seek(SeekFrom::Start(offset_bytes as u64))?;
    let length = read_u32(&mut file)?;
    let maximum_length = allocation_bytes.saturating_sub(4);
    if length == 0 || length as usize > maximum_length {
        return Err(RegionError::InvalidChunkLength { x, z, length });
    }
    let mut record = vec![0u8; length as usize];
    file.read_exact(&mut record)?;
    let Some((&marker, inline_compressed)) = record.split_first() else {
        return Err(RegionError::InvalidChunkLength { x, z, length });
    };
    let external = marker & 0x80 != 0;
    let compression = ChunkCompression::from_marker(x, z, marker & 0x7f)?;
    let external_compressed;
    let compressed = if external {
        if length != 1 {
            return Err(RegionError::InvalidChunkLength { x, z, length });
        }
        external_compressed = std::fs::read(external_chunk_path(path, x, z))?;
        external_compressed.as_slice()
    } else {
        inline_compressed
    };
    let nbt = decompress_limited(x, z, compression, compressed)?;
    Ok(Some(ChunkData { compression, nbt }))
}

fn write_chunk_blocking(path: &Path, x: i32, z: i32, chunk: &ChunkData) -> Result<(), RegionError> {
    let location_index = ensure_in_region(path, x, z)?;
    if chunk.nbt.len() > MAX_CHUNK_NBT_BYTES {
        return Err(RegionError::ChunkTooLarge {
            x,
            z,
            limit: MAX_CHUNK_NBT_BYTES,
        });
    }
    let payload = compress(chunk.compression, &chunk.nbt)?;
    let inline_record_len =
        payload
            .len()
            .checked_add(1)
            .ok_or_else(|| RegionError::ChunkTooLarge {
                x,
                z,
                limit: MAX_CHUNK_NBT_BYTES,
            })?;
    let inline_total_len =
        inline_record_len
            .checked_add(4)
            .ok_or_else(|| RegionError::ChunkTooLarge {
                x,
                z,
                limit: MAX_CHUNK_NBT_BYTES,
            })?;
    let inline_sectors = inline_total_len.div_ceil(SECTOR_BYTES);
    let external = inline_sectors > MAX_SECTORS_PER_CHUNK;
    let record_len = if external { 1 } else { inline_record_len };
    let total_len = record_len + 4;
    let sectors = total_len.div_ceil(SECTOR_BYTES);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    initialize_header(&mut file)?;
    let file_len = file.metadata()?.len();
    let aligned_len = align_to_sector(file_len)?;
    if aligned_len > file_len {
        file.set_len(aligned_len)?;
    }
    if external {
        write_external_chunk(path, x, z, &payload)?;
    }
    let sector_offset = allocate_sectors(&mut file, x, z, sectors, aligned_len)?;
    let write_offset = u64::try_from(sector_offset)
        .ok()
        .and_then(|offset| offset.checked_mul(SECTOR_BYTES as u64))
        .ok_or_else(|| RegionError::InvalidLocation {
            x,
            z,
            detail: "sector offset overflow".into(),
        })?;
    file.seek(SeekFrom::Start(write_offset))?;
    file.write_all(&(record_len as u32).to_be_bytes())?;
    let marker = chunk.compression.marker() | u8::from(external) << 7;
    file.write_all(&[marker])?;
    if !external {
        file.write_all(&payload)?;
    }
    let padding = sectors * SECTOR_BYTES - total_len;
    if padding > 0 {
        write_zeroes(&mut file, padding)?;
    }
    file.sync_data()?;
    write_location(&mut file, location_index, sector_offset, sectors)?;
    file.sync_data()?;
    if !external {
        remove_external_chunk_if_present(path, x, z)?;
    }
    Ok(())
}

fn external_chunk_path(region_path: &Path, x: i32, z: i32) -> PathBuf {
    region_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("c.{x}.{z}.mcc"))
}

fn write_external_chunk(
    region_path: &Path,
    x: i32,
    z: i32,
    bytes: &[u8],
) -> Result<(), RegionError> {
    let path = external_chunk_path(region_path, x, z);
    let temporary = path.with_extension("mcc.tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

fn remove_external_chunk_if_present(region_path: &Path, x: i32, z: i32) -> Result<(), RegionError> {
    match std::fs::remove_file(external_chunk_path(region_path, x, z)) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

/// Find a free contiguous sector run from the current location table. Existing
/// chunks, including the one being replaced, remain reserved until its new
/// payload is synced and its header entry has changed.
fn allocate_sectors(
    file: &mut File,
    x: i32,
    z: i32,
    needed: usize,
    aligned_len: u64,
) -> Result<usize, RegionError> {
    let file_sectors = usize::try_from(aligned_len / SECTOR_BYTES as u64).map_err(|_| {
        RegionError::InvalidLocation {
            x,
            z,
            detail: "file is too large for Anvil sector offsets".into(),
        }
    })?;
    if file_sectors > 0x01_00_00_00 {
        return Err(RegionError::InvalidLocation {
            x,
            z,
            detail: "file exceeds 24-bit Anvil sector offset limit".into(),
        });
    }
    let mut used = vec![false; file_sectors.max(HEADER_SECTORS)];
    for slot in used.iter_mut().take(HEADER_SECTORS) {
        *slot = true;
    }
    for index in 0..CHUNKS_PER_REGION {
        let (offset, count) = read_location(file, index)?;
        if offset == 0 && count == 0 {
            continue;
        }
        let end = offset
            .checked_add(count)
            .ok_or_else(|| RegionError::InvalidLocation {
                x,
                z,
                detail: format!("location entry {index} overflows"),
            })?;
        if offset < HEADER_SECTORS || count == 0 || end > used.len() {
            return Err(RegionError::InvalidLocation {
                x,
                z,
                detail: format!("location entry {index} points outside the region file"),
            });
        }
        for sector in used.get_mut(offset..end).unwrap_or_default() {
            *sector = true;
        }
    }
    if let Some(offset) = first_free_run(&used, needed) {
        return Ok(offset);
    }
    let offset = used.len();
    let end = offset
        .checked_add(needed)
        .ok_or_else(|| RegionError::InvalidLocation {
            x,
            z,
            detail: "new sector allocation overflows".into(),
        })?;
    if end > 0x01_00_00_00 {
        return Err(RegionError::InvalidLocation {
            x,
            z,
            detail: "new chunk would exceed the 24-bit Anvil sector offset limit".into(),
        });
    }
    Ok(offset)
}

fn first_free_run(used: &[bool], needed: usize) -> Option<usize> {
    let mut run_start = HEADER_SECTORS;
    let mut run_len = 0usize;
    for (index, occupied) in used.iter().copied().enumerate().skip(HEADER_SECTORS) {
        if occupied {
            run_start = index.saturating_add(1);
            run_len = 0;
        } else {
            run_len = run_len.saturating_add(1);
            if run_len >= needed {
                return Some(run_start);
            }
        }
    }
    None
}

fn initialize_header(file: &mut File) -> Result<(), RegionError> {
    let len = file.metadata()?.len();
    if len == 0 {
        file.write_all(&vec![0u8; HEADER_BYTES])?;
        return Ok(());
    }
    if len < HEADER_BYTES as u64 {
        return Err(RegionError::InvalidLocation {
            x: 0,
            z: 0,
            detail: "existing region is shorter than the 8192-byte header".into(),
        });
    }
    Ok(())
}

fn read_location(file: &mut File, index: usize) -> Result<(usize, usize), RegionError> {
    debug_assert!(index < CHUNKS_PER_REGION);
    file.seek(SeekFrom::Start((index * 4) as u64))?;
    let entry = read_u32(file)?;
    Ok(((entry >> 8) as usize, (entry & 0xff) as usize))
}

fn write_location(
    file: &mut File,
    index: usize,
    sector_offset: usize,
    sectors: usize,
) -> Result<(), RegionError> {
    debug_assert!(index < CHUNKS_PER_REGION);
    let entry = ((sector_offset as u32) << 8) | sectors as u32;
    file.seek(SeekFrom::Start((index * 4) as u64))?;
    file.write_all(&entry.to_be_bytes())?;
    Ok(())
}

fn read_u32(file: &mut File) -> Result<u32, RegionError> {
    let mut bytes = [0u8; 4];
    file.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

fn align_to_sector(len: u64) -> Result<u64, RegionError> {
    let sector = SECTOR_BYTES as u64;
    let remainder = len % sector;
    if remainder == 0 {
        Ok(len)
    } else {
        len.checked_add(sector - remainder)
            .ok_or_else(|| RegionError::InvalidLocation {
                x: 0,
                z: 0,
                detail: "file size overflow".into(),
            })
    }
}

fn write_zeroes(file: &mut File, mut len: usize) -> Result<(), RegionError> {
    let zeroes = [0u8; SECTOR_BYTES];
    while len > 0 {
        let take = len.min(zeroes.len());
        let bytes = zeroes.get(..take).unwrap_or_default();
        file.write_all(bytes)?;
        len -= take;
    }
    Ok(())
}

fn compress(compression: ChunkCompression, nbt: &[u8]) -> Result<Vec<u8>, RegionError> {
    match compression {
        ChunkCompression::None => Ok(nbt.to_vec()),
        ChunkCompression::Gzip => {
            let mut writer = GzEncoder::new(Vec::new(), Compression::default());
            writer.write_all(nbt)?;
            Ok(writer.finish()?)
        }
        ChunkCompression::Zlib => {
            let mut writer = ZlibEncoder::new(Vec::new(), Compression::default());
            writer.write_all(nbt)?;
            Ok(writer.finish()?)
        }
    }
}

fn decompress_limited(
    x: i32,
    z: i32,
    compression: ChunkCompression,
    bytes: &[u8],
) -> Result<Vec<u8>, RegionError> {
    let mut output = Vec::with_capacity(bytes.len().min(MAX_CHUNK_NBT_BYTES));
    match compression {
        ChunkCompression::None => output.extend_from_slice(bytes),
        ChunkCompression::Gzip => {
            GzDecoder::new(bytes)
                .take((MAX_CHUNK_NBT_BYTES + 1) as u64)
                .read_to_end(&mut output)
                .map_err(|err| RegionError::Decompression {
                    x,
                    z,
                    detail: err.to_string(),
                })?;
        }
        ChunkCompression::Zlib => {
            ZlibDecoder::new(bytes)
                .take((MAX_CHUNK_NBT_BYTES + 1) as u64)
                .read_to_end(&mut output)
                .map_err(|err| RegionError::Decompression {
                    x,
                    z,
                    detail: err.to_string(),
                })?;
        }
    };
    if output.len() > MAX_CHUNK_NBT_BYTES {
        return Err(RegionError::ChunkTooLarge {
            x,
            z,
            limit: MAX_CHUNK_NBT_BYTES,
        });
    }
    Ok(output)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path() -> PathBuf {
        static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sequence = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!(
                "hybridmc-region-{}-{unique}-{sequence}",
                std::process::id()
            ))
            .join("region")
            .join("r.0.0.mca")
    }

    #[tokio::test]
    async fn writes_and_reads_each_supported_compression() {
        let path = temp_path();
        let region = RegionFile::new(&path);
        for (index, compression) in [
            ChunkCompression::None,
            ChunkCompression::Gzip,
            ChunkCompression::Zlib,
        ]
        .into_iter()
        .enumerate()
        {
            let nbt = format!("chunk-{index}-").repeat(1000).into_bytes();
            region
                .write_chunk(
                    index as i32,
                    0,
                    ChunkData {
                        compression,
                        nbt: nbt.clone(),
                    },
                )
                .await
                .unwrap();
            assert_eq!(
                region.read_chunk(index as i32, 0).await.unwrap(),
                Some(ChunkData { compression, nbt })
            );
        }
        std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn missing_chunk_and_invalid_region_coordinate_are_safe() {
        let path = temp_path();
        let region = RegionFile::new(&path);
        assert_eq!(region.read_chunk(0, 0).await.unwrap(), None);
        let named = RegionFile::for_region(path.parent().unwrap().parent().unwrap(), 0, 0);
        let err = named.read_chunk(32, 0).await.unwrap_err();
        assert!(matches!(err, RegionError::ChunkOutsideRegion { .. }));
    }

    #[tokio::test]
    async fn overwrite_keeps_latest_chunk_and_reuses_free_sectors() {
        let path = temp_path();
        let region = RegionFile::new(&path);
        region
            .write_chunk(0, 0, ChunkData::zlib(b"first".to_vec()))
            .await
            .unwrap();
        let first_len = std::fs::metadata(&path).unwrap().len();
        region
            .write_chunk(0, 0, ChunkData::zlib(b"second".to_vec()))
            .await
            .unwrap();
        assert_eq!(
            region.read_chunk(0, 0).await.unwrap().unwrap().nbt,
            b"second"
        );
        assert!(std::fs::metadata(&path).unwrap().len() > first_len);
        // The original sector becomes free after the header switches. A later
        // chunk can reuse it instead of growing the region again.
        region
            .write_chunk(1, 0, ChunkData::zlib(b"third".to_vec()))
            .await
            .unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().len(),
            first_len + SECTOR_BYTES as u64
        );
        std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn rejects_oversized_uncompressed_chunk() {
        let path = temp_path();
        let region = RegionFile::new(path);
        let err = region
            .write_chunk(0, 0, ChunkData::zlib(vec![0; MAX_CHUNK_NBT_BYTES + 1]))
            .await
            .unwrap_err();
        assert!(matches!(err, RegionError::ChunkTooLarge { .. }));
    }

    #[tokio::test]
    async fn writes_and_reads_external_chunk_streams() {
        let path = temp_path();
        let region = RegionFile::new(&path);
        let nbt: Vec<u8> = (0..(MAX_SECTORS_PER_CHUNK * SECTOR_BYTES))
            .map(|index| (index as u8).wrapping_mul(31))
            .collect();
        region
            .write_chunk(
                0,
                0,
                ChunkData {
                    compression: ChunkCompression::None,
                    nbt: nbt.clone(),
                },
            )
            .await
            .unwrap();
        assert!(external_chunk_path(&path, 0, 0).is_file());
        assert_eq!(region.read_chunk(0, 0).await.unwrap().unwrap().nbt, nbt);
        std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
    }
}
