//! Colormap registry parsed once from `cmaps.txt` (see tools/generate_colormaps.py).
//! Tables built at runtime (for example by the Python layer) join the same
//! lookup, so every backend can draw them by name.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub struct CmapDef {
    pub name: &'static str,
    pub colors: Vec<[u8; 3]>,
}

pub fn cmaps() -> &'static [CmapDef] {
    static CMAPS: OnceLock<Vec<CmapDef>> = OnceLock::new();
    CMAPS.get_or_init(|| {
        include_str!("cmaps.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut it = l.split(' ');
                let name = it.next()?;
                let colors = it
                    .map(|h| {
                        let v = u32::from_str_radix(h, 16).unwrap_or(0);
                        [(v >> 16) as u8, (v >> 8) as u8, v as u8]
                    })
                    .collect();
                Some(CmapDef { name, colors })
            })
            .collect()
    })
}

fn custom() -> &'static Mutex<HashMap<String, &'static CmapDef>> {
    static CUSTOM: OnceLock<Mutex<HashMap<String, &'static CmapDef>>> = OnceLock::new();
    CUSTOM.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Add a table built at runtime under `name`.
///
/// The name is interned so a `Cmap` can stay a small `Copy` value. Tables are
/// registered a few times per process, so the leak is bounded.
pub fn register(name: &str, colors: Vec<[u8; 3]>) {
    let leaked: &'static CmapDef = Box::leak(Box::new(CmapDef {
        name: Box::leak(name.to_string().into_boxed_str()),
        colors,
    }));
    if let Ok(mut map) = custom().lock() {
        map.insert(name.to_string(), leaked);
    }
}

/// Exact registry lookup first, then a case-insensitive fallback.
pub fn lookup(name: &str) -> Option<&'static CmapDef> {
    if let Ok(map) = custom().lock() {
        if let Some(def) = map.get(name) {
            return Some(def);
        }
    }
    let all = cmaps();
    all.iter()
        .find(|c| c.name == name)
        .or_else(|| all.iter().find(|c| c.name.eq_ignore_ascii_case(name)))
}
