//! A video the patient picks: is it one this app can play, and what must go before it is stored.
//!
//! Two steps, neither of which decodes a frame:
//!
//! 1. [`analyse`] walks the file once, in order, and decides. It reads the top-level boxes, buffers
//!    the one `moov` (at most [`MAX_MOOV`]) and checks it: an allowed `ftyp` brand, exactly one H.264
//!    video track and at most one AAC audio track, every track's data inside this very file (no
//!    reference to an outside one), the picture no larger than [`MAX_SIDE`], and a file that is not
//!    fragmented. It also makes a [`Plan`]: the edits that remove the places and devices the file
//!    names (the `udta` and `meta` boxes, `uuid` and unknown boxes, and every track that is not the
//!    picture or the sound, such as a phone's location track) and zero the bytes those tracks keep in
//!    `mdat`.
//! 2. [`Cleaner`] reads the file again and applies the plan as it goes. Every edit keeps the length
//!    and the position of every byte (a box is renamed `free` and its content zeroed; nothing moves),
//!    so the offsets inside `moov` stay right and nothing is buffered beyond one read.
//!
//! The brand allowlist, the track checks and the clean-up are why this does not need the rule that
//! only a camera video is a video: HEIC (brand `heic`) and M4A (no picture) fail the checks.
//!
//! Version 1 plays H.264 with AAC in an MP4 or QuickTime file. HEVC and the rest are refused with a
//! reason of their own.
use std::io::{self, Read};

/// The most a video may take on a computer.
pub const MAX_VIDEO_BYTES_DESKTOP: u64 = 2 * 1024 * 1024 * 1024;
/// The most a video may take on a phone.
pub const MAX_VIDEO_BYTES_MOBILE: u64 = 1024 * 1024 * 1024;
/// The most a video may take on this device: 2 GiB on a computer, 1 GiB on a phone.
pub const fn max_video_bytes() -> u64 {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        MAX_VIDEO_BYTES_MOBILE
    } else {
        MAX_VIDEO_BYTES_DESKTOP
    }
}

/// The most a `ftyp` may take. Real ones take 20 to 40 bytes.
const MAX_FTYP: usize = 4 * 1024;
/// The most a `moov` may take. Its sample tables grow with the length of the video: an hour of phone
/// video takes about 10 MiB.
const MAX_MOOV: usize = 32 * 1024 * 1024;
/// How many boxes are looked at inside `moov`.
const MAX_BOXES: usize = 200_000;
/// The most tracks a file may have.
const MAX_TRACKS: usize = 16;
/// The most a file's removed boxes and removed tracks' samples may add up to.
const MAX_ZEROED: u64 = 16 * 1024 * 1024;
/// The most chunks and samples of one removed track that are followed.
const MAX_CHUNKS: usize = 200_000;
const MAX_SAMPLES: u64 = 2_000_000;
/// The most boxes the file's top level may have. A real file has a handful.
const MAX_TOP_BOXES: usize = 4_096;
/// The most edits (zeroed ranges and renamed boxes) a plan may hold.
const MAX_EDITS: usize = 200_000;
/// The largest picture, on either side.
pub const MAX_SIDE: u32 = 7680;

/// Why a video is refused. Each has its own plain words for the patient.
#[derive(Debug, PartialEq, Eq, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Refusal {
    /// Not an MP4 or QuickTime video at all (including HEIC photos and voice memos).
    NotVideo,
    /// The video uses H.265 (HEVC), which many computers cannot play.
    Hevc,
    /// The video uses another picture format.
    VideoCodec,
    /// The sound uses another format.
    AudioCodec,
    /// No picture: a voice memo or an audio file.
    NoVideo,
    /// More than one picture or sound, or too many tracks.
    TooManyTracks,
    /// Part of the video lives outside the file.
    External,
    /// A fragmented file (a recording that was never finished into one file).
    Fragmented,
    /// The picture is larger than `MAX_SIDE`.
    TooBig,
    /// Over the size limit.
    TooLarge,
    /// Cut short, or its boxes do not add up.
    Damaged,
}

/// `ftyp` brands of videos we take, as MP4 or QuickTime.
const BRANDS: &[&[u8; 4]] = &[
    b"isom", b"iso2", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"avc1", b"M4V ", b"qt  ",
];
/// Brands of other things that share the container: still pictures and audio.
const NOT_VIDEO_BRANDS: &[&[u8; 4]] = &[
    b"heic", b"heix", b"hevc", b"mif1", b"msf1", b"avif", b"avis", b"M4A ", b"M4B ", b"M4P ",
];

/// What the cleaning must do, as edits that keep every byte where it is.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Ranges (start, length) to set to zero, sorted and merged.
    zero: Vec<(u64, u64)>,
    /// Four-byte box types to write (position, type), sorted.
    types: Vec<(u64, [u8; 4])>,
    /// The ranges of removed tracks' samples (start, length), a subset of `zero`: each must lie
    /// inside one `mdat`.
    removed: Vec<(u64, u64)>,
    /// The ranges the kept tracks' samples take (start, length): no edit may touch them.
    kept: Vec<(u64, u64)>,
    /// A kept track's sample tables could not be read, so what it keeps is not known.
    kept_unknown: bool,
    /// Where each `mdat`'s payload is (start, end).
    mdat: Vec<(u64, u64)>,
    /// How many edits were added.
    edits: usize,
    /// The file has a sound track.
    pub has_audio: bool,
    /// The picture's size.
    pub width: u32,
    pub height: u32,
    /// How many bytes the file has.
    pub length: u64,
}

impl Plan {
    /// Whether anything has to change: a clean file passes through untouched.
    #[cfg(test)]
    pub fn is_clean(&self) -> bool {
        self.zero.is_empty() && self.types.is_empty()
    }

    /// Counts one edit, and refuses a plan that holds too many.
    fn edit(&mut self) -> Result<(), Refusal> {
        self.edits += 1;
        if self.edits > MAX_EDITS {
            return Err(Refusal::Damaged);
        }
        Ok(())
    }

    /// Rename a box `free` and zero what is inside it: `start` is where the box begins, `size` its
    /// whole length and `header` the length of its header (8 or 16).
    fn free_box(&mut self, start: u64, size: u64, header: u64) -> Result<(), Refusal> {
        self.edit()?;
        self.types.push((start + 4, *b"free"));
        if size > header {
            self.edit()?;
            self.zero.push((start + header, size - header));
        }
        Ok(())
    }

    /// Sorts, merges, bounds and checks the edits against the file: what a removed track's samples
    /// say must be inside the media data, and nothing a kept track keeps may be zeroed.
    fn finish(&mut self) -> Result<(), Refusal> {
        // Removed tracks' samples must sit inside one `mdat` (not the file's own structure, and not
        // past its end).
        self.mdat.sort_unstable();
        for &(start, length) in &self.removed {
            let end = start.checked_add(length).ok_or(Refusal::Damaged)?;
            let index = self.mdat.partition_point(|mdat| mdat.0 <= start);
            let inside = index > 0 && end <= self.mdat[index - 1].1;
            if !inside {
                return Err(Refusal::Damaged);
            }
        }
        // What a kept track keeps is not known: then nothing of a removed track can be told apart
        // from it.
        if self.kept_unknown && !self.removed.is_empty() {
            return Err(Refusal::Damaged);
        }
        self.types.sort_unstable();
        self.types.dedup();
        self.zero.sort_unstable();
        let mut merged: Vec<(u64, u64)> = Vec::with_capacity(self.zero.len());
        for &(start, length) in &self.zero {
            let end = start.checked_add(length).ok_or(Refusal::Damaged)?;
            if let Some(last) = merged.last_mut() {
                let last_end = last.0 + last.1;
                if start <= last_end {
                    last.1 = last_end.max(end) - last.0;
                    continue;
                }
            }
            merged.push((start, length));
        }
        let total: u64 = merged.iter().map(|range| range.1).sum();
        if total > MAX_ZEROED {
            return Err(Refusal::Damaged);
        }
        // No edit may touch a byte a kept track keeps.
        self.kept.sort_unstable();
        let mut kept: Vec<(u64, u64)> = Vec::with_capacity(self.kept.len());
        for &(start, length) in &self.kept {
            let end = start.checked_add(length).ok_or(Refusal::Damaged)?;
            if let Some(last) = kept.last_mut() {
                if start <= last.1 {
                    last.1 = last.1.max(end);
                    continue;
                }
            }
            kept.push((start, end));
        }
        for &(start, length) in &merged {
            let end = start + length;
            let index = kept.partition_point(|range| range.0 < end);
            if index > 0 && kept[index - 1].1 > start {
                return Err(Refusal::Damaged);
            }
        }
        self.zero = merged;
        Ok(())
    }
}

/// One box header read from a slice: the size (the whole box), the type and the header's length.
struct Header {
    size: u64,
    kind: [u8; 4],
    header: u64,
}

/// The header at `at` in `buf`, or `None` when it does not fit or says something impossible. A size
/// of 0 means "to the end of `buf`".
fn header_in(buf: &[u8], at: usize) -> Option<Header> {
    let rest = buf.get(at..)?;
    if rest.len() < 8 {
        return None;
    }
    let size32 = u32::from_be_bytes(rest[..4].try_into().ok()?);
    let kind: [u8; 4] = rest[4..8].try_into().ok()?;
    let (size, header) = match size32 {
        0 => (rest.len() as u64, 8),
        1 => {
            let long = u64::from_be_bytes(rest.get(8..16)?.try_into().ok()?);
            (long, 16)
        }
        n => (u64::from(n), 8),
    };
    if size < header || size > rest.len() as u64 {
        return None;
    }
    Some(Header { size, kind, header })
}

/// The children of the box at `parent` (its payload is `buf[start..end]`): (offset, header).
fn children(
    buf: &[u8],
    start: usize,
    end: usize,
    budget: &mut Budget,
) -> Result<Vec<(usize, Header)>, Refusal> {
    let mut found = Vec::new();
    let mut at = start;
    while at < end {
        // Each box is paid for as it is found, so a hostile `moov` of 8-byte boxes is refused
        // before a list of millions is built.
        budget.spend()?;
        let header = header_in(&buf[..end], at).ok_or(Refusal::Damaged)?;
        let next = at + header.size as usize;
        found.push((at, header));
        at = next;
    }
    Ok(found)
}

/// A budget of boxes looked at, so a hostile `moov` cannot take unbounded time.
struct Budget(usize);
impl Budget {
    fn spend(&mut self) -> Result<(), Refusal> {
        self.0 = self.0.checked_sub(1).ok_or(Refusal::Damaged)?;
        Ok(())
    }
}

#[derive(Default)]
struct Found {
    video: usize,
    audio: usize,
    tracks: usize,
}

/// Reads exactly `buf.len()` bytes; `Ok(false)` if the reader was already at its end, an error if it
/// ended part of the way.
fn read_all_or_end(reader: &mut impl Read, buf: &mut [u8]) -> Result<bool, Refusal> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => {
                return if filled == 0 {
                    Ok(false)
                } else {
                    Err(Refusal::Damaged)
                }
            }
            Ok(n) => filled += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Refusal::Damaged),
        }
    }
    Ok(true)
}

/// Reads and discards `count` bytes; the reader must have them.
fn skip(reader: &mut impl Read, mut count: u64) -> Result<(), Refusal> {
    let mut scratch = [0_u8; 64 * 1024];
    while count > 0 {
        let take = count.min(scratch.len() as u64) as usize;
        match reader.read(&mut scratch[..take]) {
            Ok(0) => return Err(Refusal::Damaged),
            Ok(n) => count -= n as u64,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Refusal::Damaged),
        }
    }
    Ok(())
}

/// Reads to the end, counting; used for a last box that says it runs to the end of the file.
fn skip_to_end(reader: &mut impl Read) -> Result<u64, Refusal> {
    let mut scratch = [0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        match reader.read(&mut scratch) {
            Ok(0) => return Ok(total),
            Ok(n) => total += n as u64,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Refusal::Damaged),
        }
    }
}

/// Walks the whole file once and decides. `max_bytes` is the size limit. Nothing is decoded, and
/// nothing is kept but the one `moov`.
pub fn analyse(reader: impl Read, max_bytes: u64) -> Result<Plan, Refusal> {
    // A source that never ends is cut off one byte past the limit, which then refuses it.
    let mut reader = reader.take(max_bytes.saturating_add(1));
    let mut plan = Plan::default();
    let mut pos = 0_u64;
    let mut top_boxes = 0_usize;
    let (mut seen_ftyp, mut seen_moov, mut seen_mdat) = (false, false, false);
    loop {
        let mut head = [0_u8; 8];
        if !read_all_or_end(&mut reader, &mut head)? {
            break;
        }
        top_boxes += 1;
        if top_boxes > MAX_TOP_BOXES {
            return Err(Refusal::Damaged);
        }
        let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let kind = [head[4], head[5], head[6], head[7]];
        let (mut size, header) = match size32 {
            0 => (0, 8_u64),
            1 => {
                let mut long = [0_u8; 8];
                if !read_all_or_end(&mut reader, &mut long)? {
                    return Err(Refusal::Damaged);
                }
                (u64::from_be_bytes(long), 16)
            }
            n => (u64::from(n), 8),
        };
        if pos == 0 && &kind != b"ftyp" {
            return Err(Refusal::NotVideo);
        }
        if size == 0 {
            // To the end of the file: only the media data may do that.
            if &kind != b"mdat" {
                return Err(Refusal::Damaged);
            }
            size = header + skip_to_end(&mut reader)?;
            seen_mdat = true;
            let end = pos.checked_add(size).ok_or(Refusal::TooLarge)?;
            if end > max_bytes {
                return Err(Refusal::TooLarge);
            }
            plan.mdat.push((pos + header, end));
            pos = end;
            break;
        }
        if size < header {
            return Err(Refusal::Damaged);
        }
        // The limit is checked before the box is read, so that nothing is read for a box that does
        // not fit.
        if pos.checked_add(size).ok_or(Refusal::TooLarge)? > max_bytes {
            return Err(Refusal::TooLarge);
        }
        let payload = size - header;
        match &kind {
            b"ftyp" => {
                if pos != 0 || seen_ftyp || payload < 8 || payload > MAX_FTYP as u64 {
                    return Err(Refusal::NotVideo);
                }
                let mut body = vec![0_u8; payload as usize];
                if !read_all_or_end(&mut reader, &mut body)? {
                    return Err(Refusal::Damaged);
                }
                check_brand(&body)?;
                seen_ftyp = true;
            }
            b"moov" => {
                if seen_moov {
                    return Err(Refusal::Damaged);
                }
                if payload > MAX_MOOV as u64 {
                    return Err(Refusal::TooLarge);
                }
                let mut body = vec![0_u8; payload as usize];
                if payload > 0 && !read_all_or_end(&mut reader, &mut body)? {
                    return Err(Refusal::Damaged);
                }
                inspect_moov(&body, pos + header, &mut plan)?;
                seen_moov = true;
            }
            b"mdat" => {
                skip(&mut reader, payload)?;
                seen_mdat = true;
                plan.mdat.push((pos + header, pos + size));
            }
            b"free" | b"skip" | b"wide" => skip(&mut reader, payload)?,
            // A fragmented file's boxes: not an ordinary video.
            b"moof" | b"mfra" | b"sidx" | b"styp" => return Err(Refusal::Fragmented),
            // Anything else at the top (a `meta`, a `uuid` with a place or an XMP packet, a `PICT`):
            // renamed `free` and zeroed.
            _ => {
                if payload > MAX_ZEROED {
                    return Err(Refusal::Damaged);
                }
                skip(&mut reader, payload)?;
                plan.free_box(pos, size, header)?;
            }
        }
        pos = pos.checked_add(size).ok_or(Refusal::TooLarge)?;
        if pos > max_bytes {
            return Err(Refusal::TooLarge);
        }
    }
    if !seen_ftyp || !seen_moov || !seen_mdat {
        return Err(if seen_ftyp {
            Refusal::Damaged
        } else {
            Refusal::NotVideo
        });
    }
    plan.length = pos;
    // A removed track's samples must be inside the media data and clear of what is kept.
    plan.finish()?;
    Ok(plan)
}

fn check_brand(body: &[u8]) -> Result<(), Refusal> {
    let major: [u8; 4] = body[..4].try_into().map_err(|_| Refusal::NotVideo)?;
    // Compatible brands follow the major brand and the minor version, four bytes each.
    let (compatible, _) = body[8..].as_chunks::<4>();
    if NOT_VIDEO_BRANDS.iter().any(|brand| **brand == major) {
        return Err(Refusal::NotVideo);
    }
    let mut brands = std::iter::once(major).chain(compatible.iter().copied());
    // Every brand the file names for itself must be one that is not a still picture or audio-only,
    // and the major one must be a video brand.
    if brands.any(|brand| NOT_VIDEO_BRANDS.iter().any(|not| **not == brand)) {
        return Err(Refusal::NotVideo);
    }
    if !BRANDS.iter().any(|brand| **brand == major) {
        return Err(Refusal::NotVideo);
    }
    Ok(())
}

/// Checks the `moov` and adds what must go. `base` is where its payload starts in the file.
fn inspect_moov(moov: &[u8], base: u64, plan: &mut Plan) -> Result<(), Refusal> {
    let mut budget = Budget(MAX_BOXES);
    let mut found = Found::default();
    for (at, child) in children(moov, 0, moov.len(), &mut budget)? {
        let start = base + at as u64;
        match &child.kind {
            b"trak" => {
                found.tracks += 1;
                if found.tracks > MAX_TRACKS {
                    return Err(Refusal::TooManyTracks);
                }
                inspect_trak(moov, at, &child, base, plan, &mut found, &mut budget)?;
            }
            // Where, with what and when: the places and devices the file names.
            b"udta" | b"meta" | b"uuid" => plan.free_box(start, child.size, child.header)?,
            // A fragmented movie, or one we cannot read without unpacking it.
            b"mvex" => return Err(Refusal::Fragmented),
            b"cmov" | b"rmra" => return Err(Refusal::External),
            _ => {}
        }
    }
    if found.video == 0 {
        return Err(Refusal::NoVideo);
    }
    if found.video > 1 || found.audio > 1 {
        return Err(Refusal::TooManyTracks);
    }
    plan.has_audio = found.audio == 1;
    Ok(())
}

fn payload_of(buf: &[u8], at: usize, header: &Header) -> Option<(usize, usize)> {
    let start = at + header.header as usize;
    let end = at + header.size as usize;
    (start <= end && end <= buf.len()).then_some((start, end))
}

fn first<'a>(found: &'a [(usize, Header)], kind: &[u8; 4]) -> Option<&'a (usize, Header)> {
    found.iter().find(|(_, header)| &header.kind == kind)
}

#[allow(clippy::too_many_arguments)]
fn inspect_trak(
    moov: &[u8],
    at: usize,
    trak: &Header,
    base: u64,
    plan: &mut Plan,
    found: &mut Found,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    let (start, end) = payload_of(moov, at, trak).ok_or(Refusal::Damaged)?;
    let parts = children(moov, start, end, budget)?;
    // What the track is, from its handler.
    let mdia = first(&parts, b"mdia").ok_or(Refusal::Damaged)?;
    let (mdia_start, mdia_end) = payload_of(moov, mdia.0, &mdia.1).ok_or(Refusal::Damaged)?;
    let media = children(moov, mdia_start, mdia_end, budget)?;
    let hdlr = first(&media, b"hdlr").ok_or(Refusal::Damaged)?;
    let (h_start, h_end) = payload_of(moov, hdlr.0, &hdlr.1).ok_or(Refusal::Damaged)?;
    // version and flags, the old component type, then the handler type.
    let handler: [u8; 4] = moov
        .get(h_start + 8..h_start + 12)
        .filter(|_| h_start + 12 <= h_end)
        .and_then(|slice| slice.try_into().ok())
        .ok_or(Refusal::Damaged)?;
    let checked = match &handler {
        b"vide" => {
            found.video += 1;
            check_picture_track(moov, &parts, &media, plan, budget)
        }
        b"soun" => {
            found.audio += 1;
            check_sound_track(moov, &media, plan, budget)
        }
        // Anything else (a phone's location or motion track, a timecode, subtitles): removed, with the
        // bytes it keeps in `mdat`.
        _ => {
            plan.free_box(base + at as u64, trak.size, trak.header)?;
            zero_samples(moov, &media, plan, budget)
        }
    };
    checked?;
    // A kept track's own `udta`, `meta` and `uuid` go too, as the movie's do (a removed track is
    // gone whole).
    if matches!(&handler, b"vide" | b"soun") {
        for (child_at, child) in &parts {
            if matches!(&child.kind, b"udta" | b"meta" | b"uuid") {
                plan.free_box(base + *child_at as u64, child.size, child.header)?;
            }
        }
    }
    Ok(())
}

/// The boxes found inside one parent: where each starts, and its header.
type Boxes = Vec<(usize, Header)>;

fn minf_children(
    moov: &[u8],
    media: &[(usize, Header)],
    budget: &mut Budget,
) -> Result<(Boxes, Boxes), Refusal> {
    let minf = first(media, b"minf").ok_or(Refusal::Damaged)?;
    let (m_start, m_end) = payload_of(moov, minf.0, &minf.1).ok_or(Refusal::Damaged)?;
    let parts = children(moov, m_start, m_end, budget)?;
    let stbl = first(&parts, b"stbl").ok_or(Refusal::Damaged)?;
    let (s_start, s_end) = payload_of(moov, stbl.0, &stbl.1).ok_or(Refusal::Damaged)?;
    let table = children(moov, s_start, s_end, budget)?;
    Ok((parts, table))
}

/// The first sample description's type, and that it is the only one.
fn sample_entry(moov: &[u8], table: &[(usize, Header)]) -> Result<[u8; 4], Refusal> {
    let stsd = first(table, b"stsd").ok_or(Refusal::Damaged)?;
    let (start, end) = payload_of(moov, stsd.0, &stsd.1).ok_or(Refusal::Damaged)?;
    // version and flags, the entry count, then the first entry: its size and its type.
    let body = moov.get(start..end).ok_or(Refusal::Damaged)?;
    if body.len() < 16 {
        return Err(Refusal::Damaged);
    }
    let count = u32::from_be_bytes(body[4..8].try_into().map_err(|_| Refusal::Damaged)?);
    if count != 1 {
        return Err(Refusal::TooManyTracks);
    }
    body[12..16].try_into().map_err(|_| Refusal::Damaged)
}

/// Every data reference of the track is "in this file": the flag bit of each `url ` or `urn `.
fn check_self_contained(
    moov: &[u8],
    parts: &[(usize, Header)],
    budget: &mut Budget,
) -> Result<(), Refusal> {
    let Some(dinf) = first(parts, b"dinf") else {
        return Ok(());
    };
    let (d_start, d_end) = payload_of(moov, dinf.0, &dinf.1).ok_or(Refusal::Damaged)?;
    let inside = children(moov, d_start, d_end, budget)?;
    let Some(dref) = first(&inside, b"dref") else {
        return Ok(());
    };
    let (r_start, r_end) = payload_of(moov, dref.0, &dref.1).ok_or(Refusal::Damaged)?;
    // version and flags, the entry count, then the entries.
    let entries = children(moov, r_start + 8, r_end, budget)?;
    for (entry_at, entry) in entries {
        let flags = moov
            .get(entry_at + entry.header as usize..entry_at + entry.header as usize + 4)
            .ok_or(Refusal::Damaged)?;
        if flags[3] & 1 == 0 {
            return Err(Refusal::External);
        }
    }
    Ok(())
}

fn check_picture_track(
    moov: &[u8],
    parts: &[(usize, Header)],
    media: &[(usize, Header)],
    plan: &mut Plan,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    let (minf, table) = minf_children(moov, media, budget)?;
    check_self_contained(moov, &minf, budget)?;
    match &sample_entry(moov, &table)? {
        b"avc1" | b"avc3" => {}
        b"hvc1" | b"hev1" | b"dvh1" | b"dvhe" => return Err(Refusal::Hevc),
        _ => return Err(Refusal::VideoCodec),
    }
    // The picture's size, from the track header: 16.16 fixed point.
    let tkhd = first(parts, b"tkhd").ok_or(Refusal::Damaged)?;
    let (t_start, t_end) = payload_of(moov, tkhd.0, &tkhd.1).ok_or(Refusal::Damaged)?;
    let version = *moov.get(t_start).ok_or(Refusal::Damaged)?;
    let size_at = t_start + if version == 1 { 36 } else { 24 } + 52;
    let bytes = moov.get(size_at..size_at + 8).ok_or(Refusal::Damaged)?;
    if size_at + 8 > t_end {
        return Err(Refusal::Damaged);
    }
    let width = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) >> 16;
    let height = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) >> 16;
    if width == 0 || height == 0 {
        return Err(Refusal::Damaged);
    }
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(Refusal::TooBig);
    }
    plan.width = width;
    plan.height = height;
    keep_samples(moov, &table, plan, budget)
}

/// Notes the bytes a kept track keeps, so that no edit touches them.
fn keep_samples(
    moov: &[u8],
    table: &[(usize, Header)],
    plan: &mut Plan,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    match sample_ranges(moov, table, budget)? {
        Some(ranges) => plan.kept.extend(ranges),
        None => plan.kept_unknown = true,
    }
    Ok(())
}

fn check_sound_track(
    moov: &[u8],
    media: &[(usize, Header)],
    plan: &mut Plan,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    let (minf, table) = minf_children(moov, media, budget)?;
    check_self_contained(moov, &minf, budget)?;
    match &sample_entry(moov, &table)? {
        b"mp4a" => {}
        _ => return Err(Refusal::AudioCodec),
    }
    keep_samples(moov, &table, plan, budget)
}

/// The bytes a removed track keeps in `mdat`, found from its sample tables, are zeroed too.
fn zero_samples(
    moov: &[u8],
    media: &[(usize, Header)],
    plan: &mut Plan,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    // A track with no sample table keeps nothing. An error here is swallowed on purpose, even one
    // that is the budget running out: the budget stays spent, so the next box or chunk of the file
    // that asks for it is refused, and the file as a whole still fails.
    let Ok((_, table)) = minf_children(moov, media, budget) else {
        return Ok(());
    };
    // A track that has a sample table but not one this reads (sizes in a compact `stz2`, or no
    // chunk offsets) keeps samples whose place is not known: they could not be zeroed, so the file
    // is refused rather than imported with them (#692).
    let ranges = sample_ranges(moov, &table, budget)?.ok_or(Refusal::Damaged)?;
    for (start, length) in ranges {
        plan.edit()?;
        plan.zero.push((start, length));
        plan.removed.push((start, length));
    }
    Ok(())
}

/// Where a track's samples are in the file, one range (start, length) for each chunk, from its
/// sample tables; `None` when it has no tables to read. Walks the chunks once.
fn sample_ranges(
    moov: &[u8],
    table: &[(usize, Header)],
    budget: &mut Budget,
) -> Result<Option<Vec<(u64, u64)>>, Refusal> {
    let body_of = |kind: &[u8; 4]| -> Result<Option<&[u8]>, Refusal> {
        match first(table, kind) {
            Some((at, header)) => {
                let (s, e) = payload_of(moov, *at, header).ok_or(Refusal::Damaged)?;
                Ok(moov.get(s..e))
            }
            None => Ok(None),
        }
    };
    let (Some(stsz), Some(stsc)) = (body_of(b"stsz")?, body_of(b"stsc")?) else {
        return Ok(None);
    };
    let offsets: Vec<u64> = if let Some(stco) = body_of(b"stco")? {
        read_offsets(stco, 4)?
    } else if let Some(co64) = body_of(b"co64")? {
        read_offsets(co64, 8)?
    } else {
        return Ok(None);
    };
    // Sample sizes: a fixed size, or a table.
    if stsz.len() < 12 {
        return Err(Refusal::Damaged);
    }
    let fixed = u32::from_be_bytes([stsz[4], stsz[5], stsz[6], stsz[7]]);
    let samples = u64::from(u32::from_be_bytes([stsz[8], stsz[9], stsz[10], stsz[11]]));
    if samples > MAX_SAMPLES {
        return Err(Refusal::Damaged);
    }
    let size_of = |index: u64| -> Result<u64, Refusal> {
        if fixed != 0 {
            return Ok(u64::from(fixed));
        }
        let at = 12 + index as usize * 4;
        let entry = stsz.get(at..at + 4).ok_or(Refusal::Damaged)?;
        Ok(u64::from(u32::from_be_bytes([
            entry[0], entry[1], entry[2], entry[3],
        ])))
    };
    // Samples per chunk: runs of (first chunk, samples per chunk).
    if stsc.len() < 8 {
        return Err(Refusal::Damaged);
    }
    let runs = u32::from_be_bytes([stsc[4], stsc[5], stsc[6], stsc[7]]) as usize;
    if runs > MAX_CHUNKS || stsc.len() < 8 + runs * 12 {
        return Err(Refusal::Damaged);
    }
    let run = |index: usize| -> (u64, u64) {
        let at = 8 + index * 12;
        (
            u64::from(u32::from_be_bytes([
                stsc[at],
                stsc[at + 1],
                stsc[at + 2],
                stsc[at + 3],
            ])),
            u64::from(u32::from_be_bytes([
                stsc[at + 4],
                stsc[at + 5],
                stsc[at + 6],
                stsc[at + 7],
            ])),
        )
    };
    let mut ranges = Vec::new();
    let mut next_sample = 0_u64;
    // The run that holds a chunk is the last one starting at or before it. Chunks come in order,
    // so the runs are walked once with a cursor, not searched again for every chunk.
    let mut cursor = 0_usize;
    for (chunk_index, &offset) in offsets.iter().enumerate() {
        budget.spend()?;
        let chunk_number = chunk_index as u64 + 1;
        while cursor < runs && run(cursor).0 <= chunk_number {
            cursor += 1;
        }
        let per_chunk = if cursor == 0 { 0 } else { run(cursor - 1).1 };
        let mut length = 0_u64;
        for _ in 0..per_chunk {
            if next_sample >= samples {
                break;
            }
            length += size_of(next_sample)?;
            next_sample += 1;
        }
        if length > 0 {
            offset.checked_add(length).ok_or(Refusal::Damaged)?;
            ranges.push((offset, length));
        }
    }
    Ok(Some(ranges))
}

fn read_offsets(body: &[u8], width: usize) -> Result<Vec<u64>, Refusal> {
    if body.len() < 8 {
        return Err(Refusal::Damaged);
    }
    let count = u32::from_be_bytes([body[4], body[5], body[6], body[7]]) as usize;
    if count > MAX_CHUNKS || body.len() < 8 + count * width {
        return Err(Refusal::Damaged);
    }
    Ok((0..count)
        .map(|index| {
            let at = 8 + index * width;
            if width == 4 {
                u64::from(u32::from_be_bytes([
                    body[at],
                    body[at + 1],
                    body[at + 2],
                    body[at + 3],
                ]))
            } else {
                u64::from_be_bytes([
                    body[at],
                    body[at + 1],
                    body[at + 2],
                    body[at + 3],
                    body[at + 4],
                    body[at + 5],
                    body[at + 6],
                    body[at + 7],
                ])
            }
        })
        .collect())
}

/// Reads a file again and applies the plan as the bytes pass: the same length, every other byte
/// where it was.
pub struct Cleaner<R> {
    inner: R,
    plan: Plan,
    pos: u64,
    /// The first zeroed range and box type that may still touch what is read (reads go forward).
    zero_from: usize,
    types_from: usize,
}

impl<R: Read> Cleaner<R> {
    pub fn new(inner: R, plan: Plan) -> Self {
        Self {
            inner,
            plan,
            pos: 0,
            zero_from: 0,
            types_from: 0,
        }
    }
}

impl<R: Read> Read for Cleaner<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n == 0 {
            return Ok(0);
        }
        let (from, to) = (self.pos, self.pos + n as u64);
        // Ranges and types that end before this read are done with: the reads go forward.
        while self.zero_from < self.plan.zero.len()
            && self.plan.zero[self.zero_from]
                .0
                .saturating_add(self.plan.zero[self.zero_from].1)
                <= from
        {
            self.zero_from += 1;
        }
        while self.types_from < self.plan.types.len()
            && self.plan.types[self.types_from].0 + 4 <= from
        {
            self.types_from += 1;
        }
        // Zeroed ranges first, then the box types, so a renamed box keeps its new name.
        for &(start, length) in &self.plan.zero[self.zero_from..] {
            if start >= to {
                break;
            }
            let (lo, hi) = (start.max(from), start.saturating_add(length).min(to));
            if lo < hi {
                buf[(lo - from) as usize..(hi - from) as usize].fill(0);
            }
        }
        for &(at, kind) in &self.plan.types[self.types_from..] {
            if at >= to {
                break;
            }
            for (offset, byte) in kind.iter().enumerate() {
                let place = at + offset as u64;
                if place >= from && place < to {
                    buf[(place - from) as usize] = *byte;
                }
            }
        }
        self.pos = to;
        Ok(n)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn bx(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    }

    pub(crate) fn full(kind: &[u8; 4], flags: u32, payload: &[u8]) -> Vec<u8> {
        let mut body = flags.to_be_bytes().to_vec();
        body.extend_from_slice(payload);
        bx(kind, &body)
    }

    pub(crate) fn ftyp(major: &[u8; 4]) -> Vec<u8> {
        let mut body = major.to_vec();
        body.extend_from_slice(&[0, 0, 0, 0]);
        body.extend_from_slice(b"isom");
        bx(b"ftyp", &body)
    }

    fn hdlr(kind: &[u8; 4]) -> Vec<u8> {
        let mut body = vec![0_u8; 4];
        body.extend_from_slice(kind);
        body.extend_from_slice(&[0_u8; 12]);
        full(b"hdlr", 0, &body)
    }

    fn stsd(entry: &[u8; 4]) -> Vec<u8> {
        let entry_box = bx(entry, &[0_u8; 78]);
        let mut body = 1_u32.to_be_bytes().to_vec();
        body.extend_from_slice(&entry_box);
        full(b"stsd", 0, &body)
    }

    fn dref(self_contained: bool) -> Vec<u8> {
        let flags = u32::from(self_contained);
        let entry = full(b"url ", flags, &[]);
        let mut body = 1_u32.to_be_bytes().to_vec();
        body.extend_from_slice(&entry);
        bx(b"dinf", &full(b"dref", 0, &body))
    }

    /// A sample table with one chunk of one sample, at `chunk` (offset, size).
    fn tables(chunk: (u64, u32)) -> Vec<u8> {
        let mut out = Vec::new();
        let mut stsz = 0_u32.to_be_bytes().to_vec();
        stsz.extend_from_slice(&1_u32.to_be_bytes());
        stsz.extend_from_slice(&chunk.1.to_be_bytes());
        out.extend(full(b"stsz", 0, &stsz));
        let mut stsc = 1_u32.to_be_bytes().to_vec();
        for value in [1_u32, 1, 1] {
            stsc.extend_from_slice(&value.to_be_bytes());
        }
        out.extend(full(b"stsc", 0, &stsc));
        let mut stco = 1_u32.to_be_bytes().to_vec();
        stco.extend_from_slice(&(chunk.0 as u32).to_be_bytes());
        out.extend(full(b"stco", 0, &stco));
        out
    }

    fn tkhd(width: u32, height: u32) -> Vec<u8> {
        let mut body = vec![0_u8; 72];
        body.extend_from_slice(&(width << 16).to_be_bytes());
        body.extend_from_slice(&(height << 16).to_be_bytes());
        full(b"tkhd", 0, &body)
    }

    fn trak(kind: &[u8; 4], entry: &[u8; 4], own: bool, chunk: (u64, u32)) -> Vec<u8> {
        let mut stbl = stsd(entry);
        stbl.extend(tables(chunk));
        let mut minf = dref(own);
        minf.extend(bx(b"stbl", &stbl));
        let mut mdia = hdlr(kind);
        mdia.extend(bx(b"minf", &minf));
        let mut parts = tkhd(1920, 1080);
        parts.extend(bx(b"mdia", &mdia));
        bx(b"trak", &parts)
    }

    const MARK: &[u8; 16] = b"PLACE+43.65-79.4";

    /// The file's bytes: ftyp, mdat (holding the marker, then the video's own bytes) and the moov.
    pub(crate) fn video(moov_first: bool, extra_moov: &[u8], extra_tracks: &[Vec<u8>]) -> Vec<u8> {
        video_padded(moov_first, extra_moov, extra_tracks, 0)
    }

    /// `video`, with `padding` more bytes at the end of the media data (no track points at them),
    /// for a file that spans several stored frames.
    pub(crate) fn video_padded(
        moov_first: bool,
        extra_moov: &[u8],
        extra_tracks: &[Vec<u8>],
        padding: usize,
    ) -> Vec<u8> {
        let ftyp = ftyp(b"isom");
        // mdat: the marker for the metadata track, then 64 bytes of "video".
        let mut mdat_payload = MARK.to_vec();
        mdat_payload.extend_from_slice(&[7_u8; 64]);
        // Bytes in the media data that no track points at, each one a different value.
        mdat_payload.extend((0..padding).map(|n| (n % 251) as u8));
        let mdat = bx(b"mdat", &mdat_payload);
        let build_moov = |mdat_start: u64| {
            let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
            moov.extend(trak(b"vide", b"avc1", true, (mdat_start + 8 + 16, 32)));
            moov.extend(trak(b"soun", b"mp4a", true, (mdat_start + 8 + 48, 32)));
            for track in extra_tracks {
                // The metadata track points at the marker, the first 16 bytes of the mdat.
                let _ = track;
            }
            moov.extend_from_slice(extra_moov);
            for track in extra_tracks {
                moov.extend_from_slice(track);
            }
            bx(b"moov", &moov)
        };
        let mut file = ftyp.clone();
        if moov_first {
            // The moov's size does not depend on the offsets, so one trial gives the real start.
            let size = build_moov(0).len() as u64;
            let mdat_start = ftyp.len() as u64 + size;
            file.extend(build_moov(mdat_start));
            file.extend(&mdat);
        } else {
            let mdat_start = ftyp.len() as u64;
            file.extend(&mdat);
            file.extend(build_moov(mdat_start));
        }
        file
    }

    fn mdat_start(file: &[u8]) -> u64 {
        file.windows(4).position(|w| w == b"mdat").unwrap() as u64 - 4
    }

    /// The demo clip shipped in `dev-data/` (made by `scripts/fake-media.mjs`) is what the import
    /// takes as it is: no change needed, 160x112, small.
    #[test]
    fn the_committed_fake_demo_clip_passes_the_import_analysis() {
        let clip = include_bytes!("../../dev-data/FAKE_demo_clip.mp4");
        let plan = analyse(&clip[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        assert!(plan.is_clean());
        assert_eq!((plan.width, plan.height), (160, 112));
        assert_eq!(plan.length, clip.len() as u64);
        assert!(clip.len() < 1_000_000);
        assert!(analyse(&clip[..], MAX_VIDEO_BYTES_MOBILE).is_ok());
    }

    #[test]
    fn a_plain_h264_aac_mp4_is_accepted_and_needs_no_change() {
        for moov_first in [false, true] {
            let file = video(moov_first, &[], &[]);
            let plan = analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
            assert!(plan.is_clean(), "moov_first {moov_first}");
            assert!(plan.has_audio);
            assert_eq!((plan.width, plan.height), (1920, 1080));
            assert_eq!(plan.length, file.len() as u64);
            let mut out = Vec::new();
            Cleaner::new(&file[..], plan).read_to_end(&mut out).unwrap();
            assert_eq!(out, file);
        }
    }

    #[test]
    fn places_and_devices_are_removed_and_nothing_moves() {
        let udta = bx(b"udta", &bx(b"\xa9xyz", b"+43.6532-079.3832/"));
        let meta = full(b"meta", 0, b"com.apple.quicktime.model iPhone");
        let mut extra = udta.clone();
        extra.extend_from_slice(&meta);
        let file = video(false, &extra, &[]);
        let text = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
        assert!(text(&file, b"+43.6532") && text(&file, b"iPhone"));
        let plan = analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        assert!(!plan.is_clean());
        let mut out = Vec::new();
        Cleaner::new(&file[..], plan).read_to_end(&mut out).unwrap();
        assert_eq!(out.len(), file.len());
        assert!(!text(&out, b"+43.6532") && !text(&out, b"iPhone"));
        // The result is a plain video, with the same picture and sound, and nothing more to do.
        let again = analyse(&out[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        assert!(again.is_clean() || again.zero.is_empty());
        assert_eq!(
            (again.width, again.height, again.has_audio),
            (1920, 1080, true)
        );
    }

    #[test]
    fn a_location_track_and_the_samples_it_keeps_are_removed() {
        let file0 = video(false, &[], &[]);
        let start = mdat_start(&file0);
        // A metadata track whose one sample is the marker at the front of the media data.
        let meta_track = trak(b"meta", b"mebx", true, (start + 8, 16));
        let file = video(false, &[], &[meta_track]);
        let text = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
        assert!(text(&file, MARK));
        let plan = analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        let mut out = Vec::new();
        Cleaner::new(&file[..], plan).read_to_end(&mut out).unwrap();
        assert_eq!(out.len(), file.len());
        assert!(!text(&out, MARK), "the samples are zeroed");
        // The picture's own bytes are untouched.
        assert!(text(&out, &[7_u8; 64]));
        assert!(analyse(&out[..], MAX_VIDEO_BYTES_DESKTOP).is_ok());
    }

    #[test]
    fn what_is_not_a_playable_h264_aac_mp4_is_refused_with_its_own_reason() {
        let bad = |file: Vec<u8>| analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err();
        let make = |video_entry: &[u8; 4], sound_entry: &[u8; 4]| {
            let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
            moov.extend(trak(b"vide", video_entry, true, (40, 8)));
            moov.extend(trak(b"soun", sound_entry, true, (48, 8)));
            let mut file = ftyp(b"isom");
            file.extend(bx(b"mdat", &[1_u8; 64]));
            file.extend(bx(b"moov", &moov));
            file
        };
        assert_eq!(bad(make(b"hvc1", b"mp4a")), Refusal::Hevc);
        assert_eq!(bad(make(b"hev1", b"mp4a")), Refusal::Hevc);
        assert_eq!(bad(make(b"vp09", b"mp4a")), Refusal::VideoCodec);
        assert_eq!(bad(make(b"avc1", b"ac-3")), Refusal::AudioCodec);
        // No picture at all: a voice memo.
        let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
        moov.extend(trak(b"soun", b"mp4a", true, (40, 8)));
        let mut memo = ftyp(b"isom");
        memo.extend(bx(b"mdat", &[1_u8; 64]));
        memo.extend(bx(b"moov", &moov));
        assert_eq!(bad(memo), Refusal::NoVideo);
        // A still picture or audio brand is not a video, whatever else is in the file.
        for brand in [b"heic", b"mif1", b"M4A ", b"avif"] {
            let mut file = ftyp(brand);
            file.extend(bx(b"mdat", &[1_u8; 8]));
            assert_eq!(bad(file), Refusal::NotVideo, "{brand:?}");
        }
        // A brand nobody listed.
        assert_eq!(bad(ftyp(b"zzzz")), Refusal::NotVideo);
    }

    #[test]
    fn data_outside_the_file_and_fragmented_movies_are_refused() {
        let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
        moov.extend(trak(b"vide", b"avc1", false, (40, 8)));
        let mut external = ftyp(b"isom");
        external.extend(bx(b"mdat", &[1_u8; 64]));
        external.extend(bx(b"moov", &moov));
        assert_eq!(
            analyse(&external[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::External
        );
        let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
        moov.extend(trak(b"vide", b"avc1", true, (40, 8)));
        moov.extend(bx(b"mvex", &[]));
        let mut fragmented = ftyp(b"isom");
        fragmented.extend(bx(b"moov", &moov));
        fragmented.extend(bx(b"moof", &[0_u8; 8]));
        assert_eq!(
            analyse(&fragmented[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Fragmented
        );
    }

    #[test]
    fn a_file_over_the_limit_a_cut_off_file_and_not_a_video_are_refused() {
        let file = video(false, &[], &[]);
        assert_eq!(
            analyse(&file[..], file.len() as u64 - 1).unwrap_err(),
            Refusal::TooLarge
        );
        assert!(analyse(&file[..], file.len() as u64).is_ok());
        let cut = &file[..file.len() - 10];
        assert_eq!(
            analyse(cut, MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
        assert_eq!(
            analyse(&b"%PDF-1.7 not a video at all"[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::NotVideo
        );
        assert_eq!(
            analyse(&b""[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::NotVideo
        );
        // Two movies in one file, and no movie at all.
        let mut twice = file.clone();
        twice.extend(bx(b"moov", &[]));
        assert_eq!(
            analyse(&twice[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
        let mut none = ftyp(b"isom");
        none.extend(bx(b"mdat", &[1_u8; 8]));
        assert_eq!(
            analyse(&none[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
    }

    #[test]
    fn a_hostile_track_table_cannot_point_the_clean_up_at_the_files_own_structure() {
        // A metadata track whose "sample" claims the first bytes of the file: zeroing it would
        // destroy the ftyp. It is refused when the plan is made, not cleaned.
        let meta_track = trak(b"meta", b"mebx", true, (0, 16));
        let file = video(false, &[], &[meta_track]);
        assert_eq!(
            analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
    }

    #[test]
    fn a_picture_larger_than_the_limit_is_refused() {
        let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
        let mut track = trak(b"vide", b"avc1", true, (40, 8));
        // Replace the 1920 x 1080 in the track header with 9000 x 1080.
        let want = (1920_u32 << 16).to_be_bytes();
        let at = track.windows(4).position(|w| w == want).unwrap();
        track[at..at + 4].copy_from_slice(&(9000_u32 << 16).to_be_bytes());
        moov.extend(track);
        let mut file = ftyp(b"isom");
        file.extend(bx(b"mdat", &[1_u8; 64]));
        file.extend(bx(b"moov", &moov));
        assert_eq!(
            analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::TooBig
        );
    }

    /// A removed (metadata) track whose one chunk is at `offset` with `size`, written with a 64-bit
    /// offset table.
    fn meta_track_co64(offset: u64, size: u32) -> Vec<u8> {
        let mut stbl = stsd(b"mebx");
        let mut stsz = 0_u32.to_be_bytes().to_vec();
        stsz.extend_from_slice(&1_u32.to_be_bytes());
        stsz.extend_from_slice(&size.to_be_bytes());
        stbl.extend(full(b"stsz", 0, &stsz));
        let mut stsc = 1_u32.to_be_bytes().to_vec();
        for value in [1_u32, 1, 1] {
            stsc.extend_from_slice(&value.to_be_bytes());
        }
        stbl.extend(full(b"stsc", 0, &stsc));
        let mut co64 = 1_u32.to_be_bytes().to_vec();
        co64.extend_from_slice(&offset.to_be_bytes());
        stbl.extend(full(b"co64", 0, &co64));
        let mut minf = dref(true);
        minf.extend(bx(b"stbl", &stbl));
        let mut mdia = hdlr(b"meta");
        mdia.extend(bx(b"minf", &minf));
        let mut parts = tkhd(1920, 1080);
        parts.extend(bx(b"mdia", &mdia));
        bx(b"trak", &parts)
    }

    #[test]
    fn a_removed_track_whose_samples_cannot_be_found_is_refused() {
        // #692: a location track whose sample sizes are in a compact `stz2` table, which is not
        // read, so its samples (the marker) could not be zeroed.
        let file0 = video(false, &[], &[]);
        let start = mdat_start(&file0);
        let with_stz2 = |track: Vec<u8>| {
            let at = track.windows(4).position(|w| w == b"stsz").unwrap();
            let mut track = track;
            track[at..at + 4].copy_from_slice(b"stz2");
            track
        };
        let readable = trak(b"meta", b"mebx", true, (start + 8, 16));
        let file = video(false, &[], std::slice::from_ref(&readable));
        assert!(analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).is_ok());
        let file = video(false, &[], &[with_stz2(readable)]);
        assert_eq!(
            analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
        // The same with no chunk offsets at all.
        let without_offsets = {
            let track = trak(b"meta", b"mebx", true, (start + 8, 16));
            let at = track.windows(4).position(|w| w == b"stco").unwrap();
            let mut track = track;
            track[at..at + 4].copy_from_slice(b"xxxx");
            track
        };
        let file = video(false, &[], &[without_offsets]);
        assert_eq!(
            analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
    }

    #[test]
    fn a_removed_tracks_samples_must_sit_inside_the_media_data() {
        let file0 = video(false, &[], &[]);
        let start = mdat_start(&file0);
        let end = file0.len() as u64;
        let refused = |track: Vec<u8>| {
            let file = video(false, &[], &[track]);
            analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err()
        };
        // On the file's own boxes: the ftyp and the moov.
        assert_eq!(
            refused(trak(b"meta", b"mebx", true, (4, 8))),
            Refusal::Damaged
        );
        assert_eq!(
            refused(trak(b"meta", b"mebx", true, (end - 40, 8))),
            Refusal::Damaged
        );
        // Past the end of the file, and one byte past the end of the media data.
        assert_eq!(
            refused(trak(b"meta", b"mebx", true, (4_000_000_000, 16))),
            Refusal::Damaged
        );
        let mdat_end = start + 8 + 16 + 64;
        assert_eq!(
            refused(trak(b"meta", b"mebx", true, (mdat_end - 4, 8))),
            Refusal::Damaged
        );
        // A 64-bit offset near the top of the range cannot wrap around into the file.
        assert_eq!(refused(meta_track_co64(u64::MAX - 4, 16)), Refusal::Damaged);
        assert_eq!(refused(meta_track_co64(u64::MAX, 1)), Refusal::Damaged);
        // The same track inside the media data is fine.
        let file = video(false, &[], &[trak(b"meta", b"mebx", true, (start + 8, 16))]);
        assert!(analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).is_ok());
    }

    #[test]
    fn a_removed_tracks_samples_cannot_cover_what_a_kept_track_keeps() {
        let file0 = video(false, &[], &[]);
        let start = mdat_start(&file0);
        // The picture's samples are at start + 24 for 32 bytes, the sound's at start + 56.
        for at in [start + 24, start + 40, start + 56, start + 20] {
            let file = video(false, &[], &[trak(b"meta", b"mebx", true, (at, 8))]);
            assert_eq!(
                analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
                Refusal::Damaged,
                "at {at}"
            );
        }
        // Next to them, not on them.
        let file = video(false, &[], &[trak(b"meta", b"mebx", true, (start + 8, 16))]);
        assert!(analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).is_ok());
    }

    #[test]
    fn a_file_of_endless_small_boxes_is_refused_without_a_long_list() {
        let mut file = ftyp(b"isom");
        for _ in 0..(MAX_TOP_BOXES + 10) {
            file.extend_from_slice(&8_u32.to_be_bytes());
            file.extend_from_slice(b"junk");
        }
        assert_eq!(
            analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
        // A moov of tens of thousands of 8-byte boxes is refused by the budget of boxes.
        let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
        for _ in 0..(MAX_BOXES + 10) {
            moov.extend_from_slice(&8_u32.to_be_bytes());
            moov.extend_from_slice(b"junk");
        }
        let mut file = ftyp(b"isom");
        file.extend(bx(b"mdat", &[1_u8; 8]));
        file.extend(bx(b"moov", &moov));
        assert_eq!(
            analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
    }

    #[test]
    fn a_source_that_never_ends_is_cut_off_at_the_limit() {
        struct Endless;
        impl Read for Endless {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                buf.fill(0);
                Ok(buf.len())
            }
        }
        // An mdat that says it runs to the end of an endless file.
        let mut head = ftyp(b"isom");
        head.extend_from_slice(&0_u32.to_be_bytes());
        head.extend_from_slice(b"mdat");
        let source = (&head[..]).chain(Endless);
        assert_eq!(analyse(source, 1024 * 1024).unwrap_err(), Refusal::TooLarge);
    }

    #[test]
    fn many_chunks_and_many_runs_are_walked_once() {
        const N: u32 = 150_000;
        // A fixed sample size of 1 byte, and N samples.
        let mut stsz = 1_u32.to_be_bytes().to_vec();
        stsz.extend_from_slice(&N.to_be_bytes());
        let mut stsc = N.to_be_bytes().to_vec();
        for chunk in 1..=N {
            for value in [chunk, 1, 1] {
                stsc.extend_from_slice(&value.to_be_bytes());
            }
        }
        let mut stco = N.to_be_bytes().to_vec();
        for chunk in 0..N {
            stco.extend_from_slice(&(chunk * 2).to_be_bytes());
        }
        // The size is a fixed 1, so each chunk has one byte.
        let mut moov = full(b"stsz", 0, &stsz);
        moov.extend(full(b"stsc", 0, &stsc));
        moov.extend(full(b"stco", 0, &stco));
        let mut budget = Budget(usize::MAX);
        let table = children(&moov, 0, moov.len(), &mut budget).unwrap();
        let before = budget.0;
        let started = std::time::Instant::now();
        let ranges = sample_ranges(&moov, &table, &mut budget).unwrap().unwrap();
        assert_eq!(ranges.len(), N as usize);
        // Walked once: one box of the budget for each chunk, and not one more.
        assert_eq!(before - budget.0, N as usize);
        assert_eq!(ranges[1], (2, 1));
        assert_eq!(ranges[N as usize - 1], ((N as u64 - 1) * 2, 1));
        // 150 thousand runs searched again for each of 150 thousand chunks would take minutes.
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn the_clean_up_does_the_same_in_small_reads_as_in_one() {
        let udta = bx(b"udta", &bx(b"\xa9xyz", b"+43.6532-079.3832/"));
        let file = video(false, &udta, &[]);
        let plan = analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        let mut whole = Vec::new();
        Cleaner::new(
            &file[..],
            analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap(),
        )
        .read_to_end(&mut whole)
        .unwrap();
        let mut cleaner = Cleaner::new(&file[..], plan);
        let mut small = Vec::new();
        let mut chunk = [0_u8; 7];
        loop {
            let n = cleaner.read(&mut chunk).unwrap();
            if n == 0 {
                break;
            }
            small.extend_from_slice(&chunk[..n]);
        }
        assert_eq!(small, whole);
        assert_ne!(small, file);
    }

    #[test]
    fn a_plan_of_too_many_edits_is_refused_though_the_box_budget_holds() {
        // About 110 thousand `udta` boxes of one byte each fit the budget of boxes (200 thousand)
        // but each one is two edits (renamed, and its byte zeroed): over the edit cap.
        let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
        moov.extend(trak(b"vide", b"avc1", true, (40, 8)));
        for _ in 0..110_000 {
            moov.extend(bx(b"udta", &[0_u8]));
        }
        const _: () = assert!(110_000 < MAX_BOXES && 110_000 * 2 > MAX_EDITS);
        let mut file = ftyp(b"isom");
        file.extend(bx(b"mdat", &[1_u8; 64]));
        file.extend(bx(b"moov", &moov));
        assert_eq!(
            analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
        // The same file with a few of them is fine.
        let mut few = full(b"mvhd", 0, &[0_u8; 96]);
        few.extend(trak(b"vide", b"avc1", true, (40, 8)));
        for _ in 0..10 {
            few.extend(bx(b"udta", &[0_u8]));
        }
        let mut file = ftyp(b"isom");
        file.extend(bx(b"mdat", &[1_u8; 64]));
        file.extend(bx(b"moov", &few));
        assert!(analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).is_ok());
    }

    #[test]
    fn a_removed_range_across_the_gap_between_two_media_data_boxes_is_refused() {
        // ftyp, mdat (64 bytes), a free box of 16, mdat (64 bytes), then the moov. The picture and
        // the sound keep samples in the two mdat, and a removed track's chunk is placed by `chunk`.
        let build = |chunk: (u64, u32)| {
            let head = ftyp(b"isom").len() as u64;
            let (first, second) = (head + 8, head + 72 + 16 + 8);
            let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
            moov.extend(trak(b"vide", b"avc1", true, (first + 40, 8)));
            moov.extend(trak(b"soun", b"mp4a", true, (second + 40, 8)));
            moov.extend(trak(b"meta", b"mebx", true, chunk));
            let mut file = ftyp(b"isom");
            file.extend(bx(b"mdat", &[1_u8; 64]));
            file.extend(bx(b"free", &[0_u8; 8]));
            file.extend(bx(b"mdat", &[2_u8; 64]));
            file.extend(bx(b"moov", &moov));
            (file, first, second)
        };
        let (_, first, second) = build((0, 0));
        // Wholly inside either media data box: fine.
        for inside in [(first, 16), (second, 16), (first + 48, 16)] {
            let (file, _, _) = build(inside);
            assert!(
                analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).is_ok(),
                "{inside:?}"
            );
        }
        // Starting in the first and ending in the second, over the free box between them.
        let (across, _, _) = build((first + 56, 40));
        assert_eq!(
            analyse(&across[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
        // Over just the free box, and just past the end of the first: also refused.
        for over in [(first + 64, 8), (first + 60, 12)] {
            let (file, _, _) = build(over);
            assert_eq!(
                analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
                Refusal::Damaged,
                "{over:?}"
            );
        }
    }

    // --- Box shapes and refusals one by one -----------------------------------------------------
    //
    // `movie` is ftyp (20 bytes), an mdat of 64 bytes of 1 (payload 28..92), then a moov of the
    // boxes given. The usual picture keeps the chunk at (40, 8); a removed track is put at 60.

    fn be(values: &[u32]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    }

    fn movie(boxes: &[Vec<u8>]) -> Vec<u8> {
        let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
        for one in boxes {
            moov.extend_from_slice(one);
        }
        let mut file = ftyp(b"isom");
        file.extend(bx(b"mdat", &[1_u8; 64]));
        file.extend(bx(b"moov", &moov));
        file
    }

    fn picture() -> Vec<u8> {
        trak(b"vide", b"avc1", true, (40, 8))
    }

    fn stbl_of(entry: &[u8; 4], tables: &[u8]) -> Vec<u8> {
        let mut stbl = stsd(entry);
        stbl.extend_from_slice(tables);
        stbl
    }

    fn minf_of(dinf: Option<Vec<u8>>, stbl: &[u8]) -> Vec<u8> {
        let mut minf = dinf.unwrap_or_default();
        minf.extend(bx(b"stbl", stbl));
        minf
    }

    /// A track of handler `kind` with this track header, this `minf` (none: no `minf` at all) and
    /// more boxes after its `mdia`.
    fn track(kind: &[u8; 4], tkhd_box: Vec<u8>, minf: Option<Vec<u8>>, extra: &[u8]) -> Vec<u8> {
        let mut mdia = hdlr(kind);
        if let Some(minf) = minf {
            mdia.extend(bx(b"minf", &minf));
        }
        let mut parts = tkhd_box;
        parts.extend(bx(b"mdia", &mdia));
        parts.extend_from_slice(extra);
        bx(b"trak", &parts)
    }

    fn picture_with(stbl: &[u8]) -> Vec<u8> {
        track(
            b"vide",
            tkhd(1920, 1080),
            Some(minf_of(Some(dref(true)), stbl)),
            &[],
        )
    }

    fn meta_with(tables: &[u8]) -> Vec<u8> {
        track(
            b"meta",
            tkhd(1920, 1080),
            Some(minf_of(Some(dref(true)), &stbl_of(b"mebx", tables))),
            &[],
        )
    }

    fn has(bytes: &[u8], needle: &[u8]) -> bool {
        bytes.windows(needle.len()).any(|window| window == needle)
    }

    fn cleaned(file: &[u8]) -> Vec<u8> {
        let plan = analyse(file, MAX_VIDEO_BYTES_DESKTOP).unwrap();
        let mut out = Vec::new();
        Cleaner::new(file, plan).read_to_end(&mut out).unwrap();
        assert_eq!(out.len(), file.len());
        out
    }

    fn refusal(file: &[u8]) -> Refusal {
        analyse(file, MAX_VIDEO_BYTES_DESKTOP).unwrap_err()
    }

    #[test]
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn a_computer_takes_a_video_of_two_gibibytes() {
        assert_eq!(max_video_bytes(), 2 * 1024 * 1024 * 1024);
    }

    #[test]
    #[cfg(any(target_os = "android", target_os = "ios"))]
    fn a_phone_takes_a_video_of_one_gibibyte() {
        assert_eq!(max_video_bytes(), 1024 * 1024 * 1024);
    }

    #[test]
    fn a_top_level_box_with_a_64_bit_size_is_read_and_a_cut_off_size_is_refused() {
        // ftyp, then an mdat whose size is in the 64 bits after its type: payload 36..100.
        let mut file = ftyp(b"isom");
        file.extend_from_slice(&[0, 0, 0, 1]);
        file.extend_from_slice(b"mdat");
        file.extend_from_slice(&80_u64.to_be_bytes());
        file.extend_from_slice(&[1_u8; 64]);
        let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
        moov.extend(picture());
        file.extend(bx(b"moov", &moov));
        let plan = analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        assert!(plan.is_clean());
        assert_eq!(plan.length, file.len() as u64);
        // The 64-bit size missing altogether, and cut part of the way.
        let mut cut = ftyp(b"isom");
        cut.extend_from_slice(&[0, 0, 0, 1]);
        cut.extend_from_slice(b"mdat");
        assert_eq!(refusal(&cut), Refusal::Damaged);
        cut.extend_from_slice(&[0, 0, 0]);
        assert_eq!(refusal(&cut), Refusal::Damaged);
    }

    #[test]
    fn only_the_media_data_may_run_to_the_end_of_the_file() {
        let mut file = video(true, &[], &[]);
        let at = mdat_start(&file) as usize;
        file[at..at + 4].copy_from_slice(&[0; 4]);
        let plan = analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        assert!(plan.is_clean());
        assert_eq!(plan.length, file.len() as u64);
        assert_eq!(
            analyse(&file[..], file.len() as u64 - 1).unwrap_err(),
            Refusal::TooLarge
        );
        // Any other box that says "to the end" is refused, even after a complete video (taken as
        // media data it would be accepted, so nothing else can be the reason).
        let complete = video(false, &[], &[]);
        assert!(analyse(&complete[..], MAX_VIDEO_BYTES_DESKTOP).is_ok());
        let mut free = complete;
        free.extend_from_slice(&[0, 0, 0, 0]);
        free.extend_from_slice(b"free");
        assert_eq!(refusal(&free), Refusal::Damaged);
    }

    /// A reader that gives a few bytes at a time, says "interrupted" before every read when asked,
    /// and fails from `fail_from` on.
    struct Hiccups<'a> {
        data: &'a [u8],
        pos: usize,
        interrupt: bool,
        interrupted: bool,
        fail_from: Option<usize>,
    }

    impl Read for Hiccups<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.interrupt && !self.interrupted {
                self.interrupted = true;
                return Err(io::ErrorKind::Interrupted.into());
            }
            self.interrupted = false;
            let end = self.fail_from.unwrap_or(self.data.len());
            if self.pos >= end && self.fail_from.is_some() {
                return Err(io::Error::other("the disk went away"));
            }
            let n = buf.len().min(13).min(end - self.pos);
            buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    #[test]
    fn an_interrupted_read_is_retried_and_a_failed_one_refuses_the_file() {
        let mut file = video(true, &[], &[]);
        let at = mdat_start(&file) as usize;
        // The media data runs to the end, so it is read by the count-to-the-end walk.
        file[at..at + 4].copy_from_slice(&[0; 4]);
        let hiccups = |interrupt, fail_from| Hiccups {
            data: &file,
            pos: 0,
            interrupt,
            interrupted: false,
            fail_from,
        };
        let plain = analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        assert_eq!(
            analyse(hiccups(true, None), MAX_VIDEO_BYTES_DESKTOP).unwrap(),
            plain
        );
        // Failing inside the media data, and inside a box of known size.
        assert_eq!(
            analyse(
                hiccups(false, Some(file.len() - 10)),
                MAX_VIDEO_BYTES_DESKTOP
            )
            .unwrap_err(),
            Refusal::Damaged
        );
        let whole = video(false, &[], &[]);
        let failing = Hiccups {
            data: &whole,
            pos: 0,
            interrupt: false,
            interrupted: false,
            fail_from: Some(40),
        };
        assert_eq!(
            analyse(failing, MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
    }

    /// A reader that counts the bytes taken from it.
    struct Counted<R> {
        inner: R,
        read: usize,
    }

    impl<R: Read> Read for Counted<R> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.inner.read(buf)?;
            self.read += n;
            Ok(n)
        }
    }

    #[test]
    fn a_top_level_box_that_does_not_add_up_is_refused() {
        // Smaller than its own header.
        let mut small = ftyp(b"isom");
        small.extend_from_slice(&[0, 0, 0, 4]);
        small.extend_from_slice(b"free");
        assert_eq!(refusal(&small), Refusal::Damaged);
        // Longer than the file has, after a complete video, so that only this box can be the reason.
        let mut short = video(false, &[], &[]);
        assert!(analyse(&short[..], MAX_VIDEO_BYTES_DESKTOP).is_ok());
        short.extend_from_slice(&1000_u32.to_be_bytes());
        short.extend_from_slice(b"mdat");
        short.extend_from_slice(&[1_u8; 10]);
        assert_eq!(refusal(&short), Refusal::Damaged);
        // A movie that says it is larger than a movie may be, and one cut after its header.
        let mut huge = ftyp(b"isom");
        huge.extend_from_slice(&((MAX_MOOV + 9) as u32).to_be_bytes());
        huge.extend_from_slice(b"moov");
        assert_eq!(refusal(&huge), Refusal::TooLarge);
        // Without the check for a cut body, 100 bytes of zeros would be read as a movie with no
        // picture: NoVideo, not Damaged.
        let mut cut = ftyp(b"isom");
        cut.extend_from_slice(&100_u32.to_be_bytes());
        cut.extend_from_slice(b"moov");
        assert_eq!(refusal(&cut), Refusal::Damaged);
        // An unknown box larger than the whole clean-up may zero is refused from its header, before
        // any of it is read (the source has far more than the box says).
        let mut head = ftyp(b"isom");
        head.extend_from_slice(&((MAX_ZEROED + 9) as u32).to_be_bytes());
        head.extend_from_slice(b"uuid");
        let mut counted = Counted {
            inner: io::Cursor::new(head).chain(io::repeat(0).take(2 * MAX_ZEROED)),
            read: 0,
        };
        assert_eq!(
            analyse(&mut counted, MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
        assert!(counted.read < 1024, "{} bytes were read", counted.read);
        // A fragment index at the top: a fragmented file.
        let mut sidx = ftyp(b"isom");
        sidx.extend(bx(b"sidx", &[0_u8; 8]));
        assert_eq!(refusal(&sidx), Refusal::Fragmented);
    }

    #[test]
    fn the_file_type_box_must_be_first_once_whole_and_name_no_other_kind_of_file() {
        let mut twice = ftyp(b"isom");
        twice.extend(ftyp(b"isom"));
        assert_eq!(refusal(&twice), Refusal::NotVideo);
        assert_eq!(refusal(&bx(b"ftyp", b"isom")), Refusal::NotVideo);
        // A header that promises a body the file does not have.
        let mut header_only = 20_u32.to_be_bytes().to_vec();
        header_only.extend_from_slice(b"ftyp");
        assert_eq!(refusal(&header_only), Refusal::Damaged);
        // A video major brand that also names itself a still picture.
        let mut body = b"isom".to_vec();
        body.extend_from_slice(&[0, 0, 0, 0]);
        body.extend_from_slice(b"heic");
        let mut file = bx(b"ftyp", &body);
        file.extend(bx(b"mdat", &[1_u8; 8]));
        assert_eq!(refusal(&file), Refusal::NotVideo);
    }

    #[test]
    fn removed_boxes_adding_up_past_the_clean_up_limit_are_refused() {
        const SIZE: u64 = 9 * 1024 * 1024;
        // ftyp, `count` unknown boxes of 9 MiB of zeros (made as they are read), mdat and moov.
        let file = |count: u64| -> Box<dyn Read> {
            let mdat_at = 20 + count * (SIZE + 8);
            let mut moov = full(b"mvhd", 0, &[0_u8; 96]);
            moov.extend(trak(b"vide", b"avc1", true, (mdat_at + 16, 8)));
            let mut tail = bx(b"mdat", &[1_u8; 64]);
            tail.extend(bx(b"moov", &moov));
            let mut reader: Box<dyn Read> = Box::new(io::Cursor::new(ftyp(b"isom")));
            for _ in 0..count {
                let mut header = ((SIZE + 8) as u32).to_be_bytes().to_vec();
                header.extend_from_slice(b"uuid");
                reader = Box::new(
                    reader
                        .chain(io::Cursor::new(header))
                        .chain(io::repeat(0).take(SIZE)),
                );
            }
            Box::new(reader.chain(io::Cursor::new(tail)))
        };
        let one = analyse(file(1), MAX_VIDEO_BYTES_DESKTOP).unwrap();
        assert_eq!(one.zero, vec![(28, SIZE)]);
        assert_eq!(
            analyse(file(2), MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
    }

    #[test]
    fn a_movie_box_whose_children_do_not_add_up_is_refused() {
        // Four bytes left over: too few for a box header.
        assert_eq!(
            refusal(&movie(&[picture(), vec![9, 9, 9, 9]])),
            Refusal::Damaged
        );
        // A child that says it is longer than what is left of the movie.
        let mut long = 100_u32.to_be_bytes().to_vec();
        long.extend_from_slice(b"udta");
        long.extend_from_slice(&[0_u8; 4]);
        assert_eq!(refusal(&movie(&[picture(), long])), Refusal::Damaged);
    }

    #[test]
    fn a_movie_level_place_box_is_removed_whichever_size_form_it_uses() {
        // Size 0: to the end of the movie.
        let mut to_end = vec![0, 0, 0, 0];
        to_end.extend_from_slice(b"udta");
        to_end.extend_from_slice(MARK);
        // Size 1: the size in the 64 bits after the type.
        let mut long = vec![0, 0, 0, 1];
        long.extend_from_slice(b"udta");
        long.extend_from_slice(&(16 + MARK.len() as u64).to_be_bytes());
        long.extend_from_slice(MARK);
        for place in [to_end, long] {
            let file = movie(&[picture(), place]);
            assert!(has(&file, MARK));
            let out = cleaned(&file);
            assert!(!has(&out, MARK));
            assert!(analyse(&out[..], MAX_VIDEO_BYTES_DESKTOP).is_ok());
        }
    }

    #[test]
    fn too_many_tracks_two_pictures_and_a_compressed_movie_are_refused() {
        let mut seventeen = vec![picture()];
        seventeen.extend((0..16).map(|_| meta_with(&tables((60, 8)))));
        assert_eq!(refusal(&movie(&seventeen)), Refusal::TooManyTracks);
        // Sixteen in all is the most a file may have.
        seventeen.pop();
        assert!(analyse(&movie(&seventeen)[..], MAX_VIDEO_BYTES_DESKTOP).is_ok());
        assert_eq!(
            refusal(&movie(&[picture(), picture()])),
            Refusal::TooManyTracks
        );
        assert_eq!(
            refusal(&movie(&[picture(), bx(b"cmov", &[])])),
            Refusal::External
        );
    }

    #[test]
    fn a_kept_tracks_own_place_box_is_removed_and_the_track_kept() {
        let picture = track(
            b"vide",
            tkhd(1920, 1080),
            Some(minf_of(
                Some(dref(true)),
                &stbl_of(b"avc1", &tables((40, 8))),
            )),
            &bx(b"udta", MARK),
        );
        let file = movie(&[picture]);
        assert!(has(&file, MARK));
        let out = cleaned(&file);
        assert!(!has(&out, MARK));
        let again = analyse(&out[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        assert_eq!((again.width, again.height), (1920, 1080));
    }

    #[test]
    fn a_sample_description_that_is_short_or_lists_two_formats_is_refused() {
        let short = [full(b"stsd", 0, &be(&[1])), tables((40, 8))].concat();
        assert_eq!(refusal(&movie(&[picture_with(&short)])), Refusal::Damaged);
        let two_entries = full(b"stsd", 0, &[be(&[2]), bx(b"avc1", &[0_u8; 78])].concat());
        let two = [two_entries, tables((40, 8))].concat();
        assert_eq!(
            refusal(&movie(&[picture_with(&two)])),
            Refusal::TooManyTracks
        );
    }

    #[test]
    fn a_track_with_no_data_references_is_its_own_file() {
        let stbl = stbl_of(b"avc1", &tables((40, 8)));
        for dinf in [None, Some(bx(b"dinf", &[]))] {
            let picture = track(
                b"vide",
                tkhd(1920, 1080),
                Some(minf_of(dinf.clone(), &stbl)),
                &[],
            );
            assert!(
                analyse(&movie(&[picture])[..], MAX_VIDEO_BYTES_DESKTOP).is_ok(),
                "{dinf:?}"
            );
        }
    }

    #[test]
    fn a_picture_track_header_that_is_short_or_has_no_size_is_refused() {
        let minf = || {
            Some(minf_of(
                Some(dref(true)),
                &stbl_of(b"avc1", &tables((40, 8))),
            ))
        };
        // The size would be read from the boxes after the track header.
        let short = track(b"vide", full(b"tkhd", 0, &[0_u8; 40]), minf(), &[]);
        assert_eq!(refusal(&movie(&[short])), Refusal::Damaged);
        for (width, height) in [(0, 1080), (1920, 0)] {
            let flat = track(b"vide", tkhd(width, height), minf(), &[]);
            assert_eq!(refusal(&movie(&[flat])), Refusal::Damaged);
        }
    }

    #[test]
    fn a_track_removed_beside_a_picture_whose_samples_are_unknown_is_refused() {
        let stsc = full(b"stsc", 0, &be(&[1, 1, 1, 1]));
        let stco = full(b"stco", 0, &be(&[1, 40]));
        // No sample sizes: what the picture keeps cannot be told.
        let unknown = picture_with(&stbl_of(b"avc1", &[stsc, stco].concat()));
        assert!(analyse(
            &movie(std::slice::from_ref(&unknown))[..],
            MAX_VIDEO_BYTES_DESKTOP
        )
        .is_ok());
        let removed = meta_with(&tables((60, 8)));
        assert!(analyse(
            &movie(&[picture(), removed.clone()])[..],
            MAX_VIDEO_BYTES_DESKTOP
        )
        .is_ok());
        assert_eq!(refusal(&movie(&[unknown, removed])), Refusal::Damaged);
    }

    #[test]
    fn a_removed_track_with_no_media_zeroes_no_samples_and_one_with_no_chunk_offsets_is_refused() {
        let no_minf = track(b"meta", tkhd(1920, 1080), None, &[]);
        let file = movie(&[picture(), no_minf]);
        let plan = analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        // The track is gone (renamed and emptied) and no sample of it is zeroed.
        assert!(!plan.is_clean());
        assert!(plan.removed.is_empty());
        assert!(has(&file, b"\0\0\0\0meta\0"));
        let out = cleaned(&file);
        assert!(!has(&out, b"\0\0\0\0meta\0"));
        assert_eq!(&out[28..92], &[1_u8; 64][..]);

        // Sizes and runs but no chunk offsets: the samples exist and cannot be found, so the file
        // is refused rather than kept with them in it (#692).
        let stsz = full(b"stsz", 0, &be(&[0, 1, 8]));
        let stsc = full(b"stsc", 0, &be(&[1, 1, 1, 1]));
        let file = movie(&[picture(), meta_with(&[stsz, stsc].concat())]);
        assert_eq!(
            analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap_err(),
            Refusal::Damaged
        );
    }

    #[test]
    fn a_removed_tracks_sample_tables_that_do_not_add_up_are_refused() {
        let stsz = full(b"stsz", 0, &be(&[0, 1, 8]));
        let stsc = full(b"stsc", 0, &be(&[1, 1, 1, 1]));
        let stco = full(b"stco", 0, &be(&[1, 60]));
        let cases: [(&str, Vec<u8>); 7] = [
            (
                "sizes cut short",
                [full(b"stsz", 0, &be(&[0])), stsc.clone(), stco.clone()].concat(),
            ),
            (
                "too many samples",
                [
                    full(b"stsz", 0, &be(&[8, 2_000_001])),
                    stsc.clone(),
                    stco.clone(),
                ]
                .concat(),
            ),
            (
                "runs cut short",
                [stsz.clone(), full(b"stsc", 0, &[]), stco.clone()].concat(),
            ),
            (
                "runs missing",
                [stsz.clone(), full(b"stsc", 0, &be(&[5])), stco.clone()].concat(),
            ),
            (
                "offsets cut short",
                [stsz.clone(), stsc.clone(), full(b"stco", 0, &[])].concat(),
            ),
            (
                "offsets missing",
                [stsz.clone(), stsc.clone(), full(b"stco", 0, &be(&[5, 60]))].concat(),
            ),
            (
                "a size table too short",
                [
                    full(b"stsz", 0, &be(&[0, 2])),
                    full(b"stsc", 0, &be(&[1, 1, 2, 1])),
                    stco.clone(),
                ]
                .concat(),
            ),
        ];
        for (name, bad) in cases {
            assert_eq!(
                refusal(&movie(&[picture(), meta_with(&bad)])),
                Refusal::Damaged,
                "{name}"
            );
        }
        // The same track with whole tables is removed.
        assert!(analyse(
            &movie(&[picture(), meta_with(&[stsz, stsc, stco].concat())])[..],
            MAX_VIDEO_BYTES_DESKTOP
        )
        .is_ok());
    }

    #[test]
    fn a_chunk_that_promises_more_samples_than_there_are_zeroes_only_those_there_are() {
        // One sample of 8 bytes, in a chunk said to hold 3.
        let tables = [
            full(b"stsz", 0, &be(&[0, 1, 8])),
            full(b"stsc", 0, &be(&[1, 1, 3, 1])),
            full(b"stco", 0, &be(&[1, 60])),
        ]
        .concat();
        let out = cleaned(&movie(&[picture(), meta_with(&tables)]));
        assert_eq!(&out[60..68], &[0_u8; 8][..]);
        assert_eq!(out[68], 1);
        // The picture's own chunk is kept.
        assert_eq!(&out[40..48], &[1_u8; 8][..]);
    }

    #[test]
    fn removed_tracks_whose_samples_overlap_are_zeroed_once_as_one_range() {
        let file = movie(&[
            picture(),
            meta_with(&tables((60, 8))),
            meta_with(&tables((64, 8))),
        ]);
        let plan = analyse(&file[..], MAX_VIDEO_BYTES_DESKTOP).unwrap();
        // The two ranges are one, and no two ranges of the plan touch.
        assert!(plan.zero.contains(&(60, 12)));
        assert!(!plan.zero.contains(&(60, 8)) && !plan.zero.contains(&(64, 8)));
        assert!(plan
            .zero
            .windows(2)
            .all(|pair| pair[0].0 + pair[0].1 < pair[1].0));
        let out = cleaned(&file);
        assert_eq!(&out[60..72], &[0_u8; 12][..]);
        assert_eq!(out[72], 1);
        assert_eq!(out[59], 1);
    }
}
