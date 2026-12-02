//! Built-in Adobe composite mappings, shared with the display engine. Only the
//! read-only extraction path asks for them; they do not authorize a text rewrite.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use hayro_cmap::{BfString, CMap, CMapName, CidFamily, load_embedded};
use pdfcraft_cos::{Dict, Document, Object};

/// A predefined map is immutable. Copies of metrics share the same parsed map.
#[derive(Clone, Debug)]
struct BuiltIn(Arc<CMap>);

impl PartialEq for BuiltIn {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

fn built_in(name: CMapName<'_>) -> Option<BuiltIn> {
    type Cache = Mutex<HashMap<Vec<u8>, Option<Arc<CMap>>>>;
    static CACHE: LazyLock<Cache> = LazyLock::new(|| Mutex::new(HashMap::new()));
    let bytes = load_embedded(name)?;
    // Only names of compiled-in tables can reach the cache. No PDF-provided maps are cached.
    let mut cache = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(map) = cache.get(name.to_bytes()) {
        return map.clone().map(BuiltIn);
    }
    let map = CMap::parse(bytes, load_embedded).map(Arc::new);
    cache.insert(name.to_bytes().to_vec(), map.clone());
    map.map(BuiltIn)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ReadingCMap {
    encoding: Option<BuiltIn>,
    to_unicode: Option<BuiltIn>,
}

impl ReadingCMap {
    pub(super) fn new(doc: &Document, font: &Dict, has_stream_mapping: bool) -> Self {
        let encoding = font.get(b"Encoding").map(|o| doc.resolve(o));
        let named = match encoding.as_deref() {
            Some(Object::Name(n)) if !matches!(n.as_slice(), b"Identity-H" | b"Identity-V") => built_in(CMapName::from_bytes(n)),
            _ => None,
        };
        let recognized_encoding = match encoding.as_deref() {
            Some(Object::Name(n)) => matches!(n.as_slice(), b"Identity-H" | b"Identity-V") || named.is_some(),
            Some(Object::Stream(_)) => has_stream_mapping,
            _ => false,
        };
        let descendant =
            font.get(b"DescendantFonts").map(|o| doc.resolve(o)).and_then(|o| o.as_array().and_then(|a| a.first()).map(|d| doc.resolve(d)));
        let info = descendant.as_deref().and_then(Object::as_dict).and_then(|d| d.get(b"CIDSystemInfo")).map(|o| doc.resolve(o));
        let collection = info.as_deref().and_then(Object::as_dict).and_then(|info| {
            let registry = doc.resolve(info.get(b"Registry")?);
            let ordering = doc.resolve(info.get(b"Ordering")?);
            let (Object::String(r), Object::String(o)) = (&*registry, &*ordering) else { return None };
            Some(CidFamily::from_registry_ordering(&r.bytes, &o.bytes))
        });
        let family = collection.as_ref().or_else(|| named.as_ref()?.0.metadata().character_collection.as_ref().map(|c| &c.family));
        let to_unicode = recognized_encoding.then(|| family?.ucs2_cmap().and_then(built_in)).flatten();
        Self { encoding: named, to_unicode }
    }

    pub(super) fn has_predefined_encoding(&self) -> bool {
        self.encoding.is_some()
    }

    pub(super) fn has_unicode(&self) -> bool {
        self.to_unicode.is_some()
    }

    pub(super) fn code_len(&self, bytes: &[u8]) -> usize {
        let Some(map) = &self.encoding else { return 1 };
        let mut code = 0u32;
        for (i, b) in bytes.iter().take(4).enumerate() {
            code = (code << 8) | u32::from(*b);
            if map.0.lookup_cid_code(code, (i + 1) as u8).is_some() {
                return i + 1;
            }
        }
        1
    }

    pub(super) fn cid(&self, code: u32) -> u32 {
        let Some(map) = &self.encoding else { return 0 };
        (1..=4).find_map(|len| map.0.lookup_cid_code(code, len)).unwrap_or(0)
    }

    pub(super) fn text(&self, cid: u32) -> Option<String> {
        if cid == 0 {
            return None;
        }
        match self.to_unicode.as_ref()?.0.lookup_bf_string(cid)? {
            BfString::Char(c) => Some(c.to_string()),
            BfString::String(s) => Some(s),
        }
    }
}
