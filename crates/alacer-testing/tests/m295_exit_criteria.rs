#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M295 exit criteria (ADR-0224): the migration guides tell the truth about
//! the frozen 0.17 API.
//!
//! Four promises, checked from the outside:
//!
//! - **the guides and the index exist** — one long-form guide per competitor,
//!   linked from `docs/migration/README.md` with a "best for" line;
//! - **each guide names its limits** — a `## What does not map` section is
//!   mandatory, not a footnote;
//! - **every Rust fence is honest** — an Alacer fence is the only kind left
//!   un-ignored (and carries no competitor import), and every ignored fence
//!   documents why on its first line, so an Alacer snippet cannot be hidden
//!   behind `ignore`;
//! - **no guide invents an API** — every `alacer::…` path is checked against
//!   the real facade surface, and the allow-list is itself grounded in the
//!   prelude source.
//!
//! Compiling the fences is the book checker's job
//! (`scripts/check_book_links.py`'s `check_code` over `docs/migration`); this
//! suite enforces the partition that makes that check meaningful.

use std::fs;
use std::path::{Path, PathBuf};

/// One guide: its file, the competitor it maps, and that competitor's import
/// markers (which may never appear in a compiled Alacer fence).
struct Guide {
    file: &'static str,
    competitor: &'static str,
    markers: &'static [&'static str],
}

const GUIDES: &[Guide] = &[
    Guide {
        file: "from-iced.md",
        competitor: "iced",
        markers: &["use iced", "iced::"],
    },
    Guide {
        file: "from-egui.md",
        competitor: "egui",
        markers: &["use egui", "egui::", "eframe"],
    },
    Guide {
        file: "from-dioxus-desktop.md",
        competitor: "dioxus",
        markers: &["use dioxus", "dioxus::"],
    },
    Guide {
        file: "from-slint.md",
        competitor: "slint",
        markers: &["use slint", "slint::"],
    },
];

const INDEX: &str = "docs/migration/README.md";
const ADR: &str = "docs/adr/ADR-0224-m295-scope.md";
const FACADE: &str = "crates/alacer/src/lib.rs";

/// The first path segment every `alacer::…` mention must start with: the
/// facade's real re-exports (`crates/alacer/src/lib.rs`), nothing invented.
const FACADE_SURFACE: &[&str] = &[
    "prelude",
    "widgets",
    "testing",
    "platform",
    "core",
    "inspect",
    "layout",
    "render",
    "text",
    "view",
    "a11y",
    "hot",
    "rsx",
    "AppBuilder",
    "WindowConfig",
    "pipeline_default",
    "mount_view",
    "run_window",
    "PassPipeline",
];

/// Prelude names this suite treats as real; each must be found in the
/// facade source, so the list cannot drift into invention.
const PRELUDE_NAMES: &[&str] = &[
    "rsx",
    "Widget",
    "Flux",
    "FluxRwSignal",
    "RenderBinding",
    "Change",
    "Role",
    "ViewNode",
    "EventResponse",
    "LabelSource",
];

/// APIs no guide may claim. Deliberately empty of real names: this is the
/// deny-list the facade check backs up, spelled as whole paths so a prose
/// mention fails the same way a snippet would.
const INVENTED_APIS: &[&str] = &[
    "alacer::use_signal",
    "alacer::use_memo",
    "alacer::use_resource",
    "alacer::use_effect",
    "alacer::use_context",
    "alacer::component",
    "alacer::Component",
    "alacer::hooks",
    "alacer::launch(",
    "alacer::render(",
    "alacer::server_fn",
    "alacer::ServerFn",
    "alacer::asset!",
    "alacer::hydrate",
    "alacer::interpreter",
    "alacer::window::open",
    "alacer::Theme::",
    "alacer::Application",
];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root resolves from the testing crate")
}

fn read(relative: &str) -> String {
    let path = workspace_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} is readable: {error}", path.display()))
}

fn guide_path(guide: &Guide) -> String {
    format!("docs/migration/{}", guide.file)
}

/// One fenced block: its info string (`rust,ignore`) and its body lines.
struct Fence {
    info: String,
    body: Vec<String>,
}

impl Fence {
    fn attributes(&self) -> impl Iterator<Item = &str> {
        self.info.split(',').map(str::trim)
    }

    fn is_rust(&self) -> bool {
        self.attributes().any(|attribute| attribute == "rust")
    }

    fn is_ignored(&self) -> bool {
        self.attributes().any(|attribute| attribute == "ignore")
    }

    fn code(&self) -> String {
        self.body.join("\n")
    }

    /// The first non-empty body line: where an `ignore` reason must live.
    fn first_line(&self) -> Option<&str> {
        self.body
            .iter()
            .map(|line| line.trim())
            .find(|line| !line.is_empty())
    }
}

fn fences(markdown: &str) -> Vec<Fence> {
    let mut out = Vec::new();
    let mut info = String::new();
    let mut body: Vec<String> = Vec::new();
    let mut in_fence = false;
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if in_fence {
                out.push(Fence {
                    info: std::mem::take(&mut info),
                    body: std::mem::take(&mut body),
                });
            } else {
                info = rest.trim().to_string();
            }
            in_fence = !in_fence;
        } else if in_fence {
            body.push(line.to_string());
        }
    }
    out
}

/// Every `alacer::<segment>` mention's first segment.
fn facade_paths(markdown: &str) -> Vec<String> {
    const PREFIX: &str = "alacer::";
    let mut segments = Vec::new();
    let mut rest = markdown;
    while let Some(index) = rest.find(PREFIX) {
        let after = &rest[index + PREFIX.len()..];
        let end = after
            .find(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
            .unwrap_or(after.len());
        if end > 0 {
            segments.push(after[..end].to_string());
        }
        rest = &after[end..];
    }
    segments
}

// ---------------------------------------------------------------------------
// The guides and the index
// ---------------------------------------------------------------------------

#[test]
fn the_four_guides_and_the_index_exist() {
    for guide in GUIDES {
        let path = workspace_root().join(guide_path(guide));
        assert!(path.is_file(), "{} must exist", path.display());
    }
    assert!(workspace_root().join(INDEX).is_file(), "{INDEX} must exist");
}

#[test]
fn the_index_links_every_guide_with_a_best_for_line() {
    let index = read(INDEX);
    assert!(
        index.contains("Best for"),
        "{INDEX} must head its table with a `Best for` column"
    );
    for guide in GUIDES {
        assert!(
            index.contains(guide.file),
            "{INDEX} must link {}",
            guide.file
        );
    }
}

#[test]
fn every_guide_maps_its_competitor_and_states_its_limits() {
    for guide in GUIDES {
        let path = guide_path(guide);
        let text = read(&path);
        assert!(
            text.contains("## What does not map"),
            "{path} must have a `## What does not map` section"
        );
        assert!(
            text.to_lowercase().contains(guide.competitor),
            "{path} must name {} as the source framework",
            guide.competitor
        );
        for topic in [
            "prelude",
            "AppBuilder",
            "WindowConfig",
            "Widget",
            "non_exhaustive",
        ] {
            assert!(
                text.contains(topic),
                "{path} must speak to the frozen API: missing `{topic}`"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The fences
// ---------------------------------------------------------------------------

#[test]
fn every_rust_fence_is_an_alacer_snippet_or_ignored_with_a_reason() {
    for guide in GUIDES {
        let path = guide_path(guide);
        let text = read(&path);
        let mut compiled = 0_usize;
        for fence in fences(&text).iter().filter(|fence| fence.is_rust()) {
            if fence.is_ignored() {
                let reason = fence
                    .first_line()
                    .unwrap_or_else(|| panic!("{path}: an ignored fence needs a reason line"));
                let why = reason.strip_prefix("// ignore:").unwrap_or_else(|| {
                    panic!("{path}: the first line must read `// ignore: <reason>`, got {reason:?}")
                });
                assert!(!why.trim().is_empty(), "{path}: the ignore reason is empty");
                assert!(
                    why.to_lowercase().contains(guide.competitor)
                        || why.to_lowercase().contains("not a dependency"),
                    "{path}: the reason must name {} or the missing dependency: {why:?}",
                    guide.competitor
                );
                continue;
            }

            let code = fence.code();
            assert!(
                code.contains("alacer"),
                "{path}: a non-ignored Rust fence must be an Alacer snippet"
            );
            for marker in guide.markers {
                assert!(
                    !code.contains(*marker),
                    "{path}: an Alacer fence must not import the competitor ({marker:?}); mark it ignore instead"
                );
            }
            compiled += 1;
        }
        assert!(
            compiled > 0,
            "{path} must carry at least one compiled Alacer snippet beside the competitor's ignored ones"
        );
    }
}

#[test]
fn every_alacer_path_is_on_the_real_facade_surface() {
    for guide in GUIDES {
        let path = guide_path(guide);
        for segment in facade_paths(&read(&path)) {
            assert!(
                FACADE_SURFACE.contains(&segment.as_str()),
                "{path} claims `alacer::{segment}` which the facade does not expose"
            );
        }
    }
    for segment in facade_paths(&read(INDEX)) {
        assert!(
            FACADE_SURFACE.contains(&segment.as_str()),
            "{INDEX} claims `alacer::{segment}` which the facade does not expose"
        );
    }
}

#[test]
fn no_guide_claims_an_invented_api() {
    for guide in GUIDES {
        let path = guide_path(guide);
        let text = read(&path);
        for invented in INVENTED_APIS {
            assert!(
                !text.contains(*invented),
                "{path} claims `{invented}`, which Alacer does not ship"
            );
        }
    }
}

#[test]
fn the_allow_list_is_grounded_in_the_prelude_source() {
    let facade = read(FACADE);
    assert!(
        facade.contains("pub mod prelude"),
        "{FACADE} must still declare the curated prelude"
    );
    for name in PRELUDE_NAMES {
        assert!(
            facade.contains(*name),
            "the prelude source no longer mentions `{name}`: update PRELUDE_NAMES"
        );
    }
    for segment in FACADE_SURFACE {
        assert!(
            facade.contains(*segment),
            "the facade source no longer mentions `{segment}`: update FACADE_SURFACE"
        );
    }
}

// ---------------------------------------------------------------------------
// The scope ADR
// ---------------------------------------------------------------------------

#[test]
fn the_scope_adr_records_the_milestone() {
    let adr = read(ADR);
    assert!(adr.contains("M295"), "{ADR} must name M295");
    assert!(
        adr.contains("Migration refresh"),
        "{ADR} must name the milestone"
    );
    assert!(
        adr.contains("Status:** Accepted") || adr.contains("Status: Accepted"),
        "{ADR} must be accepted"
    );
    for guide in GUIDES {
        assert!(adr.contains(guide.file), "{ADR} must link {}", guide.file);
    }
    assert!(
        adr.contains("m295_exit_criteria.rs"),
        "{ADR} must name its companion suite"
    );
    assert!(
        adr.contains("Not done here"),
        "{ADR} must state what the milestone does not do"
    );
}
