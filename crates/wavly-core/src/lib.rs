//! Everything Wavly knows that is not on screen: YouTube Music, streams, lyrics and the library.

pub mod account;
pub mod artist_names;
pub mod cache;
pub mod catalog;
pub mod client;
pub mod discord;
pub mod downloads;
pub mod error;
pub mod film;
pub mod import;
pub mod library;
pub mod local_files;
pub mod lyrics;
pub mod matching;
pub mod party;
pub mod replay;
pub mod secret;
pub mod services;
pub mod stream;
pub mod user_data;

pub use cache::AudioCache;
pub use client::ApiClient;
pub use error::CoreError;
