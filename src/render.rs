//! Offscreen GLES preview. A process creates a single short-lived Mesa pbuffer.
use anyhow::{Context, Result, anyhow, ensure};
use glow::HasContext;
use khronos_egl::{self as egl, API as api};

const SURFACELESS_MESA: egl::Enum = 0x31DD;
// GL reads the bottom row first. Make that row v_coords.y = 0, the top in PNG.
const VERTEX: &str = "#version 100
attribute vec2 pos;
varying vec2 v_coords;
void main() {
    gl_Position = vec4(pos,0.0,1.0);
    v_coords = pos * 0.5 + 0.5;
}";

#[derive(Clone, Copy)]
pub struct View {
    pub size: [u32; 2],
    pub origin: [f32; 2],
    pub zoom: f32,
    pub time: f32,
    pub pan: [f32; 2],
    pub zoom_speed: f32,
}

struct Display(egl::Display);

pub fn check(shader: &str) -> Result<()> {
    let view = View {
        size: [8, 8],
        origin: [0.0; 2],
        zoom: 1.0,
        time: 0.0,
        pan: [0.0; 2],
        zoom_speed: 0.0,
    };
    pixels(shader, view).map(|_| ())
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = api.make_current(self.0, None, None, None);
        // Terminating the private display frees contexts, pbuffers and GL objects.
        let _ = api.terminate(self.0);
    }
}

pub fn pixels(fragment: &str, view: View) -> Result<Vec<u8>> {
    let [width, height] = view.size;
    ensure!(
        width > 0 && height > 0 && width <= 8192 && height <= 8192,
        "image dimensions must be 1..8192"
    );
    ensure!(
        (0.01..=100.0).contains(&view.zoom)
            && view.time.is_finite()
            && view.pan.iter().all(|n| n.is_finite())
            && view.zoom_speed.is_finite()
            && view.origin.iter().all(|n| n.is_finite()),
        "invalid view"
    );
    // SAFETY: the surfaceless platform requires EGL_DEFAULT_DISPLAY and no attributes.
    let d = unsafe {
        api.get_platform_display(SURFACELESS_MESA, egl::DEFAULT_DISPLAY, &[egl::ATTRIB_NONE])
    }?;
    api.initialize(d)
        .context("EGL initialization failed, try LIBGL_ALWAYS_SOFTWARE=1")?;
    let _display = Display(d);
    api.bind_api(egl::OPENGL_ES_API)?;
    let config = api
        .choose_first_config(
            d,
            &[
                egl::SURFACE_TYPE,
                egl::PBUFFER_BIT,
                egl::RENDERABLE_TYPE,
                egl::OPENGL_ES2_BIT,
                egl::RED_SIZE,
                8,
                egl::GREEN_SIZE,
                8,
                egl::BLUE_SIZE,
                8,
                egl::ALPHA_SIZE,
                8,
                egl::NONE,
            ],
        )?
        .context("no RGBA8 GLES pbuffer config")?;
    let surface = api.create_pbuffer_surface(
        d,
        config,
        &[
            egl::WIDTH,
            width as i32,
            egl::HEIGHT,
            height as i32,
            egl::NONE,
        ],
    )?;
    let ctx = api.create_context(
        d,
        config,
        None,
        &[egl::CONTEXT_CLIENT_VERSION, 2, egl::NONE],
    )?;
    api.make_current(d, Some(surface), Some(surface), Some(ctx))?;

    // SAFETY: the current thread owns the EGL context until _display is dropped.
    // Upload a triangle of three packed float pairs and read into an exact RGBA8 buffer.
    unsafe {
        let gl = glow::Context::from_loader_function(|s| {
            api.get_proc_address(s)
                .map_or(std::ptr::null(), |p| p as *const _)
        });
        let program = gl.create_program().map_err(|e| anyhow!(e))?;
        let fs = format!("#version 100\n{fragment}");
        for (stage, source) in [
            (glow::VERTEX_SHADER, VERTEX),
            (glow::FRAGMENT_SHADER, fs.as_str()),
        ] {
            let shader = gl.create_shader(stage).map_err(|e| anyhow!(e))?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            ensure!(
                gl.get_shader_compile_status(shader),
                "GLSL: {}",
                gl.get_shader_info_log(shader)
            );
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        ensure!(
            gl.get_program_link_status(program),
            "link: {}",
            gl.get_program_info_log(program)
        );
        gl.use_program(Some(program));
        let uniform = |name| gl.get_uniform_location(program, name);
        gl.uniform_2_f32(
            uniform("size").as_ref(),
            width as f32 / view.zoom,
            height as f32 / view.zoom,
        );
        gl.uniform_2_f32(uniform("u_camera").as_ref(), view.origin[0], view.origin[1]);
        gl.uniform_1_f32(uniform("u_zoom").as_ref(), view.zoom);
        gl.uniform_1_f32(uniform("u_time").as_ref(), view.time);
        gl.uniform_2_f32(
            uniform("u_camera_velocity").as_ref(),
            view.pan[0],
            view.pan[1],
        );
        gl.uniform_1_f32(uniform("u_zoom_velocity").as_ref(), view.zoom_speed);
        let vertices: Vec<u8> = [-1.0_f32, -1.0, 3.0, -1.0, -1.0, 3.0]
            .into_iter()
            .flat_map(f32::to_ne_bytes)
            .collect();
        let buffer = gl.create_buffer().map_err(|e| anyhow!(e))?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &vertices, glow::STATIC_DRAW);
        let attr = gl
            .get_attrib_location(program, "pos")
            .context("missing pos attribute")?;
        gl.enable_vertex_attrib_array(attr);
        gl.vertex_attrib_pointer_f32(attr, 2, glow::FLOAT, false, 0, 0);
        gl.viewport(0, 0, width as i32, height as i32);
        gl.disable(glow::DITHER);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        let mut data = vec![0; (width * height * 4) as usize];
        gl.read_pixels(
            0,
            0,
            width as i32,
            height as i32,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelPackData::Slice(Some(&mut data)),
        );
        let err = gl.get_error();
        ensure!(err == glow::NO_ERROR, "render failed, GL error 0x{err:x}");
        Ok(data)
    }
}

pub fn encode(file: impl std::io::Write, view: View, data: &[u8]) -> Result<()> {
    let mut encoder = png::Encoder::new(file, view.size[0], view.size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(data)?;
    writer.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use driftgen_core::{Scene, Target};

    fn check_tidal() -> Result<()> {
        let mut scene = Scene::parse(include_str!("../scenes/tidal.toml"))?;
        scene.seed = 777;
        let shader = scene.compile(Target::Canvas, &[])?.driftwm();
        let size = [512, 288];
        let frame = |zoom: f32, shift: f32, speed: f32| {
            let origin = [12850.0 + (shift - 256.0) / zoom, -8620.0 - 144.0 / zoom];
            pixels(
                &shader,
                View {
                    size,
                    origin,
                    zoom,
                    time: 0.0,
                    pan: [speed, -speed],
                    zoom_speed: speed * 0.001,
                },
            )
        };
        for zoom in [0.075, 0.2, 0.5, 1.0] {
            let rest = frame(zoom, 0.0, 0.0)?;
            let moving = frame(zoom, 0.0, 4500.0)?;
            assert!(rest == moving, "speed changed brightness at zoom {zoom}");
        }

        let overview = frame(0.075, 0.0, 0.0)?;
        let mut range = (255, 0);
        let mut variation = 0u64;
        for row in overview.chunks_exact(size[0] as usize * 4) {
            for pair in row.as_chunks::<4>().0.windows(2) {
                let g = pair[0][1];
                range.0 = range.0.min(g);
                range.1 = range.1.max(g);
                variation += u64::from(g.abs_diff(pair[1][1]));
            }
        }
        let average = variation as f64 / f64::from(size[0] * size[1]);
        assert!(
            range.1 - range.0 > 25 && average < 3.0,
            "flat or noisy overview: {range:?}, {average}"
        );

        // Moving the camera by 32 screen pixels must carry all distant features with it.
        let original = frame(0.125, 0.0, 0.0)?;
        let moved = frame(0.125, 32.0, 4500.0)?;
        for (row, next) in original
            .as_chunks::<2048>()
            .0
            .iter()
            .zip(moved.as_chunks::<2048>().0)
        {
            assert!(
                row[32 * 4..]
                    .iter()
                    .zip(next)
                    .all(|(a, b)| a.abs_diff(*b) <= 1)
            );
        }
        Ok(())
    }

    fn check_panorama() -> Result<()> {
        let scene = Scene::parse(include_str!("../scenes/clouds.toml"))?;
        let mut program = scene.compile(Target::Canvas, &[])?;
        let live = program.driftwm();
        let frame = |shader: &str, x: f32, time: f32, zoom: f32| {
            pixels(
                shader,
                View {
                    size: [320, 180],
                    origin: [x - 160.0 / zoom, -90.0 / zoom],
                    zoom,
                    time,
                    pan: [0.0; 2],
                    zoom_speed: 0.0,
                },
            )
        };
        program.freeze();
        let still = program.driftwm();
        for zoom in [0.075, 1.0] {
            let base = frame(&live, 0.0, 0.0, zoom)?;
            assert!(base != frame(&live, 1600.0, 0.0, zoom)?);
            assert!(base != frame(&live, 0.0, 10.0, zoom)?);
            assert!(frame(&still, 0.0, 0.0, zoom)? == frame(&still, 1600.0, 10.0, zoom)?);
        }
        Ok(())
    }

    fn check_singularity() -> Result<()> {
        let mut scene = Scene::parse(include_str!("../scenes/singularity.toml"))?;
        let mut program = scene.compile(Target::Canvas, &[])?;
        let shader = program.driftwm();
        let view = View {
            size: [400, 225],
            origin: [-200.0, -112.5],
            zoom: 1.0,
            time: 0.0,
            pan: [0.0; 2],
            zoom_speed: 0.0,
        };
        let base = pixels(&shader, view)?;
        // Verify motion within each layer with the camera, lens and object
        // centre held still. Removing the dust mask excludes moving nebulae.
        for field in ["photon", "disk", "stars", "grains"] {
            // At thumbnail resolution the shader culls subpixel dust.
            let view = if field == "grains" {
                View {
                    size: [960, 540],
                    origin: [-480.0, -270.0],
                    ..view
                }
            } else {
                view
            };
            let mut isolated = scene.clone();
            isolated.object_grid.as_mut().unwrap().velocity = [0.0; 2];
            isolated.layers.retain(|layer| layer.field == field);
            isolated.layers[0].mask = None;
            let source = isolated.compile(Target::Canvas, &[])?.driftwm();
            let start = pixels(&source, view)?;
            let later = pixels(&source, View { time: 6.0, ..view })?;
            assert!(start != later, "static {field}");
            let repeat = pixels(
                &source,
                View {
                    time: 256.0,
                    ..view
                },
            )?;
            let error: u64 = start
                .iter()
                .zip(repeat)
                .map(|(a, b)| u64::from(a.abs_diff(b)))
                .sum();
            assert!(
                error < start.len() as u64 / 100,
                "cycle mismatch in {field}"
            );
        }
        // Isolate the shadow so stars and gas cannot affect diameter or position.
        let mut silhouette = scene.clone();
        silhouette.background = "#000000".into();
        silhouette
            .layers
            .retain(|layer| layer.mask.as_deref() == Some("shadow"));
        silhouette.layers[0].stops = vec![(0.0, "#ffffff".into())];
        let mask = silhouette.compile(Target::Canvas, &[])?.driftwm();
        let bounds = |view| -> Result<Option<[usize; 4]>> {
            let frame = pixels(&mask, view)?;
            let lit = frame
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .filter(|(_, rgba)| rgba[0] >= 128);
            let mut range = None;
            for (i, _) in lit {
                let (x, y) = (i % 400, i / 400);
                let [left, top, right, bottom] = range.get_or_insert([x, y, x, y]);
                *left = (*left).min(x);
                *top = (*top).min(y);
                *right = (*right).max(x);
                *bottom = (*bottom).max(y);
            }
            Ok(range)
        };
        // At 1/4 scale, the 336.6-unit diameter covers 84 pixels. A 1000-unit
        // pan moves the silhouette by 10 pixels, including with Y locked.
        let horizontal = View {
            origin: [800.0, -112.5],
            ..view
        };
        let vertical = View {
            origin: [-200.0, 887.5],
            ..view
        };
        assert_eq!(bounds(view)?, Some([199, 60, 282, 144]));
        assert_eq!(bounds(horizontal)?, Some([189, 60, 272, 144]));
        assert_eq!(bounds(vertical)?, Some([199, 50, 282, 134]));
        for origin in [[64800.0, -112.5], [-200.0, 29887.5], [-130200.0, -60112.5]] {
            assert_eq!(bounds(View { origin, ..view })?, None);
        }
        scene.vertical_parallax = Some(false);
        let locked = scene.compile(Target::Canvas, &[])?.driftwm();
        assert!(base == pixels(&locked, vertical)?);
        assert!(pixels(&shader, horizontal)? == pixels(&locked, horizontal)?);
        scene.vertical_parallax = Some(true);
        assert!(base != pixels(&shader, View { time: 12.0, ..view })?);
        assert!(
            base == pixels(
                &shader,
                View {
                    time: 4096.0,
                    ..view
                }
            )?
        );
        let before = pixels(
            &shader,
            View {
                time: 4095.999,
                ..view
            },
        )?;
        let delta: u64 = base
            .iter()
            .zip(before)
            .map(|(a, b)| u64::from(a.abs_diff(b)))
            .sum();
        assert!(
            delta < base.len() as u64 / 4,
            "visible jump at the loop boundary"
        );
        let distant = View {
            origin: [81000.0, -58000.0],
            ..view
        };
        let moved = pixels(&shader, distant)?;
        assert!(base != moved);
        assert!(
            moved
                != pixels(
                    &shader,
                    View {
                        origin: [81000.0, -59000.0],
                        ..view
                    }
                )?
        );
        program.freeze();
        let still = program.driftwm();
        assert!(!still.contains("uniform float u_time"));
        assert!(
            pixels(&still, view)?
                == pixels(
                    &still,
                    View {
                        time: 23.0,
                        ..distant
                    }
                )?
        );
        scene.style.speed = 0.0;
        let paused = scene.compile(Target::Canvas, &[])?.driftwm();
        assert!(!paused.contains("uniform float u_time"));
        assert!(pixels(&paused, view)? == pixels(&paused, View { time: 80.0, ..view })?);
        check(&scene.compile(Target::Tile([512, 512]), &[])?.driftwm())?;
        Ok(())
    }

    #[test]
    fn render_camera_motion_animation_and_tile_periods() -> Result<()> {
        // EGL display ownership is process-wide. Run these checks sequentially.
        check_tidal()?;
        check_panorama()?;
        check_singularity()?;
        let view = View {
            size: [192, 128],
            origin: [-64.0, -32.0],
            zoom: 1.0,
            time: 0.0,
            pan: [0.0; 2],
            zoom_speed: 0.0,
        };
        let flow = Scene::parse(include_str!("../scenes/flow.toml"))?;
        let source = flow.compile(Target::Canvas, &[])?.driftwm();
        let base = pixels(&source, view)?;
        assert!(base.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert!(base.as_chunks::<4>().0.iter().any(|p| p != &base[..4]));
        let moving = pixels(
            &source,
            View {
                pan: [1300.0, -500.0],
                ..view
            },
        )?;
        let reverse = pixels(
            &source,
            View {
                pan: [-1300.0, 500.0],
                ..view
            },
        )?;
        assert_ne!(base, moving);
        assert_ne!(moving, reverse);
        assert_ne!(
            base,
            pixels(
                &source,
                View {
                    zoom_speed: 1.0,
                    ..view
                }
            )?
        );
        assert_eq!(
            base,
            pixels(
                &source,
                View {
                    time: 100.0,
                    ..view
                }
            )?
        );
        let shifted = pixels(
            &source,
            View {
                origin: [0.0, -32.0],
                ..view
            },
        )?;
        for (row, next) in base
            .as_chunks::<{ 192 * 4 }>()
            .0
            .iter()
            .zip(shifted.as_chunks::<{ 192 * 4 }>().0.iter())
        {
            assert!(
                row[64 * 4..]
                    .iter()
                    .zip(next)
                    .all(|(a, b)| a.abs_diff(*b) <= 1)
            );
        }
        let aurora = Scene::parse(include_str!("../scenes/aurora.toml"))?;
        let source = aurora.compile(Target::Canvas, &[])?.driftwm();
        assert_ne!(
            pixels(&source, view)?,
            pixels(&source, View { time: 30.0, ..view })?
        );

        // Days of compositor uptime must not degrade fast fields to blocks.
        let storm = Scene::parse(include_str!("../scenes/storm.toml"))?;
        let source = storm.compile(Target::Canvas, &[])?.driftwm();
        let uptime = 128.0 * 4096.0;
        assert!(
            pixels(&source, View { time: 15.0, ..view })?
                == pixels(
                    &source,
                    View {
                        time: uptime + 15.0,
                        ..view
                    }
                )?
        );

        // Skipping hidden layers and settled octaves must not show in the picture.
        let summit = Scene::parse(include_str!("../scenes/summit.toml"))?;
        for scene in [&storm, &summit] {
            let source = scene.compile(Target::Canvas, &[])?.driftwm();
            let mut full = source.clone();
            for (skip, never) in [
                (" < 1.0) {", " <= 1.0) {"),
                ("< -0.09) return", "< -9.0) return"),
                ("|| abs(d) > ", "|| abs(d) > 9999.0 + "),
            ] {
                assert!(full.contains(skip), "{skip}");
                full = full.replace(skip, never);
            }
            let view = View {
                size: [640, 360],
                origin: [-320.0, -180.0],
                ..view
            };
            let fast = pixels(&source, view)?;
            let error: usize = fast
                .iter()
                .zip(pixels(&full, view)?)
                .map(|(a, b)| a.abs_diff(b) as usize)
                .sum();
            assert!(error < fast.len() / 100, "total error {error}");
        }

        let mut silk = Scene::parse(include_str!("../scenes/silk.toml"))?;
        silk.style.scale = 1.4;
        silk.style.speed = 0.0;
        silk.style.palette =
            Some(["#080b1c", "#27235f", "#6954ab", "#c494ef", "#ffe6ef"].map(String::from));
        let styled = silk.compile(Target::Canvas, &[])?.driftwm();
        let still = pixels(&styled, view)?;
        assert!(still == pixels(&styled, View { time: 12.0, ..view })?);
        assert!(still.as_chunks::<4>().0.iter().any(|p| p != &still[..4]));

        // Render strips across both seams, including negative world coordinates.
        for scene in [
            silk,
            flow,
            aurora,
            Scene::parse(include_str!("../scenes/tidal.toml"))?,
            Scene::parse(include_str!("../scenes/storm.toml"))?,
            Scene::parse(include_str!("../scenes/lagoon.toml"))?,
            Scene::parse(include_str!("../scenes/prism.toml"))?,
        ] {
            let tile = scene.compile(Target::Tile([640, 432]), &[])?.driftwm();
            let base = pixels(&tile, view)?;
            for origin in [[576.0, -32.0], [-64.0, 400.0], [576.0, 400.0]] {
                let repeated = pixels(&tile, View { origin, ..view })?;
                let error: usize = base
                    .iter()
                    .zip(repeated)
                    .map(|(a, b)| a.abs_diff(b) as usize)
                    .sum();
                assert!(
                    error < base.len() / 100,
                    "tile mismatch at {origin:?}, total error {error}"
                );
            }
        }
        Ok(())
    }
}
