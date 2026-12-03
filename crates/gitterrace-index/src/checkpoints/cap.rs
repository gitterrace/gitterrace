//! How a write keeps the checkpoint log within its byte cap and header budget.

use std::io;

use crate::checkpoints::{Frame, MAX_CHECKPOINTS, Meta, encode, hdr_of, held, repack};

/// How many of the oldest frames, with headers of `sizes` bytes, go so the rest are within
/// `MAX_HEADERS`. The newest never goes.
pub(super) fn oldest_to_drop(sizes: &[u64], budget: u64) -> usize {
    let mut headers: u64 = sizes.iter().sum();
    let mut drop = 0;
    while headers > budget && drop + 1 < sizes.len() {
        headers -= sizes[drop];
        drop += 1;
    }
    drop
}

/// Drops copies, oldest checkpoint first, until `frames` hold at most `cap` bytes, and whole
/// checkpoints past `MAX_CHECKPOINTS`. Returns the frames as bytes in order, how many old
/// checkpoints went whole, and the copies the newest one left out. A dropped copy
/// keeps its path and hash, so a later diff still says the file changed.
pub(super) fn trimmed(
    f: &mut std::fs::File,
    mut frames: Vec<Frame>,
    newest: (Meta, Vec<u8>),
    cap: u64,
    budget: u64,
) -> io::Result<(Vec<u8>, usize, usize)> {
    let excess = (frames.len() + 1).saturating_sub(MAX_CHECKPOINTS);
    frames.drain(..excess);
    let carried = frames.last().map_or(0, |x| x.meta.dropped);
    let mut total = held(&newest.0) + frames.iter().map(|x| held(&x.meta)).sum::<u64>();
    let mut stripped = vec![false; frames.len()];
    for (i, fr) in frames.iter().enumerate() {
        if total <= cap {
            break;
        }
        total -= held(&fr.meta);
        stripped[i] = true;
    }
    let mut encoded = Vec::with_capacity(frames.len() + 1);
    for (fr, strip) in frames.iter().zip(&stripped) {
        if *strip {
            let (m, none) = bare(fr.meta.clone());
            encoded.push(encode(&m, &none)?);
        } else {
            let (m, blobs) = repack(f, fr)?;
            encoded.push(encode(&m, &blobs)?);
        }
    }
    let mut fitted = if total > cap { bare(newest.0) } else { newest };
    // The oldest checkpoints go whole until the headers read back. The newest stays and
    // records how many went, so the loss is listed. Its header grows with that count.
    let sizes: Vec<u64> = encoded.iter().map(|b| hdr_of(b)).collect();
    let mut drop = 0;
    let last = loop {
        fitted.0.dropped = carried.saturating_add(u32::try_from(drop).unwrap_or(u32::MAX));
        let last = encode(&fitted.0, &fitted.1)?;
        let mut all = sizes.clone();
        all.push(hdr_of(&last));
        let need = oldest_to_drop(&all, budget);
        if need <= drop {
            break last;
        }
        drop = need;
    };
    encoded.push(last);
    let omitted = fitted.0.copies_omitted as usize;
    Ok((encoded.drain(drop..).flatten().collect(), drop, omitted))
}

/// `frame` without its copies: every path and hash stays, and each copy it held counts as
/// omitted, so the write, the list and a later save of the same state all report it.
pub(super) fn bare(mut meta: Meta) -> (Meta, Vec<u8>) {
    let lost = meta.files.iter().filter(|x| x.copy.is_some()).count();
    meta.copies_omitted =
        meta.copies_omitted.saturating_add(u32::try_from(lost).unwrap_or(u32::MAX));
    meta.files.iter_mut().for_each(|x| x.copy = None);
    (meta, Vec::new())
}

/// The frame, without its copies when they pass `cap`.
pub(super) fn fitted(frame: (Meta, Vec<u8>), cap: u64) -> (Meta, Vec<u8>) {
    if held(&frame.0) > cap { bare(frame.0) } else { frame }
}
