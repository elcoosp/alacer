#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M266 exit-criteria integration tests (§11.1, ADR-0228): the combo-box
//! tier — the opener that holds a choice, the popup it opens, and the
//! options inside it; and the auto-complete field that filters its
//! suggestions as the user types.
//!
//! Through M265 the vocabulary had the list that scrolls
//! ([`List`](alacer_widgets::List), a scroll area), the menu that fires
//! commands (M137, ADR-0141), and the text field that names its
//! suggestion contract (M111, ADR-0115) — but no word for *picking one of
//! a set*, and no widget behind the field's contract. An app wiring a
//! picker reached for a button wearing a label (a button fires an action;
//! a combo box holds a choice), for a field with no set to pick from, or
//! for a bare list that scrolls but chooses nothing. [`Role::ComboBox`],
//! [`Role::ListBox`] and [`Role::Option`] carry the words AccessKit's own
//! `ComboBox`, `ListBox` and `ListBoxOption` roles spell.
//!
//! The a11y pattern is the combobox/listbox one: the opener carries the
//! expanded state (M110) and the `listbox` has-popup target (M115); the
//! popup carries the set's span (M119); the options carry their pick
//! (M108) and place (M119). The active option is the keyboard's stand,
//! exposed through [`ComboHandle::active_index`]: the model has no
//! `aria-activedescendant` word (the frozen extension contract, M188,
//! ADR-0193), so the focus stays on the opener.
//!
//! Every test runs the real pipeline (A4) through the harness: the a11y
//! tree is the only official query API (ADR-10).

use alacer_core::NodeId;
use alacer_core::events::{Key, KeyEvent, KeyState, Modifiers};
use alacer_core::passes::TreeNode;
use alacer_core::widget::{AutoCompleteKind, HasPopupKind, Role};
use alacer_testing::TestHarness;
use alacer_widgets::{
    AutoComplete, BoxedWidget as _, Column, ComboBox, ComboHandle, Label, ListBox, OptionItem,
    TextInput,
};

/// The first node in the snapshot whose role and name match.
fn node(harness: &TestHarness, role: Role, name: &str) -> Option<TreeNode> {
    harness
        .pipeline()
        .a11y_snapshot()
        .and_then(|tree| tree.find(role, name).cloned())
}

/// Mounts the popup a control opens: the named list box and one option per
/// option in the shared state (the app's wiring, never the control's).
fn mount_popup(
    harness: &mut TestHarness,
    parent: NodeId,
    name: &str,
    handle: &ComboHandle,
) -> NodeId {
    let list = harness.add_child(parent, ListBox::new(name, handle.clone()).boxed());
    for index in 0..handle.options().len() {
        let _ = harness.add_child(list, OptionItem::new(handle.clone(), index).boxed());
    }
    harness.settle();
    list
}

/// Takes the popup down (the presence rule: the app mounts it exactly while
/// it is up).
fn unmount(harness: &mut TestHarness, id: NodeId) {
    harness.pipeline_mut().arena_mut().remove_subtree(id);
    harness.settle();
}

#[test]
fn m266_the_combobox_words_land_in_the_a11y_snapshot() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(420.0, 320.0);
    let combo = ComboBox::new("Fruit")
        .options(["Apple", "Banana", "Cherry"])
        .selected(1);
    let handle = combo.handle();
    let root = harness.mount(Column::new().gap(4.0).boxed());
    let combo_id = harness.add_child(root, combo.boxed());
    harness.settle();
    let _popup = mount_popup(&mut harness, combo_id, "Fruit options", &handle);

    // The opener carries the combobox word, the expanded state and the
    // listbox target; the chosen value is the value word.
    let opener = node(&harness, Role::ComboBox, "Fruit").expect("the opener rides the tree");
    assert_eq!(opener.role, Role::ComboBox, "AccessKit's own combobox word");
    assert_eq!(opener.expanded, Some(false), "the popup is down");
    assert_eq!(opener.has_popup, Some(HasPopupKind::Listbox));
    assert_eq!(opener.value.as_deref(), Some("Banana"));

    // The popup carries the listbox word and the set's span.
    let popup = node(&harness, Role::ListBox, "Fruit options").expect("the popup rides the opener");
    assert_eq!(popup.role, Role::ListBox, "AccessKit's own list-box word");
    assert_eq!(popup.size_of_set, Some(3));

    // The options carry their pick and their place: exactly one picked,
    // the places zero-based in tree order.
    let options_query = harness.query(Role::Option);
    let options = options_query.all();
    assert_eq!(options.len(), 3);
    assert_eq!(options[0].selected, Some(false));
    assert_eq!(options[1].selected, Some(true), "the pick is the one");
    assert_eq!(options[2].selected, Some(false));
    assert_eq!(
        options
            .iter()
            .map(|option| option.position_in_set)
            .collect::<Vec<_>>(),
        vec![Some(0), Some(1), Some(2)]
    );
    harness.assert_all_named();
}

#[test]
fn m266_opening_sets_expanded_and_arrows_move_the_active_option() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(420.0, 320.0);
    let combo = ComboBox::new("Fruit").options(["Apple", "Banana", "Cherry"]);
    let handle = combo.handle();
    let root = harness.mount(Column::new().boxed());
    let combo_id = harness.add_child(root, combo.boxed());
    harness.settle();
    let popup = mount_popup(&mut harness, combo_id, "Fruit options", &handle);

    // The walk lands the opener (the popup's members are not focusable:
    // the active-descendant pattern keeps the focus on the control).
    harness.press_key(Key::Tab);
    assert_eq!(harness.pipeline().focus(), Some(combo_id));

    // Alt+Down opens; the first option is the active stand.
    harness.key(&KeyEvent {
        key: Key::ArrowDown,
        state: KeyState::Pressed,
        modifiers: Modifiers {
            alt: true,
            ..Modifiers::default()
        },
        text: None,
    });
    assert!(handle.is_expanded());
    assert_eq!(handle.active_index(), Some(0));
    assert_eq!(
        node(&harness, Role::ComboBox, "Fruit")
            .expect("the opener")
            .expanded,
        Some(true),
        "the tree says the popup is up"
    );

    // Down/Up walk the visible set; Home/End name the edges.
    harness.press_key(Key::ArrowDown);
    assert_eq!(handle.active_index(), Some(1));
    harness.press_key(Key::ArrowDown);
    assert_eq!(handle.active_index(), Some(2));
    harness.press_key(Key::ArrowDown);
    assert_eq!(handle.active_index(), Some(2), "the walk clamps at the end");
    harness.press_key(Key::ArrowUp);
    assert_eq!(handle.active_index(), Some(1));
    harness.press_key(Key::End);
    assert_eq!(handle.active_index(), Some(2));
    harness.press_key(Key::Home);
    assert_eq!(handle.active_index(), Some(0));

    // Alt+Up closes.
    harness.key(&KeyEvent {
        key: Key::ArrowUp,
        state: KeyState::Pressed,
        modifiers: Modifiers {
            alt: true,
            ..Modifiers::default()
        },
        text: None,
    });
    assert!(!handle.is_expanded());

    // Presence is the app's wiring: the popup is mounted while it is up
    // and gone when it is down.
    harness.press_key(Key::ArrowDown);
    assert!(handle.is_expanded());
    unmount(&mut harness, popup);
    assert!(node(&harness, Role::ListBox, "Fruit options").is_none());
    harness.assert_all_named();
}

#[test]
fn m266_enter_commits_and_updates_the_value() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(420.0, 320.0);
    let combo = ComboBox::new("Fruit").options(["Apple", "Banana", "Cherry"]);
    let handle = combo.handle();
    let root = harness.mount(Column::new().boxed());
    let combo_id = harness.add_child(root, combo.boxed());
    harness.settle();
    let _popup = mount_popup(&mut harness, combo_id, "Fruit options", &handle);
    harness.press_key(Key::Tab);

    // Open, walk to the second option, commit.
    harness.press_key(Key::ArrowDown);
    harness.press_key(Key::ArrowDown);
    assert_eq!(handle.active_value().as_deref(), Some("Banana"));
    harness.press_key(Key::Enter);
    assert!(!handle.is_expanded(), "the commit closes");
    assert_eq!(handle.selected_value().as_deref(), Some("Banana"));

    // The value word moved on the opener, and the options re-announced:
    // the second option is the pick now.
    let opener = node(&harness, Role::ComboBox, "Fruit").expect("the opener");
    assert_eq!(opener.value.as_deref(), Some("Banana"));
    assert_eq!(opener.expanded, Some(false));
    let options_query = harness.query(Role::Option);
    let options = options_query.all();
    assert_eq!(options[1].selected, Some(true));
    assert_eq!(options[0].selected, Some(false));
    harness.assert_all_named();
}

#[test]
fn m266_escape_closes_without_committing() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(420.0, 320.0);
    let combo = ComboBox::new("Fruit")
        .options(["Apple", "Banana", "Cherry"])
        .selected(0);
    let handle = combo.handle();
    let root = harness.mount(Column::new().boxed());
    let _combo_id = harness.add_child(root, combo.boxed());
    harness.settle();
    harness.press_key(Key::Tab);

    harness.press_key(Key::ArrowDown);
    harness.press_key(Key::ArrowDown);
    assert_eq!(handle.active_index(), Some(1));
    harness.press_key(Key::Escape);
    assert!(!handle.is_expanded(), "Escape closes");
    assert_eq!(
        handle.selected_value().as_deref(),
        Some("Apple"),
        "the active stand never commits"
    );
    assert_eq!(
        node(&harness, Role::ComboBox, "Fruit")
            .expect("the opener")
            .value
            .as_deref(),
        Some("Apple")
    );
    harness.assert_all_named();
}

#[test]
fn m266_type_ahead_selects_by_prefix() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(420.0, 320.0);
    let combo = ComboBox::new("Fruit").options(["Apple", "Banana", "Blueberry", "Cherry"]);
    let handle = combo.handle();
    let root = harness.mount(Column::new().boxed());
    let _combo_id = harness.add_child(root, combo.boxed());
    harness.settle();
    harness.press_key(Key::Tab);

    // One character lands the first prefix match and opens the popup.
    harness.key(&KeyEvent::char('b'));
    assert_eq!(handle.active_value().as_deref(), Some("Banana"));
    assert!(handle.is_expanded(), "type-ahead opens");

    // A longer prefix narrows: "bl" is Blueberry.
    harness.key(&KeyEvent::char('l'));
    assert_eq!(handle.active_value().as_deref(), Some("Blueberry"));

    // A prefix that matches nothing falls back to the last character
    // alone: "blb" has no match, "b" is Banana again.
    harness.key(&KeyEvent::char('b'));
    assert_eq!(handle.active_value().as_deref(), Some("Banana"));

    // Space commits the active option (the open popup's activation key).
    harness.press_key(Key::Space);
    assert_eq!(handle.selected_value().as_deref(), Some("Banana"));
    assert!(!handle.is_expanded());
    harness.assert_all_named();
}

#[test]
fn m266_the_auto_complete_filters_as_you_type() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(420.0, 320.0);
    let field = AutoComplete::new("City").suggestions(["Paris", "Prague", "Oslo"]);
    let handle = field.handle();
    let root = harness.mount(Column::new().gap(4.0).boxed());
    let field_id = harness.add_child(root, field.boxed());
    harness.settle();
    let _popup = mount_popup(&mut harness, field_id, "City suggestions", &handle);
    harness.press_key(Key::Tab);

    // The field carries the editable combobox contract: the list
    // auto-complete word, the listbox target, the expanded state.
    let field_node = node(&harness, Role::ComboBox, "City").expect("the field rides the tree");
    assert_eq!(field_node.auto_complete, Some(AutoCompleteKind::List));
    assert_eq!(field_node.has_popup, Some(HasPopupKind::Listbox));
    assert_eq!(field_node.expanded, Some(false));

    // Typing narrows the visible set and opens the popup.
    harness.type_text("pr");
    assert_eq!(field_node_value(&harness), "pr");
    assert_eq!(
        handle.visible_indices(),
        vec![1],
        "Prague is the one carrying 'pr'"
    );
    assert_eq!(
        node(&harness, Role::ListBox, "City suggestions")
            .expect("the popup")
            .size_of_set,
        Some(1)
    );
    assert_eq!(
        node(&harness, Role::ComboBox, "City")
            .expect("the field")
            .expanded,
        Some(true)
    );

    // The option in the visible set carries its place; the filtered-out
    // options keep the honest absence.
    let options_query = harness.query(Role::Option);
    let options = options_query.all();
    assert_eq!(options[1].position_in_set, Some(0));
    assert_eq!(options[1].label, "Prague");
    assert_eq!(options[0].position_in_set, None);
    assert_eq!(options[0].selected, None);

    // Arrow to the suggestion, Enter commits it into the field.
    harness.press_key(Key::ArrowDown);
    harness.press_key(Key::Enter);
    assert_eq!(field_node_value(&harness), "Prague");
    assert!(!handle.is_expanded(), "the commit closes the popup");
    harness.assert_all_named();
}

#[test]
fn m266_auto_complete_escape_closes_without_committing() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(420.0, 320.0);
    let field = AutoComplete::new("City").suggestions(["Paris", "Prague"]);
    let handle = field.handle();
    let root = harness.mount(Column::new().boxed());
    let _field_id = harness.add_child(root, field.boxed());
    harness.settle();
    harness.press_key(Key::Tab);

    harness.type_text("pa");
    assert!(handle.is_expanded());
    harness.press_key(Key::Escape);
    assert!(!handle.is_expanded(), "Escape closes");
    assert_eq!(field_node_value(&harness), "pa", "the text is not a commit");
    harness.assert_all_named();
}

#[test]
fn m266_the_neighbours_keep_their_words() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(420.0, 320.0);
    let root = harness.mount(Column::new().gap(4.0).boxed());
    let combo = ComboBox::new("Fruit").options(["Apple"]);
    let handle = combo.handle();
    let combo_id = harness.add_child(root, combo.boxed());
    let _ = harness.add_child(root, Label::new("Pick a fruit").boxed());
    let _ = harness.add_child(root, TextInput::new("Note").boxed());
    harness.settle();
    let _popup = mount_popup(&mut harness, combo_id, "Fruit options", &handle);

    // One word per node: the tier grows three roles and munges no
    // neighbour's.
    assert_eq!(harness.query(Role::ComboBox).count(), 1);
    assert_eq!(harness.query(Role::ListBox).count(), 1);
    assert_eq!(harness.query(Role::Option).count(), 1);
    assert_eq!(harness.query(Role::TextInput).count(), 1);
    assert_eq!(harness.query(Role::Label).named("Pick a fruit").count(), 1);
    harness.assert_all_named();
}

/// The typed text the a11y tree carries on the auto-complete field.
fn field_node_value(harness: &TestHarness) -> String {
    node(harness, Role::ComboBox, "City")
        .and_then(|field| field.value)
        .unwrap_or_default()
}
