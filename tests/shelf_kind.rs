use dynamicbar_native_preview::shelf::{Item, Kind, View, visible_items_with_kind};
#[test]
fn type_filters_compose_with_search_and_reminder_views() {
    let accented = Item::text("Música para García").unwrap();
    assert!(accented.matches_query("musica GARCIA"));
    assert_eq!(
        visible_items_with_kind(&[accented], View::All, "garcia", 150, Some(Kind::Text)).len(),
        1
    );
    let mut note = Item::text("review tomorrow").unwrap();
    note.reminder = Some(100);
    let mut link = Item::text("https://example.test/review").unwrap();
    link.reminder = Some(200);
    let file = Item::file(std::env::temp_dir().join("review.pdf")).unwrap();
    let items = vec![note, link, file];
    assert_eq!(
        visible_items_with_kind(&items, View::All, "review", 150, None).len(),
        3
    );
    assert_eq!(
        visible_items_with_kind(&items, View::All, "REVIEW", 150, Some(Kind::File)).len(),
        1
    );
    assert_eq!(
        visible_items_with_kind(&items, View::Pending, "", 150, Some(Kind::Text)).len(),
        1
    );
    assert!(visible_items_with_kind(&items, View::Pending, "", 150, Some(Kind::Link)).is_empty());
    assert_eq!(
        visible_items_with_kind(&items, View::Scheduled, "", 150, Some(Kind::Link)).len(),
        1
    );
    assert!(
        visible_items_with_kind(&items, View::All, "missing", 150, Some(Kind::File)).is_empty()
    );
    assert_eq!(items.len(), 3);
}
