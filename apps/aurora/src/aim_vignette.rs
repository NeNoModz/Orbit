//! Optional aim/speed spot-meter branch suppression. Adapted from
//! ByBogdy/victory-bogdy v2.4.0 c04aca8 (GPL-3.0; upstream NOTICE applies).
//! Defaults preserve the original code. Both guards are checked before any
//! write, and a failed second write rolls the first back before continuing.

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const GUARDS: [(usize, &[u8]); 2] = [
    (0x49_6aaf, &[0x80, 0x3d, 0xf6, 0x0f, 0x70, 0x07, 0x01, 0x75, 0x27]),
    (0x49_6b47, &[0xa8, 0x40, 0x0f, 0x94, 0xc1, 0x08, 0xd9, 0xf6, 0xc1, 0x01, 0x75, 0x43]),
];

fn jumps() -> [(usize, [u8; 2], [u8; 2]); 2] {
    GUARDS.map(|(rva, bytes)| {
        (rva + bytes.len() - 2, [0x75, bytes[bytes.len() - 1]], [0xeb, bytes[bytes.len() - 1]])
    })
}

fn patch_pair<E>(mut patch: impl FnMut(usize, &[u8], &[u8]) -> Result<(), E>) -> Result<bool, E> {
    let [(aim, before_a, after_a), (fast, before_f, after_f)] = jumps();
    if patch(aim, &before_a, &after_a).is_err() { return Ok(false); }
    if patch(fast, &before_f, &after_f).is_err() {
        // An unsuccessful rollback is propagated: do not run a partial patch.
        patch(aim, &after_a, &before_a)?;
        return Ok(false);
    }
    Ok(true)
}

/// # Safety
/// `base` is the mapped image matching `hash`; title execution has not begun.
pub unsafe fn install(hash: &str, base: usize) -> anyhow::Result<()> {
    if !std::env::var("JAXE_AIM_VIGNETTE").is_ok_and(|s| s.trim().eq_ignore_ascii_case("off")) {
        return Ok(());
    }
    if hash != BUILD {
        tracing::warn!("aim/speed vignette: unsupported title build, original code retained");
        return Ok(());
    }
    for (rva, expected) in GUARDS {
        // SAFETY: exact image hash and table offsets, before title execution.
        let actual = unsafe { std::slice::from_raw_parts((base + rva) as *const u8, expected.len()) };
        if actual != expected {
            tracing::warn!(rva, "aim/speed vignette: guard mismatch, original code retained");
            return Ok(());
        }
    }
    let applied = patch_pair(|rva, old, new| {
        // SAFETY: both full guards were validated above; no title thread runs.
        unsafe { jaxe_loader::patch(base + rva, old, new) }
    }).map_err(|e| anyhow::anyhow!("aim/speed vignette rollback failed; refusing partial startup: {e}"))?;
    if applied {
        tracing::info!("aim/speed vignette and associated spot-meter requests suppressed");
    } else {
        tracing::warn!("aim/speed vignette patch refused; original code retained");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aim_vignette_preserves_displacements_and_rolls_back_as_a_pair() {
        let jumps = jumps();
        assert_eq!(jumps[0], (0x49_6ab6, [0x75, 0x27], [0xeb, 0x27]));
        assert_eq!(jumps[1], (0x49_6b51, [0x75, 0x43], [0xeb, 0x43]));
        let mut memory = [jumps[0].1, jumps[1].1];
        let mut calls = 0;
        let result: Result<bool, &str> = patch_pair(|rva, old, new| {
            calls += 1;
            let slot = usize::from(rva == jumps[1].0);
            if slot == 1 { return Err("second write refused"); }
            assert_eq!(memory[slot].as_slice(), old);
            memory[slot].copy_from_slice(new);
            Ok(())
        });
        assert_eq!(result, Ok(false));
        assert_eq!(calls, 3);
        assert_eq!(memory, [jumps[0].1, jumps[1].1]);
        let mut calls = 0;
        assert_eq!(patch_pair(|_, _, _| { calls += 1; Err("refused") }), Ok(false));
        assert_eq!(calls, 1);
        let mut calls = 0;
        assert_eq!(patch_pair(|_, _, _| { calls += 1; if calls == 1 { Ok(()) } else { Err("refused") } }), Err("refused"));
    }
}
