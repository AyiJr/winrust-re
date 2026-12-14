//! Step 1.6. Subtitle text: bytes to text (a BOM, UTF-8, the ANSI code page as the fallback), the cue lookup at a time with the delay
//! applied, and the choice of parser by extension. `srt` and `ass` are its two parsers.
pub mod ass;
pub mod srt;
