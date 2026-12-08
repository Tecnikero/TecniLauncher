//! Tipos de dominio de KeroLauncher Next.
//!
//! Este crate no hace E/S: ni disco, ni red, ni almacén seguro.
//! Ver `docs/architecture/kero-next-foundation.md` §3.3.

mod identity;
mod profile;
mod settings;

pub use identity::{name_uuid_v3, offline_uuid, offline_uuid_hyphenated, valid_offline_name};
pub use profile::{Loader, Profile, ProfileDraft, ProfileIcon, ProfileId, BUILTIN_ICON_COUNT};
pub use settings::{ContentSource, Language, Settings};
