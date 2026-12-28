use driftgen_core::{Scene, Target, Window, plan};

const FLOW: &str = include_str!("../scenes/flow.toml");
const AURORA: &str = include_str!("../scenes/aurora.toml");
const STUDIO: &str = include_str!("../scenes/studio.toml");

#[test]
fn sky_and_cell_fields_reject_invalid_geometry_or_warp() {
    let storm = include_str!("../scenes/storm.toml");
    let lagoon = include_str!("../scenes/lagoon.toml");
    for (scene, from, to) in [
        (storm, "width = 880", "width = 0"),
        (storm, "amplitude = 548", "amplitude = nan"),
        (storm, "radius = 73", "radius = -2"),
        (storm, "stretch = 17", "stretch = 0.1"),
        (storm, "scale = 780", "scale = 0"),
        (lagoon, "metric = \"edge\"", "metric = \"noise\""),
        (lagoon, "x = \"first\"", "x = \"ripple\""),
    ] {
        let bad = scene.replace(from, to);
        assert_ne!(bad, scene);
        assert!(Scene::parse(&bad).is_err());
    }
}

fn shader(text: &str) -> String {
    Scene::parse(text)
        .unwrap()
        .compile(Target::Canvas, &[])
        .unwrap()
        .driftwm()
}

#[test]
fn graph_is_seeded_and_reuses_nodes() {
    let source = shader(FLOW);
    assert_eq!(source, shader(FLOW));
    assert_ne!(source, shader(&FLOW.replace("seed = 84", "seed = 85")));
    // Both the distance and close-up layers reuse named noise fields.
    let noises = Scene::parse(FLOW)
        .unwrap()
        .fields
        .into_values()
        .filter(|f| matches!(f, driftgen_core::Field::Noise { .. }))
        .count();
    assert_eq!(source.matches(" = dg_fbm(").count(), noises);
    assert!(!source.contains("#version"));
    assert!(source.contains("v_coords * size + u_camera"));
    let unused =
        format!("{FLOW}\n[fields.unused]\nkind='noise'\nscale=25\noctaves=1\nvelocity=[1,2]");
    assert_eq!(source, shader(&unused));
}

#[test]
fn graph_rejects_cycles_typos_unknown_nodes_and_bad_numbers() {
    for case in [
        FLOW.replace("x = \"basin\"", "x = \"river\""),
        FLOW.replace("field = \"thread\"", "field = \"typo\""),
        FLOW.replace("speed = 1750", "speed = nan"),
        FLOW.replace("drift =", "shift ="),
        FLOW.replace("drift =", "parallax = -1\ndrift ="),
        FLOW.replace("fade_in = [0.09, 0.62]", "fade_in = [0.7, 0.4]"),
        FLOW.replace("fade_in = [0.09, 0.62]", "fade_in = [0, nan]"),
        FLOW.replace("octaves = 3", "octaves = 32"),
        FLOW.replace("0.756,", "0.1,"),
        FLOW.replace("#0b172a", "#zffaaa"),
        FLOW.replace("version = 1", "version = 3"),
    ] {
        assert_ne!(case, FLOW, "the test fixture changed");
        assert!(Scene::parse(&case).is_err());
    }
}

#[test]
fn tidal_tracks_camera_position_and_scale_without_speed_or_clock() {
    let scene = Scene::parse(include_str!("../scenes/tidal.toml")).unwrap();
    let mut program = scene.compile(Target::Canvas, &[]).unwrap();
    let live = program.driftwm();
    assert!(live.contains("uniform float u_zoom;"));
    assert!(live.contains("u_camera + 0.5 * size"));
    assert!(!live.contains("_velocity") && !live.contains("u_time"));
    program.freeze();
    assert!(!program.driftwm().contains("u_camera + 0.5 * size"));
    assert!(program.driftwm().contains("uniform float u_zoom;"));
    let tile = scene
        .compile(Target::Tile([512, 512]), &[])
        .unwrap()
        .driftwm();
    assert!(!tile.contains("uniform float u_zoom;"));
    assert!(!tile.contains("u_camera + 0.5 * size"));
}

#[test]
fn time_and_camera_inputs_are_independent() {
    let moving = shader(FLOW);
    assert!(moving.contains("uniform vec2 u_camera_velocity;"));
    assert!(moving.contains("uniform float u_zoom_velocity;"));
    assert!(!moving.contains("u_time"));
    assert!(shader(AURORA).contains("uniform float u_time;"));
    let mut frozen = Scene::parse(AURORA)
        .unwrap()
        .compile(Target::Canvas, &[])
        .unwrap();
    frozen.freeze();
    let source = frozen.driftwm();
    assert!(source.contains("uniform vec2 u_camera;"));
    assert!(!source.contains("u_time") && !source.contains("_velocity"));
}

fn windows() -> Vec<Window> {
    let sample: serde_json::Value =
        serde_json::from_str(include_str!("../examples/windows.json")).unwrap();
    serde_json::from_value(sample["Ok"]["State"]["windows"].clone()).unwrap()
}

#[test]
fn layout_is_order_independent_and_idempotent() {
    let scene = Scene::parse(STUDIO).unwrap();
    let mut frames = windows();
    let moves = plan(&scene, &frames).unwrap();
    assert_eq!(moves.len(), 4);
    frames.reverse();
    assert_eq!(plan(&scene, &frames).unwrap(), moves);
    for m in moves {
        let w = frames.iter_mut().find(|w| w.id == m.id).unwrap();
        w.position = m.to;
        let z = scene.zones.iter().find(|z| z.name == m.zone).unwrap();
        for axis in 0..2 {
            assert!(
                2 * w.position[axis].abs_diff(z.center[axis]) + w.size[axis] + 2 * z.gap
                    <= z.size[axis]
            );
        }
    }
    for (i, w) in frames.iter().enumerate() {
        for other in &frames[..i] {
            assert!(
                (0..2).any(|axis| 2 * w.position[axis].abs_diff(other.position[axis])
                    >= w.size[axis] + other.size[axis] + 48)
            );
        }
    }
    assert!(plan(&scene, &frames).unwrap().is_empty());
}

#[test]
fn fixed_frames_block_space_and_oversized_windows_abort_the_plan() {
    let scene = Scene::parse(STUDIO).unwrap();
    let mut win = windows()[0].clone();
    let target = plan(&scene, &[win.clone()]).unwrap()[0].to;
    let mut fixed = win.clone();
    fixed.id += 100;
    fixed.position = target;
    for kind in ["Fit", "Fill", "widget", "suspended", "unmatched"] {
        let mut f = fixed.clone();
        match kind {
            "widget" => f.is_widget = true,
            "suspended" => f.suspended = true,
            "unmatched" => f.app_id = Some("unrelated".to_owned()),
            mode => f.mode = mode.to_owned(),
        }
        let moves = plan(&scene, &[f, win.clone()]).unwrap();
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].id, win.id);
        assert_ne!(moves[0].to, target);
    }
    win.size = [5000, 100];
    assert!(plan(&scene, &[win]).is_err());
}

#[test]
fn halo_inverts_ipc_y_and_tile_ignores_window_geometry() {
    let scene = Scene::parse(STUDIO).unwrap();
    let frames = windows();
    let canvas = scene.compile(Target::Canvas, &frames).unwrap().driftwm();
    assert!(canvas.contains("dg_frame(p, vec2(360.0, 500.0), vec2(560.0, 371.5))"));
    let tile = scene
        .compile(Target::Tile([512, 512]), &frames)
        .unwrap()
        .driftwm();
    assert!(!tile.contains("dg_frame(p,"));
    assert!(!tile.contains("_velocity"));
}

#[test]
fn singularity_validates_lenses_and_keeps_space_code_local() {
    let source = include_str!("../scenes/singularity.toml");
    let live = shader(source);
    assert!(live.contains("uniform float u_time;"));
    assert_eq!(live.matches(" = dg_lens(").count(), 1);
    assert!(!live.contains("dg_object("));
    let repeating = source.replace("object_grid = {", "object_grid = { spacing = [2600,2000],");
    assert!(shader(&repeating).contains("dg_object("));
    assert!(!shader(AURORA).contains("dg_disk"));
    assert_eq!(live, shader(source));
    assert_ne!(live, shader(&source.replace("seed = 922", "seed = 923")));
    for (from, to) in [
        ("radius = 168.3", "radius = 0"),
        ("strength = 0.96", "strength = 1.1"),
        ("tilt = -12", "tilt = nan"),
        ("object_grid = {", "object_grid = { spacing = [2600,800],"),
        ("parallax = 0.2,", "parallax = -1,"),
        ("speed = 1", "speed = -5"),
        ("twinkle = 0.28", "twinkle = -1"),
        ("component = \"disk\"", "component = \"rings\""),
        ("lens = \"lens\"", "lens = \"missing\""),
        ("lens = \"lens\"", "lens = \"shadow\""),
    ] {
        let invalid = source.replace(from, to);
        assert_ne!(invalid, source);
        assert!(Scene::parse(&invalid).is_err(), "{to}");
    }
}
