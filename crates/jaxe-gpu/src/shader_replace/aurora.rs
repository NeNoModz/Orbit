//! Resolve output at startup only. Each variant must match the stock shader
//! for the active vignette mode, including all declared shader interfaces.
use super::{Container, File, FourCC, Path, load};

pub(super) const OUTPUT: &str = "7c649c422f6208e4.pixel.dxil";

fn validated(stock: &File, path: &Path) -> Result<File, String> {
    let (_, candidate) = load(path)?;
    if candidate.digest_set {
        return Err("invalid output shader digest".into());
    }
    let a = Container::parse(&stock.bytes).map_err(|e| e.to_string())?;
    let b = Container::parse(&candidate.bytes).map_err(|e| e.to_string())?;
    for part in [FourCC::SFI0, FourCC::ISG1, FourCC::OSG1, FourCC::PSV0] {
        let original = a.part(part).ok_or_else(|| format!("missing reference {part}"))?;
        if b.part(part).map(|p| p.data) != Some(original.data) {
            return Err(format!("incompatible output shader {part}"));
        }
    }
    if a.part(FourCC::DXIL).map(|p| p.data) == b.part(FourCC::DXIL).map(|p| p.data) {
        return Err("output shader duplicates the reference".into());
    }
    Ok(candidate)
}

pub(super) fn select(stock: File, enabled: bool) -> File {
    if !enabled || stock.path.file_name().and_then(|n| n.to_str()) != Some(OUTPUT) {
        return stock;
    }
    let path = stock.path.with_file_name("aurora").join(OUTPUT);
    match validated(&stock, &path) {
        Ok(candidate) => {
            tracing::info!(file = %path.display(), "Aurora output: Highlights selected");
            candidate
        }
        Err(reason) => {
            tracing::warn!(%reason, file = %path.display(), "Aurora output: using Original");
            stock
        }
    }
}

#[test]
fn aurora_packaged_output() {
    // The Windows packaging job runs this again after DXC has built the shaders.
    let Some(dir) = std::env::var_os("AURORA_TEST_SHADERS") else { return };
    for variant in ["", "vignette"] {
        let dir = Path::new(&dir).join(variant);
        let path = dir.join(OUTPUT);
        let (_, stock) = load(&path).unwrap();
        let alt = dir.join("aurora").join(OUTPUT);
        assert!(validated(&stock, &path).is_err());
        assert!(validated(&stock, &dir.join("missing").join(OUTPUT)).is_err());
        let selected = select(stock, false);
        assert_eq!(selected.path, path);
        let selected = select(selected, true);
        assert_eq!(selected.path, alt);
        let mut damaged = selected;
        damaged.path = dir.join("missing").join(OUTPUT);
        let original = damaged.bytes.clone();
        assert_eq!(select(damaged, true).bytes, original);
    }
}
