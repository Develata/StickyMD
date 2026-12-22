//! The fixture that fills the decoded-image cache, and how far a resource run scrolls it.
//!
//! One generator for both users, included by path: `stickymd-smoke` writes the note and its images
//! for the Windows resource cases, and `crates/stickymd-desktop/tests/image_cache_saturation.rs`
//! replays the same note at the same pace through the Preview pipeline and proves that the cache
//! fills and evicts. Neither can drift from the other. Standard library only.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#resource-image-saturation

/// 1.5 times the 16 MiB budget in rasters of `IMAGE_SIDE`, all of different content: the cache is
/// keyed by content, so a repeated image would fill nothing.
pub const IMAGE_COUNT: usize = 630;

/// Below the four-line limit of an inline image at 100 % (105 pixels), so no scale shrinks it.
pub const IMAGE_SIDE: u32 = 100;

/// The size of the note, as of every resource fixture.
pub const NOTE_BYTES: usize = 20 * 1024;

/// Wheel notches turned at once, and the pause after them. A frame that takes a second leaves a
/// jump of about three screens, less than the four that still leave no image out.
pub const NOTCHES_PER_STEP: u32 = 4;
pub const STEP_PAUSE_MS: u64 = 100;

/// Notches that scroll past every image in the default window, a quarter more than the replay needs
/// at the smallest scale. Preview stops at the end of the note by itself.
pub const PREVIEW_NOTCHES: u32 = 440;
pub const SPLIT_NOTCHES: u32 = 1_800;

/// Relative to the note's directory. Short, since the names alone take a good part of the note.
pub const IMAGE_DIRECTORY: &str = "i";

pub fn image_name(index: usize) -> String {
    format!("{index}.bmp")
}

/// The whole note: a heading, the images in one paragraph, then `padding` up to `NOTE_BYTES`.
pub fn note(padding: &str) -> String {
    let mut note = String::from("# StickyMD Resource Baseline\n\n");
    for index in 0..IMAGE_COUNT {
        note.push_str(&format!("![]({IMAGE_DIRECTORY}/{})", image_name(index)));
    }
    note.push_str("\n\n");
    while note.len() < NOTE_BYTES {
        note.push_str(padding);
    }
    // Ends on a character, so it can fall a few bytes short.
    while note.len() > NOTE_BYTES {
        note.pop();
    }
    note
}

/// A 32-bit BMP whose pixels carry both bytes of `index`.
pub fn image(index: usize) -> Vec<u8> {
    const HEADER_BYTES: u32 = 54;
    let pixel_bytes = IMAGE_SIDE * IMAGE_SIDE * 4;
    let mut bytes = Vec::with_capacity((HEADER_BYTES + pixel_bytes) as usize);
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&(HEADER_BYTES + pixel_bytes).to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&HEADER_BYTES.to_le_bytes());
    bytes.extend_from_slice(&40_u32.to_le_bytes());
    bytes.extend_from_slice(&IMAGE_SIDE.to_le_bytes());
    bytes.extend_from_slice(&IMAGE_SIDE.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&32_u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&pixel_bytes.to_le_bytes());
    bytes.extend_from_slice(&[0; 16]);
    let [low, high, ..] = (index as u32).to_le_bytes();
    for _ in 0..IMAGE_SIDE {
        for column in 0..IMAGE_SIDE {
            bytes.extend_from_slice(&[(column as u8).wrapping_add(low), low, high, 255]);
        }
    }
    bytes
}
