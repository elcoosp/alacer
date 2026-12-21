//! The macOS system menubar (M220, ADR-0241): the [`MenuModel`] mapped
//! onto `muda`'s `NSMenu` items.
//!
//! Compiled only on macOS with the `native-menu` feature
//! (`#[cfg(all(feature = "native-menu", target_os = "macos"))]` in the crate
//! root). On every other OS the model in [`crate::menu`] still builds, and
//! this module does not exist: macOS is where the menubar is the system one,
//! and the later platform milestones (M231 Windows, M265 context menus) own
//! their own native paths.
//!
//! The adapter is deliberately thin. Every item is created from the model
//! with its [`MenuAction::id`] as the `MenuId`, so a click comes back as the
//! same id the keymap binds; the handler maps it through
//! [`MenuAction::from_id`] and sends [`PlatformEvent::Menu`] into the winit
//! loop. The app then dispatches it through the same `MenuDispatcher` the
//! chord path uses.

use std::sync::Arc;

use muda::accelerator::{Key as MudaKey, KeyAccelerator, Modifiers as MudaModifiers, NamedKey};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use winit::event_loop::EventLoopProxy;

use crate::PlatformEvent;
use crate::menu::{MenuAction, MenuEntry, MenuModel, SubmenuModel};

/// A native-menu failure: `muda`'s own error, carried whole.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum NativeMenuError {
    /// The menu tree could not be built.
    #[error("native menu: {0}")]
    Muda(#[from] muda::Error),
}

/// The installed macOS menubar. Keeps the `muda::Menu` alive for the app's
/// lifetime: dropping it would tear the native items down.
pub struct NativeMenu {
    _menu: Menu,
}

impl NativeMenu {
    /// Builds `model` into the system menubar and routes its clicks into
    /// `proxy` as [`PlatformEvent::Menu`].
    ///
    /// The first submenu is the app menu (`About`/`Quit`), installed with
    /// [`Menu::init_for_nsapp`]; the submenu titled `Window` is registered
    /// as the OS's Window menu so macOS owns its placement and standard
    /// behavior. Every item carries its action id, and its accelerator comes
    /// from the same [`MenuAction::chord`] the keymap binds.
    ///
    /// # Errors
    ///
    /// [`NativeMenuError`] when `muda` refuses an item or an append.
    pub fn install(
        model: &MenuModel,
        proxy: EventLoopProxy<PlatformEvent>,
    ) -> Result<Self, NativeMenuError> {
        let menu = Menu::new();
        let mut window_menu = None;
        for submenu_model in model.submenus() {
            let submenu = build_submenu(submenu_model)?;
            menu.append(&submenu)?;
            if submenu_model.title() == "Window" {
                window_menu = Some(submenu);
            }
        }
        // The system menubar: muda installs the first submenu as the app menu
        // and the rest beside it in macOS's own order.
        menu.init_for_nsapp();
        if let Some(window_menu) = &window_menu {
            window_menu.set_as_windows_menu_for_nsapp();
        }

        // The one handler: a native click becomes the same action id the
        // keymap chord carries, then a loop event the app dispatches.
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Some(action) = MenuAction::from_id(event.id.0.as_str()) {
                let _ = proxy.send_event(PlatformEvent::Menu(action));
            }
        })));

        Ok(Self { _menu: menu })
    }
}

/// A native context menu built from the shared [`MenuModel`] (M265,
/// ADR-0248): the same command vocabulary, the same ids and accelerators,
/// flattened into one popup list with a separator between submenus.
///
/// The model half is safe and headless. *Showing* it is the OS call
/// [`muda::ContextMenu::show_context_menu_for_nsview`], which is `unsafe`
/// (it takes a raw `NSView` pointer) and therefore outside this crate's
/// `unsafe_code = "deny"` contract. The app's platform loop owns that call;
/// this stands as the documented native route, the in-app popup the
/// verifiable one. The tradeoff is in ADR-0248.
pub struct NativeContextMenu {
    menu: Menu,
}

impl NativeContextMenu {
    /// Builds the flat native menu from every item in `model`, grouped by
    /// submenu with separators. Every item keeps its [`MenuAction::id`], so a
    /// click routes through the same `MenuEvent` handler the menubar uses.
    ///
    /// # Errors
    ///
    /// [`NativeMenuError`] when `muda` refuses an item or an append.
    pub fn build(model: &MenuModel) -> Result<Self, NativeMenuError> {
        let menu = Menu::new();
        for (index, submenu_model) in model.submenus().iter().enumerate() {
            if index > 0 {
                menu.append(&PredefinedMenuItem::separator())?;
            }
            for entry in submenu_model.entries() {
                match entry {
                    MenuEntry::Separator => {
                        menu.append(&PredefinedMenuItem::separator())?;
                    }
                    MenuEntry::Item(item) => {
                        let action = item.action();
                        let menu_item =
                            MenuItem::with_id(action.id(), action.label(), item.enabled(), None);
                        menu_item.set_key_accelerator(accelerator_of(action))?;
                        menu.append(&menu_item)?;
                    }
                }
            }
        }
        Ok(Self { menu })
    }

    /// The underlying `muda` menu, for the platform loop's presentation.
    #[must_use]
    pub const fn menu(&self) -> &Menu {
        &self.menu
    }
}

/// Builds one submenu: its separator and command rows, in model order.
fn build_submenu(model: &SubmenuModel) -> Result<Submenu, NativeMenuError> {
    let submenu = Submenu::new(model.title(), true);
    for entry in model.entries() {
        match entry {
            MenuEntry::Separator => {
                submenu.append(&PredefinedMenuItem::separator())?;
            }
            MenuEntry::Item(item) => {
                let action = item.action();
                let menu_item =
                    MenuItem::with_id(action.id(), action.label(), item.enabled(), None);
                menu_item.set_key_accelerator(accelerator_of(action))?;
                submenu.append(&menu_item)?;
            }
        }
    }
    Ok(submenu)
}

/// The native accelerator for `action`'s chord, when it has one.
fn accelerator_of(action: MenuAction) -> Option<KeyAccelerator> {
    let chord = action.chord()?;
    let key = muda_key(*chord.key())?;
    let modifiers = chord.modifiers();
    let mut native = MudaModifiers::empty();
    native.set(MudaModifiers::SHIFT, modifiers.shift);
    native.set(MudaModifiers::CONTROL, modifiers.control);
    native.set(MudaModifiers::ALT, modifiers.alt);
    native.set(MudaModifiers::META, modifiers.meta);
    Some(KeyAccelerator::new(native, key))
}

/// Maps the framework's logical key onto `muda`'s accelerator key.
fn muda_key(key: alacer_core::events::Key) -> Option<MudaKey> {
    use alacer_core::events::Key;

    Some(match key {
        Key::Char(ch) => MudaKey::Character(ch.to_string()),
        Key::Enter => MudaKey::Named(NamedKey::Enter),
        Key::Backspace => MudaKey::Named(NamedKey::Backspace),
        Key::Delete => MudaKey::Named(NamedKey::Delete),
        Key::Tab => MudaKey::Named(NamedKey::Tab),
        Key::Space => MudaKey::Character(" ".to_string()),
        Key::Escape => MudaKey::Named(NamedKey::Escape),
        Key::ArrowLeft => MudaKey::Named(NamedKey::ArrowLeft),
        Key::ArrowRight => MudaKey::Named(NamedKey::ArrowRight),
        Key::ArrowUp => MudaKey::Named(NamedKey::ArrowUp),
        Key::ArrowDown => MudaKey::Named(NamedKey::ArrowDown),
        Key::Home => MudaKey::Named(NamedKey::Home),
        Key::End => MudaKey::Named(NamedKey::End),
        Key::ContextMenu => MudaKey::Named(NamedKey::ContextMenu),
        Key::Unknown => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::accelerator_of;
    use crate::menu::MenuAction;

    #[test]
    fn every_chorded_action_has_a_native_accelerator() {
        for action in MenuAction::ALL.iter().copied() {
            assert_eq!(
                action.chord().is_some(),
                accelerator_of(action).is_some(),
                "{}: the native accelerator follows the shared chord",
                action.id()
            );
        }
    }
}
