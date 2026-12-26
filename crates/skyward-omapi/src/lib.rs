pub mod apdu;
pub mod element;

#[cfg(target_os = "android")]
mod service;

#[cfg(target_os = "android")]
pub use service::start;

pub const SERVICE: &str = "android.se.omapi.ISecureElementService/default";
