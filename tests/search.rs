use dynamicbar_native_preview::search::Query;

#[test]
fn common_latin_accents_and_decomposed_text_match_without_changing_enye() {
    assert!(Query::new("garcia MUSICA").matches("Música para García"));
    assert!(Query::new("GARCÍA").matches("Garci\u{301}a"));
    assert!(Query::new("pinguino cafe").matches("Pingüino · CAFÉ"));
    assert!(Query::new("año").matches("an\u{303}o"));
    assert!(!Query::new("ano").matches("año"));
    assert!(!Query::new("año").matches("ano"));
}

#[test]
fn all_terms_are_required_and_non_latin_content_remains_searchable() {
    assert!(Query::new(" \n ").is_empty());
    assert!(Query::new("").matches(""));
    assert!(Query::new("世界 🎵").matches("Hola 世界 🎵"));
    assert!(Query::new("ПРИВЕТ").matches("Привет"));
    assert!(!Query::new("garcia archivo").matches("García sin ese contenido"));
}

#[cfg(windows)]
#[test]
fn windows_normalizes_equivalent_extended_latin_spellings() {
    assert!(Query::new("cesky").matches("Český"));
    assert!(Query::new("český").matches("c\u{30c}esky\u{301}"));
    assert!(Query::new("c\u{30c}esky\u{301}").matches("Český"));
}
