#![allow(deprecated)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The localization seam driven from the consumer side (M245, ADR-0200):
//! one [`MessageCatalog`] with three messages in two locales, a plural
//! among them, and the locale fallback chain doing its work.
//!
//! The window starts in English (`en-US`) and the *Switch to French* button
//! moves it to `fr-CA` — a tag the catalog has no entry for: the lookup walks
//! `fr-ca → fr → en`, so the French templates (written under `fr`) answer
//! while the greeting's `{name}` and the item count keep interpolating. The
//! *Add item* button grows the plural count through the same signal, and the
//! plural rules the assembly installed (ICU's CLDR data) pick the form:
//! English has `one`/`other`, French has `one` at zero too.
//!
//! ```sh
//! cargo run -p alacer --example localized
//! ```
//!
//! `ALACER_SOFTWARE=1` forces the softbuffer path.

use alacer::pipeline_default;
use alacer::platform::BackendPreference;
use alacer::widgets::{BoxedWidget as _, Button, Column, Label};
use alacer_core::Change;
use alacer_core::NodeId;
use alacer_core::flux::RenderBinding;
use alacer_core::l10n::{Arguments, Locale, MessageCatalog};
use alacer_core::passes::PassPipeline;
use reactive_graph::signal::RwSignal;
use reactive_graph::traits::{GetUntracked as _, Set as _};

fn main() {
    let mut pipeline = pipeline_default();
    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());

    let english = Locale::parse("en-US").expect("a literal tag");
    let french = Locale::parse("fr-CA").expect("a literal tag");
    let catalog = catalog(&english, &french);

    // One signal drives all three labels: (is French, item count).
    let state = pipeline.flux().signal((false, 1_i32));
    bind_labels(&mut pipeline, root, state, &catalog, &english, &french);

    let _ = pipeline.add_child(
        root,
        Button::new("Switch locale")
            .on_click(move || {
                alacer_core::flux::Flux::batch_of(|| {
                    let (is_french, count) = state.try_get_untracked().unwrap_or((false, 1));
                    state.set((!is_french, count));
                });
            })
            .boxed(),
    );
    let _ = pipeline.add_child(
        root,
        Button::new("Add item")
            .on_click(move || {
                alacer_core::flux::Flux::batch_of(|| {
                    let (is_french, count) = state.try_get_untracked().unwrap_or((false, 1));
                    state.set((is_french, count + 1));
                });
            })
            .boxed(),
    );

    if let Err(error) = alacer::run_window(
        pipeline,
        "Alacer localization",
        (420.0, 260.0),
        backend_choice(),
    ) {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}

/// Mounts the three localized labels and binds each to the shared state.
fn bind_labels(
    pipeline: &mut PassPipeline,
    root: NodeId,
    state: RwSignal<(bool, i32)>,
    catalog: &MessageCatalog,
    english: &Locale,
    french: &Locale,
) {
    let greeting_binding = RenderBinding::new(String::new());
    let items_binding = RenderBinding::new(String::new());
    let farewell_binding = RenderBinding::new(String::new());

    let greeting = pipeline.add_child(
        root,
        Label::bound(greeting_binding.clone())
            .font_size(24.0)
            .boxed(),
    );
    let items = pipeline.add_child(root, Label::bound(items_binding.clone()).boxed());
    let farewell = pipeline.add_child(root, Label::bound(farewell_binding.clone()).boxed());

    let mask = Change::LAYOUT.union(Change::PAINT);

    let greeting_catalog = catalog.clone();
    let greeting_english = english.clone();
    let greeting_french = french.clone();
    pipeline.flux_mut().bind_value(
        state,
        greeting,
        &greeting_binding,
        mask,
        move |(is_french, _): &(bool, i32)| {
            let locale = if *is_french {
                &greeting_french
            } else {
                &greeting_english
            };
            greeting_catalog
                .format(locale, "greeting", &Arguments::new().text("name", "Ada"))
                .text()
                .to_string()
        },
    );

    let items_catalog = catalog.clone();
    let items_english = english.clone();
    let items_french = french.clone();
    pipeline.flux_mut().bind_value(
        state,
        items,
        &items_binding,
        mask,
        move |(is_french, count): &(bool, i32)| {
            let locale = if *is_french {
                &items_french
            } else {
                &items_english
            };
            items_catalog
                .format(
                    locale,
                    "items",
                    &Arguments::new().number("count", f64::from(*count)),
                )
                .text()
                .to_string()
        },
    );

    let farewell_catalog = catalog.clone();
    let farewell_english = english.clone();
    let farewell_french = french.clone();
    pipeline.flux_mut().bind_value(
        state,
        farewell,
        &farewell_binding,
        mask,
        move |(is_french, _): &(bool, i32)| {
            let locale = if *is_french {
                &farewell_french
            } else {
                &farewell_english
            };
            farewell_catalog
                .format(locale, "farewell", &Arguments::new())
                .text()
                .to_string()
        },
    );
}

/// Three messages in two locales. French is catalogued under `fr` only, so a
/// `fr-CA` reader reaches it through the fallback chain.
fn catalog(english: &Locale, french: &Locale) -> MessageCatalog {
    MessageCatalog::new()
        .with("greeting", english.clone(), "Hello, {name}!")
        .with("greeting", french.clone(), "Bonjour, {name} !")
        .with(
            "items",
            english.clone(),
            "{count, plural, one {# item in the cart} other {# items in the cart}}",
        )
        .with(
            "items",
            french.clone(),
            "{count, plural, one {# article dans le panier} other {# articles dans le panier}}",
        )
        .with("farewell", english.clone(), "See you soon.")
        .with("farewell", french.clone(), "À bientôt.")
}

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}
