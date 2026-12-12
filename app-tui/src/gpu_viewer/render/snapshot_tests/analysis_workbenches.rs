//! Preload snapshots.
use super::*;

/// The Preload Analysis workbench (inputs dark, light and in a narrow window; the parts picture before the member FE
/// answers; the FE stress after; the bolt picker), as raw RGBA dumps:
/// `FEA_SNAPSHOT_PRELOAD_OUT=/dir cargo test ... preload_snapshot -- --ignored`.
#[test]
#[ignore = "needs a graphics adapter and FEA_SNAPSHOT_PRELOAD_OUT"]
fn preload_snapshot() {
    use crate::gpu_viewer::editor::preload::{file::PreloadFile, PreloadAct, PreloadSession};
    use crate::gpu_viewer::editor::session::EditorAction;
    use crate::toolboxes::preload_analysis::model::{FieldRow, PreloadModel};
    let Ok(dir) = std::env::var("FEA_SNAPSHOT_PRELOAD_OUT") else {
        return;
    };
    let _guard = headless_guard();
    let mut session = PreloadSession::new(
        &PreloadFile::capture(&PreloadModel::default(), "Lap joint"),
        std::env::temp_dir().join("preload-snapshot.json"),
    );
    let shoot =
        |session: &mut PreloadSession, step: &str, name: &str, dark: bool, (w, h): (u32, u32)| {
            pollster::block_on(async {
                let adapter = test_adapter().await.expect("adapter required");
                let scene = session.scene().unwrap();
                let mut r = Renderer::new(&adapter, wgpu::TextureFormat::Rgba8Unorm, &scene, w, h)
                    .await
                    .unwrap();
                let texture = target(&r, w, h);
                let mut gui = Gui::new();
                gui.ctx().set_theme(if dark {
                    egui::Theme::Dark
                } else {
                    egui::Theme::Light
                });
                let view = ViewState::new(&scene);
                let (yaw, pitch) = session.initial_view().map_or((0.0, 0.0), |v| v.angles());
                let scenes = [scene];
                let input = GuiInput {
                    view: &view,
                    scenes: &scenes,
                    selected: 0,
                    editor: Some(session as &dyn Authoring),
                    error: None,
                    box_drag: None,
                    overlay: &[],
                };
                gui.select_tab_named(&input, step);
                draw(
                    &mut r,
                    &mut gui,
                    &texture,
                    &input,
                    [yaw, pitch],
                    session.default_mesh_lines(),
                );
                std::fs::write(format!("{dir}/{name}.rgba"), read_back(&r, &texture)).unwrap();
            });
        };
    // Before the member FE answers the picture is the parts in the colour key.
    if session.fe_current().is_none() {
        shoot(
            &mut session,
            "Inputs",
            "preload-parts-dark",
            true,
            (1440, 900),
        );
    }
    let start = std::time::Instant::now();
    while session.fe_current().is_none() {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(120),
            "the member FE never answered"
        );
        session.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    shoot(
        &mut session,
        "Inputs",
        "preload-inputs-dark",
        true,
        (1440, 900),
    );
    shoot(
        &mut session,
        "Inputs",
        "preload-inputs-light",
        false,
        (1440, 900),
    );
    shoot(&mut session, "Inputs", "preload-narrow", true, (860, 760));
    session.act(EditorAction::Preload(PreloadAct::Step("Results")));
    shoot(
        &mut session,
        "Results",
        "preload-results-dark",
        true,
        (1440, 900),
    );
    shoot(
        &mut session,
        "Results",
        "preload-results-light",
        false,
        (1440, 900),
    );
    session.act(EditorAction::Preload(PreloadAct::Step("Inputs")));
    session.act(EditorAction::Preload(PreloadAct::Row(
        FieldRow::OpenBoltPicker,
    )));
    shoot(
        &mut session,
        "Inputs",
        "preload-picker-dark",
        true,
        (1440, 900),
    );
}
