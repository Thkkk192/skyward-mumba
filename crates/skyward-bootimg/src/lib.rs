mod image;
mod ramdisk;

pub use image::BootImage;
pub use ramdisk::{Entry, Ramdisk, lz4_legacy};
