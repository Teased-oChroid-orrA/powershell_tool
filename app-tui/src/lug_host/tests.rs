//! The Lug Analysis page's host tests: the generic `page_host::Bridge` over a real `LugSession`.

#[test]
fn the_page_assets_are_built_in_and_forbid_the_network() {
    crate::html_kit::assets::check_page(super::ui::asset, "Lug Analysis");
    assert!(super::ui::asset("view.js").is_some() && super::ui::asset("panes.js").is_some());
}
