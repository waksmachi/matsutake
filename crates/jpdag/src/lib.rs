//! Core library of matsutake: dictionary lookups, and data for the review planner.

pub mod dictionary;
pub mod kana;
pub mod normalize;
pub mod schema;
pub mod stroke;
pub mod tatoeba_index;
pub mod user;

pub use dictionary::Dictionary;
pub use user::User;
