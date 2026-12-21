#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M292 exit criteria (ADR-0222): per-widget API docs.
//!
//! Every element the default registry knows maps to a widget type whose
//! `pub struct` doc comment must carry three sections: a `rust` example
//! fence, an "Accessibility" section, and a "Keyboard" section. The suite
//! scans the widget sources as text (the docs are what ships to docs.rs,
//! so the text is the artifact under test) and then checks the
//! doctest-coverage ratchet holds a floor at least as large as the number
//! of distinct widget types documented.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use alacer_widgets::default_registry;

/// `(registry element, widget type, source file)` for every element
/// `default_registry` registers. Landmark words share one type; container
/// words share one file.
const WIDGETS: &[(&str, &str, &str)] = &[
    ("label", "Label", "label.rs"),
    ("button", "Button", "button.rs"),
    ("column", "Column", "column.rs"),
    ("row", "Row", "column.rs"),
    ("spacer", "Spacer", "column.rs"),
    ("panel", "Panel", "panel.rs"),
    ("list", "List", "list.rs"),
    ("checkbox", "Checkbox", "checkbox.rs"),
    ("text_input", "TextInput", "text_input.rs"),
    ("table", "Table", "table.rs"),
    ("table_row", "TableRow", "table.rs"),
    ("table_cell", "TableCell", "table.rs"),
    ("column_header", "ColumnHeader", "table.rs"),
    ("slider", "Slider", "slider.rs"),
    ("progress", "Progress", "progress.rs"),
    ("meter", "Meter", "meter.rs"),
    ("canvas", "Canvas", "canvas.rs"),
    ("radio", "Radio", "radio.rs"),
    ("radio_group", "RadioGroup", "radio.rs"),
    ("link", "Link", "link.rs"),
    ("heading", "Heading", "heading.rs"),
    ("tab", "Tab", "tab.rs"),
    ("tab_list", "TabList", "tab.rs"),
    ("spin_button", "SpinButton", "spin_button.rs"),
    ("toolbar", "Toolbar", "toolbar.rs"),
    ("switch", "Switch", "switch.rs"),
    ("tab_panel", "TabPanel", "tab_panel.rs"),
    ("dialog", "Dialog", "dialog.rs"),
    ("tree", "Tree", "tree.rs"),
    ("tree_item", "TreeItem", "tree.rs"),
    ("tooltip", "Tooltip", "tooltip.rs"),
    ("menu_bar", "MenuBar", "menu.rs"),
    ("menu", "Menu", "menu.rs"),
    ("menu_item", "MenuItem", "menu.rs"),
    ("image", "Image", "image.rs"),
    ("banner", "Landmark", "landmark.rs"),
    ("navigation", "Landmark", "landmark.rs"),
    ("main", "Landmark", "landmark.rs"),
    ("content_info", "Landmark", "landmark.rs"),
    ("complementary", "Landmark", "landmark.rs"),
    ("form", "Landmark", "landmark.rs"),
    ("region", "Landmark", "landmark.rs"),
    ("search", "Landmark", "landmark.rs"),
];

fn widgets_src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../alacer-widgets/src")
}

fn read(file: &str) -> String {
    let path = widgets_src().join(file);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The doc-comment block attached to `pub struct {type_name}`: the
/// contiguous `///` run above the declaration, with intervening
/// attributes skipped.
fn doc_block(source: &str, type_name: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let marker = format!("pub struct {type_name} ");
    let index = lines
        .iter()
        .position(|line| line.trim_start().starts_with(&marker))
        .unwrap_or_else(|| panic!("`{marker}` not found"));
    let end = (0..index)
        .rev()
        .find(|&line| lines[line].trim_start().starts_with("///"))
        .unwrap_or_else(|| panic!("{type_name} has no doc comment"));
    for line in &lines[end + 1..index] {
        assert!(
            !line.trim().is_empty(),
            "{type_name}'s doc block is separated from the struct by a blank line"
        );
    }
    let mut start = end;
    while start > 0 && lines[start - 1].trim_start().starts_with("///") {
        start -= 1;
    }
    lines[start..=end].join("\n")
}

#[test]
fn every_registry_element_maps_to_a_widget() {
    let registry = default_registry();
    for &(element, _, _) in WIDGETS {
        assert!(
            registry.contains(element),
            "`{element}` is a default-registry element"
        );
    }
}

#[test]
fn every_widget_type_doc_carries_example_accessibility_and_keyboard() {
    let mut cache: std::collections::BTreeMap<&str, String> = std::collections::BTreeMap::new();
    for &(element, type_name, file) in WIDGETS {
        let source = cache.entry(file).or_insert_with(|| read(file));
        let block = doc_block(source, type_name);
        assert!(
            block.contains("```rust"),
            "`{element}` ({type_name}, {file}) has no ```rust example"
        );
        assert!(
            block.contains("Accessibility"),
            "`{element}` ({type_name}, {file}) has no Accessibility section"
        );
        assert!(
            block.contains("Keyboard"),
            "`{element}` ({type_name}, {file}) has no Keyboard section"
        );
    }
}

#[test]
fn the_coverage_floor_is_at_least_the_documented_widgets() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/production/doctest-coverage.json");
    let document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let floor = document["crates"]["alacer-widgets"]["floor"]
        .as_u64()
        .unwrap();
    let types: BTreeSet<&str> = WIDGETS.iter().map(|&(_, type_name, _)| type_name).collect();
    assert!(
        floor >= types.len() as u64,
        "the alacer-widgets doctest floor {floor} is below the {} documented widget types",
        types.len()
    );
}
