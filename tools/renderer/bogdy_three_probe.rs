//! Tests the exact production helpers without starting game/API workers.
#[path = "../../crates/jaxe-gpu/src/descriptor/stride_mirror.rs"]
mod stride_mirror;
#[path = "../../crates/jaxe-hle/src/modules/dstorage/completion.rs"]
mod completion;

#[path = "../../crates/jaxe-gpu/src/held_cache.rs"]
mod held_cache;
