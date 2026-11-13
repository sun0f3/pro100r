//! Which renderer the viewport uses. `pro100r-gpu` is the default when the
//! app installed it; `PRO100R_PAINTER=1` keeps the old painter path for one
//! phase (P1), and headless UI tests have no renderer and fall back to it.

use std::sync::OnceLock;

/// True when the painter must be used even if a GPU renderer is installed.
pub fn painter_forced() -> bool {
    static FORCED: OnceLock<bool> = OnceLock::new();
    *FORCED.get_or_init(|| std::env::var_os("PRO100R_PAINTER").is_some_and(|value| value != "0"))
}
