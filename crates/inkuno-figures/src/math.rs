//! The font the LaTeX formulas are set in: STIX Two Math, embedded in `latex-rust`, unless the
//! user chose another installed family whose OpenType `MATH` table lets it set formulas. A choice
//! that is missing or cannot set formulas falls back to STIX Two Math.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

use latex_rust::{MathFont, ttf_parser};
use resvg::usvg::fontdb::{self, Database, Family, Query, Stretch, Style, Weight};

/// The formula face when none is chosen, and the fallback of a choice that cannot be used.
pub const STIX_TWO_MATH: &str = "STIX Two Math";

/// The family chosen in the settings; empty: STIX Two Math.
static CHOSEN: RwLock<String> = RwLock::new(String::new());

/// The embedded face, parsed once.
static STIX: LazyLock<Option<MathFont>> = LazyLock::new(|| MathFont::stix_two_math().ok());

/// The faces of the families chosen so far, by name (`None`: unusable). Each is parsed once; its
/// bytes are leaked, since a font parsed from bytes must live as long as the app: a few megabytes
/// per family ever chosen.
static LOADED: LazyLock<Mutex<HashMap<String, Option<&'static MathFont>>>> =
    LazyLock::new(Default::default);

/// The names `math_font_names` listed, with the font database they were read from.
type Names = Option<(Arc<Database>, Vec<String>)>;

/// The list is reused while `svg::fonts` returns that same database (it is rebuilt after
/// `register_fonts`).
static NAMES: LazyLock<Mutex<Names>> = LazyLock::new(Default::default);

/// Forgets what depends on the registered fonts: the failed loads (a family that was missing
/// before the fonts were registered gets another try) and the cached names. The good faces stay
/// cached, leaked once. Called by `svg::register_fonts` after it drops the database.
pub(crate) fn forget_font_dependent_state() {
    LOADED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|_, found| found.is_some());
    *NAMES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Chooses the family the formulas are set in; empty, or STIX Two Math, restores the default.
/// Formulas drawn from now on use it. A caller that keeps drawn formulas must draw them again
/// once the choice changes (its cache key includes `math_font`).
pub fn set_math_font(family: &str) {
    *CHOSEN.write().unwrap_or_else(|e| e.into_inner()) = family.trim().to_string();
}

/// The family the formulas are set in, as `set_math_font` stored it: empty for the default.
pub fn math_font() -> String {
    CHOSEN.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The families the formulas can be set in: STIX Two Math first, then the installed families
/// whose regular face has a `MATH` table, sorted by name.
pub fn math_font_names() -> Vec<String> {
    let db = crate::svg::fonts();
    {
        let cache = NAMES.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_db, names)) = cache.as_ref()
            && Arc::ptr_eq(cached_db, &db)
        {
            return names.clone();
        }
    }
    let names = list_math_families(&db);
    *NAMES.lock().unwrap_or_else(|e| e.into_inner()) = Some((db, names.clone()));
    names
}

/// The list `math_font_names` returns, read from `db`.
fn list_math_families(db: &Database) -> Vec<String> {
    let mut names = BTreeSet::new();
    for face in db.faces() {
        // The regular face is the one `load` reads: a family without it cannot set formulas.
        if face.weight != Weight::NORMAL || face.style != Style::Normal || face.index != 0 {
            continue;
        }
        if let Some((name, _)) = face.families.first()
            && has_math(db, face.id)
        {
            names.insert(name.clone());
        }
    }
    names.remove(STIX_TWO_MATH);
    let mut out = vec![STIX_TWO_MATH.to_string()];
    out.extend(names);
    out
}

/// The face the formulas are set in now, with the choice `math_font` returns.
pub fn math_face() -> Option<&'static MathFont> {
    face_of(&math_font())
}

/// The face `chosen` names when it can set formulas, else STIX Two Math. `None` only if the
/// embedded face itself cannot be parsed.
fn face_of(chosen: &str) -> Option<&'static MathFont> {
    if chosen.is_empty() || chosen == STIX_TWO_MATH {
        return stix();
    }
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    let found = *loaded
        .entry(chosen.to_string())
        .or_insert_with(|| load(chosen));
    found.or_else(stix)
}

fn stix() -> Option<&'static MathFont> {
    STIX.as_ref()
}

/// The regular face of `family`, when it has a `MATH` table. `None` when it is missing or unusable.
fn load(family: &str) -> Option<&'static MathFont> {
    let db = crate::svg::fonts();
    let id = db.query(&Query {
        families: &[Family::Name(family)],
        weight: Weight::NORMAL,
        stretch: Stretch::Normal,
        style: Style::Normal,
    })?;
    // `MathFont::from_bytes` reads face 0 only, so a face of a collection at another index is no use.
    let bytes = db.with_face_data(id, |data, index| (index == 0).then(|| data.to_vec()))??;
    if !math_table(&bytes, 0) {
        return None;
    }
    let font = MathFont::from_bytes(Box::leak(bytes.into_boxed_slice())).ok()?;
    Some(Box::leak(Box::new(font)))
}

fn has_math(db: &Database, id: fontdb::ID) -> bool {
    db.with_face_data(id, math_table).unwrap_or(false)
}

/// Whether the font in `data` (face `index`) has an OpenType `MATH` table.
fn math_table(data: &[u8], index: u32) -> bool {
    ttf_parser::Face::parse(data, index).is_ok_and(|face| face.tables().math.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figure::latex;

    #[test]
    fn forgetting_font_state_keeps_good_faces_and_retries_failures() {
        let good = stix();
        LOADED.lock().unwrap().insert("zz-test-good".into(), good);
        LOADED.lock().unwrap().insert("zz-test-failed".into(), None);
        forget_font_dependent_state();
        let loaded = LOADED.lock().unwrap();
        assert!(loaded.contains_key("zz-test-good"));
        assert!(!loaded.contains_key("zz-test-failed"));
    }

    #[test]
    fn the_name_list_is_reused_until_the_database_changes() {
        let first = math_font_names();
        assert_eq!(math_font_names(), first);
        forget_font_dependent_state();
        assert_eq!(math_font_names(), first);
    }

    #[test]
    fn a_missing_or_plain_family_falls_back_to_stix() {
        let stix_face = stix().expect("STIX Two Math is embedded");
        // Not installed, and installed without a MATH table (the test database holds Inter).
        for name in ["No Such Math Font", "Inter", ""] {
            let face = face_of(name).expect("a face");
            assert!(std::ptr::eq(face, stix_face), "{name:?} falls back to STIX");
        }
        assert!(std::ptr::eq(face_of(STIX_TWO_MATH).unwrap(), stix_face));
    }

    #[test]
    fn the_choice_is_stored_trimmed_and_formulas_still_draw() {
        set_math_font("  No Such Math Font ");
        assert_eq!(math_font(), "No Such Math Font");
        // A choice that cannot set formulas draws them in STIX Two Math, as before.
        assert!(latex(r"\frac{1}{2}", true, [0; 3], 16.).is_some());
        set_math_font("");
        assert_eq!(math_font(), "");
    }

    #[test]
    fn only_a_font_with_a_math_table_can_set_formulas() {
        // STIX Two Math has the table; Inter, a text face, does not.
        assert!(math_table(latex_rust::STIX_TWO_MATH_OTF, 0));
        let inter = include_bytes!("../../inkuno-ui/assets/fonts/Inter-Regular.otf");
        assert!(!math_table(inter, 0));
        assert!(!math_table(b"not a font", 0));
    }

    #[test]
    fn the_list_starts_with_stix_and_only_lists_math_families() {
        let names = math_font_names();
        assert_eq!(names[0], STIX_TWO_MATH);
        assert!(!names.iter().any(|n| n == "Inter" || n == "JetBrains Mono"));
        assert!(names[1..].windows(2).all(|pair| pair[0] < pair[1]));
    }
}
