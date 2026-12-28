use crate::{Blend, CellMetric, Field, HolePart, PlanetPart, Scene, Window, color};
use anyhow::{Result, ensure};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[derive(Clone, Copy, Debug)]
pub enum Target {
    /// World coordinates, optional decoration of the corresponding workspace.
    Canvas,
    /// Integer lattice periods on both axes. No workspace-specific overlays.
    Tile([u32; 2]),
}

/// Standalone GLSL ES 1.00 functions, suitable for embedding in another renderer.
#[derive(Debug)]
pub struct Program {
    pub functions: String,
    pub animated: bool,
    pub pan: bool,
    pub zoom: bool,
    pub view_zoom: bool,
    pub parallax: bool,
    pub panorama: bool,
    pub vertical_parallax: Option<bool>,
    pub cyclic: bool,
}

impl Program {
    /// Freeze both time and motion inputs, keeping the scene attached to the canvas.
    pub fn freeze(&mut self) {
        self.animated = false;
        self.pan = false;
        self.zoom = false;
        self.parallax = false;
    }

    /// driftwm supplies the version directive and a view size in canvas pixels.
    pub fn driftwm(&self) -> String {
        let mut gl = String::from(
            "#ifdef GL_OES_standard_derivatives\n#extension GL_OES_standard_derivatives : enable\n#define DG_DERIVATIVES\n#endif\n\
            precision highp float;\nvarying vec2 v_coords;\nuniform vec2 size;\nuniform vec2 u_camera;\n",
        );
        let mut input = |enabled, ty, name, fallback| {
            if enabled {
                gl.push_str(&format!("uniform {ty} {name};\n"));
                name
            } else {
                fallback
            }
        };
        input(self.animated, "float", "u_time", "");
        // The compositor clock never resets. After days of uptime velocity * t is
        // too large for a float and rain turns into blocks.
        // shortcut: the scene jumps once per 4096 s, use periodic offsets if it is noticeable.
        let time = if self.animated && self.cyclic {
            "u_time"
        } else if self.animated {
            "mod(u_time, 4096.0)"
        } else {
            "0.0"
        };
        let pan = input(self.pan, "vec2", "u_camera_velocity", "vec2(0.0)");
        let zoom_speed = input(self.zoom, "float", "u_zoom_velocity", "0.0");
        let zoom = input(self.view_zoom, "float", "u_zoom", "1.0");
        let center = if self.parallax {
            "u_camera + 0.5 * size"
        } else {
            "vec2(0.0)"
        };
        gl.push_str(&self.functions);
        if self.panorama {
            // Landscapes retain their horizon. Open skies can scroll indefinitely.
            let projection = match self.vertical_parallax {
                Some(true) => "camera * 0.2",
                Some(false) => "vec2(camera.x * 0.2, 0.0)",
                None => "vec2(camera.x * 0.125, 180.0 * camera.y / (1800.0 + abs(camera.y)))",
            };
            gl.push_str(&format!("
void main() {{
    vec2 camera = {center};
    camera = {projection};
    float lens = 0.62 + 0.76 * {zoom} / (1.0 + {zoom});
    vec2 local = (v_coords - 0.5) * size * (900.0 / (size.y * lens));
    float resolution = size.y * {zoom} * lens / 900.0;
    vec2 world = v_coords * size + u_camera;
    gl_FragColor = vec4(dg_paint(local + camera, {time}, {pan}, {zoom_speed}, resolution, camera, world), 1.0);
}}
"));
        } else {
            gl.push_str(&format!("\nvoid main() {{\n    gl_FragColor = vec4(dg_view(v_coords * size + u_camera, {time}, {pan}, {zoom_speed}, {zoom}, {center}), 1.0);\n}}\n"));
        }
        gl
    }
}

fn direction(degrees: f32) -> String {
    let (sin, cos) = degrees.to_radians().sin_cos();
    vec2([cos, sin])
}

fn vec2([x, y]: [f32; 2]) -> String {
    format!("vec2({x:?}, {y:?})")
}
pub(super) fn rgb(hex: &str) -> Result<String> {
    let c = color(hex)?;
    Ok(format!(
        "(vec3({}.0, {}.0, {}.0)/255.0)",
        c >> 16,
        (c >> 8) & 255,
        c & 255
    ))
}

// Name-based salt keeps existing streams stable when graph branches are edited.
fn salt(seed: u64, name: &str) -> String {
    let mut h = name.bytes().fold(seed ^ 0xcbf29ce484222325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d049bb133111eb);
    h ^= h >> 31;
    vec2([
        (h as u32) as f32 / 16777216.0,
        ((h >> 32) as u32) as f32 / 16777216.0,
    ])
}

fn lattice(scale: f32, target: Target, pattern_scale: f32) -> (String, String) {
    match target {
        Target::Canvas => (format!("vec2({scale:?})"), "vec2(0.0)".into()),
        Target::Tile(size) => {
            let px = size.map(|n| n as f32 / pattern_scale);
            let period = vec2(px.map(|n| (n / scale).round().max(1.0)));
            (format!("({} / {period})", vec2(px)), period)
        }
    }
}

fn frame(center: [i32; 2], size: [u32; 2]) -> String {
    let center = vec2([center[0] as f32, -(center[1] as f32)]);
    let half = vec2(size.map(|x| x as f32 * 0.5));
    format!("dg_frame(p, {center}, {half})")
}

impl crate::Layer {
    fn narrow(&self) -> bool {
        self.stops.windows(2).any(|p| p[1].0 - p[0].0 < 0.03)
    }
}

/// Writes fields on demand and layers front to back, so that a pixel skips
/// whatever an opaque layer hides.
struct Body<'a> {
    scene: &'a Scene,
    ids: &'a BTreeMap<&'a str, String>,
    /// Expression and zoom guards of every reachable field.
    nodes: BTreeMap<&'a str, (String, Vec<String>)>,
    done: BTreeSet<&'a str>,
    gl: String,
}

impl<'a> Body<'a> {
    /// Emit a field after its inputs. It stays zero where `mask` is zero.
    fn field(&mut self, name: &'a str, mask: Option<&'a str>) -> Result<()> {
        if !self.done.insert(name) {
            return Ok(());
        }
        for input in self.scene.fields[name].inputs() {
            self.field(input, None)?;
        }
        let (expr, guards) = &self.nodes[name];
        let mut guards = guards.clone();
        guards.extend(mask.map(|mask| format!("{} > 0.0", self.ids[mask])));
        let id = &self.ids[name];
        if guards.is_empty() {
            writeln!(self.gl, "    float {id} = {expr};")?;
        } else {
            writeln!(self.gl, "    float {id} = 0.0;")?;
            writeln!(self.gl, "    if ({}) {id} = {expr};", guards.join(" && "))?;
        }
        Ok(())
    }

    fn costly(&self, name: &str) -> bool {
        let field = &self.scene.fields[name];
        !self.done.contains(name)
            && (match field {
                Field::Noise { .. }
                | Field::Clouds { .. }
                | Field::Cells { .. }
                | Field::Dots { lens: Some(_), .. } => true,
                Field::Horizon { amplitude, .. } => *amplitude != 0.0,
                _ => false,
            } || field.inputs().into_iter().any(|input| self.costly(input)))
    }

    /// Composite the lowest `count` layers.
    fn layers(&mut self, count: usize) -> Result<()> {
        let scene = self.scene;
        let mut first = 0;
        for (i, l) in scene.layers[..count].iter().enumerate().rev() {
            let mask = l.mask.as_deref();
            if let Some(mask) = mask {
                self.field(mask, None)?;
            }
            let shared = scene
                .layers
                .iter()
                .flat_map(|l| [Some(l.field.as_str()), l.mask.as_deref()])
                .flatten()
                .chain(
                    self.nodes
                        .keys()
                        .flat_map(|name| scene.fields[*name].inputs()),
                )
                .filter(|name| *name == l.field)
                .count()
                > 1;
            self.field(&l.field, mask.filter(|_| !shared && self.costly(&l.field)))?;
            let opaque =
                matches!(l.blend, Blend::Normal) && l.opacity == 1.0 && l.fade_in.is_none();
            let hidden = &scene.layers[..i];
            if let Some(mask) = mask
                && opaque
                && hidden.iter().any(|l| {
                    self.costly(&l.field) || l.mask.as_ref().is_some_and(|m| self.costly(m))
                })
            {
                writeln!(self.gl, "    if ({} < 1.0) {{", self.ids[mask])?;
                self.layers(i)?;
                self.gl.push_str("    }\n");
                first = i;
                break;
            }
        }
        for i in first..count {
            self.paint(i)?;
        }
        Ok(())
    }

    fn paint(&mut self, index: usize) -> Result<()> {
        let l = &self.scene.layers[index];
        let gl = &mut self.gl;
        let field = &self.ids[l.field.as_str()];
        let narrow = l.narrow();
        writeln!(gl, "    paint = {};", rgb(&l.stops[0].1)?)?;
        for pair in l.stops.windows(2) {
            let (lo, hi) = (pair[0].0, pair[1].0);
            let col = rgb(&pair[1].1)?;
            if narrow {
                let previous = rgb(&pair[0].1)?;
                writeln!(
                    gl,
                    "    paint += ({col} - {previous}) * dg_band({lo:?}, {hi:?}, {field}, span{index});"
                )?;
            } else {
                writeln!(
                    gl,
                    "    paint = mix(paint, {col}, smoothstep({lo:?}, {hi:?}, {field}));"
                )?;
            }
        }
        let blend = match l.blend {
            Blend::Normal => "paint",
            Blend::Multiply => "c*paint",
            Blend::Screen => "c + paint*(1.0-c)",
            Blend::Add => "min(c+paint,vec3(1.0))",
        };
        let mask = l.mask.as_deref().map_or("1.0", |m| self.ids[m].as_str());
        let fade = match l.fade_in {
            Some([low, high]) => {
                format!(" * smoothstep(log2({low:?}), log2({high:?}), log2(zoom))")
            }
            None => String::new(),
        };
        writeln!(
            gl,
            "    c = mix(c, {blend}, {mask} * {:?}{fade});",
            l.opacity
        )?;
        Ok(())
    }
}

impl Scene {
    /// Propagate visible zoom ranges backwards from paint to its inputs. Once
    /// an unmasked normal layer is opaque, it hides all paint below it.
    fn ranges<'a>(&'a self, order: &[&'a str]) -> BTreeMap<&'a str, (f32, f32)> {
        let mut ranges: BTreeMap<_, _> = order
            .iter()
            .map(|&name| (name, (f32::INFINITY, 0.0_f32)))
            .collect();
        let mut top = f32::INFINITY;
        for layer in self.layers.iter().rev() {
            let [from, full] = layer.fade_in.unwrap_or([0.0, 0.0]);
            for name in [Some(&layer.field), layer.mask.as_ref()]
                .into_iter()
                .flatten()
            {
                let range = ranges.get_mut(name.as_str()).unwrap();
                range.0 = range.0.min(from);
                range.1 = range.1.max(top);
            }
            if matches!(layer.blend, Blend::Normal) && layer.mask.is_none() && layer.opacity == 1.0
            {
                top = top.min(full);
            }
        }
        for &name in order.iter().rev() {
            let (lo, hi) = ranges[name];
            for dep in self.fields[name].inputs() {
                let range = ranges.get_mut(dep).unwrap();
                range.0 = range.0.min(lo);
                range.1 = range.1.max(hi);
            }
        }
        ranges
    }

    /// Emit one expression per reachable node, then composite layers in declaration order.
    pub fn compile(&self, target: Target, windows: &[Window]) -> Result<Program> {
        self.emit(target, windows, false)
    }

    /// Keep the colour controls as uniforms so dragging does not recompile a shader.
    pub fn interactive(&self) -> Result<Program> {
        self.emit(Target::Canvas, &[], true)
    }

    fn emit(&self, target: Target, windows: &[Window], interactive: bool) -> Result<Program> {
        self.validate()?;
        if let Target::Tile(size) = target {
            ensure!(!size.contains(&0), "empty tile");
        }
        let order = self.order()?;
        let ranges = self.ranges(&order);
        let ids: BTreeMap<_, _> = order
            .iter()
            .enumerate()
            .map(|(i, &s)| (s, format!("f{i}")))
            .collect();
        let id = |s: &str| ids[s].as_str();
        let mut gl = String::from(include_str!("fields.glsl"));
        if order
            .iter()
            .any(|name| matches!(self.fields[*name], Field::Clouds { .. }))
        {
            gl.push_str(include_str!("clouds.glsl"));
        }
        if order
            .iter()
            .any(|name| matches!(self.fields[*name], Field::Cells { .. }))
        {
            gl.push_str(include_str!("cells.glsl"));
        }
        if order.iter().any(|name| {
            matches!(
                self.fields[*name],
                Field::BlackHole { .. } | Field::Planet { .. } | Field::Lensing { .. }
            ) || matches!(self.fields[*name], Field::Dots { twinkle, .. } if twinkle > 0.0)
        }) {
            gl.push_str(include_str!("space.glsl"));
        }
        let spacing = self.object_grid.as_ref().and_then(|grid| grid.spacing);
        if spacing.is_some() && matches!(target, Target::Canvas) {
            gl.push_str(
                "
vec2 dg_object(vec2 q, vec2 spacing, float margin, vec2 salt) {
    vec2 cell = floor(q / spacing + 0.5);
    // Keep the starting composition, vary subsequent encounters by seed.
    vec2 offset = vec2(0.0);
    if (cell != vec2(0.0)) offset = (spacing - 2.0*margin) * (dg_hash(cell, vec2(0.0), salt) - 0.5);
    return q - cell * spacing - offset;
}
",
            );
        }
        let styled = interactive || self.style != Default::default();
        if styled {
            self.style.write_glsl(&mut gl, interactive)?;
        }
        // Keep window and zone coordinates in world space even if the artwork
        // is projected onto a panorama or scaled by the style controls.
        gl.push_str("\nvec3 dg_paint(vec2 p, float t, vec2 pan, float zoomSpeed, float zoom, vec2 cameraCenter, vec2 world) {\n");
        if styled {
            // Scale the pattern and its LOD together, leaving screen velocity
            // and world-space window outlines independent of this setting.
            gl.push_str("    p /= dg_scale;\n    cameraCenter /= dg_scale;\n    pan /= dg_scale;\n    zoom *= dg_scale;\n    t *= dg_speed;\n");
        }
        gl.push_str(
            "    vec2 flow = pan * zoom / 1200.0;\n    flow *= inversesqrt(1.0 + dot(flow,flow));\n",
        );
        if self.cyclic {
            // Integrate the initial velocities over a closed orbit. For lensed
            // particles, oscillate on separate 32 s and 51.2 s axes instead.
            gl.push_str(
                "
    t = mod(t, 4096.0);
    float phase = t * (6.28318530718 / 256.0);
    vec2 orbit = vec2(sin(phase), 1.0-cos(phase)) * (256.0 / 6.28318530718);
    vec2 frequencies = vec2(8.0, 5.0);
    vec2 sway = sin(phase * frequencies) * (256.0 / 6.28318530718) / frequencies;
",
            );
        }
        let mut animated = false;
        let mut pan = false;
        let mut zoom = false;
        let canvas = matches!(target, Target::Canvas);
        let panorama = self.panorama && canvas;
        let mut parallax = panorama;
        let tile = match target {
            Target::Tile(size) => Some(size.map(|x| x as f32 / self.style.scale)),
            Target::Canvas => None,
        };
        let displacement = |velocity| {
            if self.cyclic {
                format!(
                    "mat2(orbit.x, orbit.y, -orbit.y, orbit.x) * {}",
                    vec2(velocity)
                )
            } else {
                format!("{} * t", vec2(velocity))
            }
        };
        let grid = self.object_grid.as_ref().filter(|_| panorama);
        if let Some(grid) = grid {
            writeln!(
                gl,
                "    vec2 objects = p + cameraCenter * ({:?} - 1.0);",
                grid.parallax
            )?;
            if grid.velocity != [0.0; 2] {
                animated = true;
                writeln!(gl, "    objects -= {};", displacement(grid.velocity))?;
            }
        }
        let repeat = spacing.map(|step| {
            (
                vec2(step),
                self.object_extent(),
                salt(self.seed, "object_grid"),
            )
        });
        // A shared local frame keeps the lens, silhouette and glowing edges aligned.
        let delta = |center: [f32; 2]| {
            let center = vec2(center);
            if let Some(dims) = tile {
                let span = vec2(dims);
                format!("mod(p - {center} + 0.5*{span}, {span}) - 0.5*{span}")
            } else if let Some((step, margin, salt)) = &repeat {
                format!("dg_object(objects - {center}, {step}, {margin:?}, {salt})")
            } else if grid.is_some() {
                format!("objects - {center}")
            } else if panorama {
                format!("p - cameraCenter - {center}")
            } else {
                format!("p - {center}")
            }
        };
        // Keep the entire footprint inside a tile's nearest-image boundary.
        let fit = |radius: f32, extent: f32| {
            tile.map_or(radius, |dims| {
                radius.min(0.49 * dims[0].min(dims[1]) / extent)
            })
        };
        let mut nodes = BTreeMap::new();
        for &name in &order {
            let mut coords = |velocity: [f32; 2], drift: f32, depth: f32| {
                let mut p = "p".to_owned();
                if velocity != [0.0, 0.0] {
                    animated = true;
                    if self.cyclic && matches!(self.fields[name], Field::Dots { lens: Some(_), .. })
                    {
                        p.push_str(&format!(" - sway * {}", vec2(velocity)));
                    } else {
                        p.push_str(&format!(" - {}", displacement(velocity)));
                    }
                }
                if drift != 0.0 && canvas {
                    pan = true;
                    p.push_str(&format!(" + flow * {drift:?}"));
                }
                if depth != 1.0 && canvas {
                    parallax = true;
                    p.push_str(&format!(" + cameraCenter * ({depth:?} - 1.0)"));
                }
                if let Some(lens) = self.fields[name].lens() {
                    let Field::Lensing { center, .. } = self.fields[lens] else {
                        unreachable!()
                    };
                    p.push_str(&format!(" - ({}) * {}", delta(center), id(lens)));
                }
                p
            };
            let salt = salt(self.seed, name);
            let warped = |mut p: String, warp: &Option<crate::Warp>| {
                if let Some(w) = warp {
                    p.push_str(&format!(
                        " + (vec2({}, {}) - 0.5) * {:?}",
                        id(&w.x),
                        id(&w.y),
                        w.amount
                    ));
                }
                p
            };
            let expr = match &self.fields[name] {
                Field::Radial { center, radius } => {
                    format!("max(0.0, 1.0 - length({}) / {radius:?})", delta(*center))
                }
                Field::Lensing {
                    center,
                    radius,
                    strength,
                } => {
                    let r = fit(*radius, 5.0);
                    format!("dg_lens(({}) / {r:?}) * {strength:?}", delta(*center))
                }
                Field::BlackHole {
                    center,
                    radius,
                    component,
                    tilt,
                    speed,
                } => {
                    let r = fit(*radius, 5.0);
                    let q = format!("({}) / {r:?}", delta(*center));
                    match component {
                        HolePart::Shadow => format!("dg_body({q}, {r:?} * zoom)"),
                        HolePart::PhotonRing => {
                            animated |= *speed != 0.0;
                            format!("dg_photon({q}, {r:?} * zoom, t, {speed:?})")
                        }
                        HolePart::Disk => {
                            animated |= *speed != 0.0;
                            format!(
                                "dg_disk(dg_rotate({q}, {}), {r:?} * zoom, t, {speed:?}, {salt})",
                                direction(*tilt)
                            )
                        }
                    }
                }
                Field::Planet {
                    center,
                    radius,
                    component,
                    tilt,
                    speed,
                    light,
                } => {
                    let r = fit(*radius, 2.2);
                    let q = format!("({}) / {r:?}", delta(*center));
                    let axis = direction(*tilt);
                    let sun = direction(*light);
                    match component {
                        PlanetPart::Mask => format!("dg_body({q}, {r:?} * zoom)"),
                        PlanetPart::Atmosphere => format!("dg_air({q}, {sun})"),
                        PlanetPart::Rings => {
                            format!("dg_rings(dg_rotate({q}, {axis}), {r:?} * zoom)")
                        }
                        PlanetPart::Surface | PlanetPart::Rocky => {
                            animated |= *speed != 0.0;
                            let rocky = matches!(component, PlanetPart::Rocky);
                            format!(
                                "dg_planet({q}, {r:?} * zoom, {axis}, {sun}, t, {speed:?}, {salt}, {rocky})"
                            )
                        }
                    }
                }
                Field::Horizon {
                    level,
                    width,
                    scale,
                    amplitude,
                    octaves,
                    parallax,
                } => {
                    let q = coords([0.0; 2], 0.0, *parallax);
                    let y = if let Some([_, h]) = tile {
                        format!("0.5*{h:?} - abs(2.0*mod(p.y, {h:?}) - {h:?})")
                    } else {
                        format!("({q}).y")
                    };
                    let width = format!("max({width:?}, 1.25/zoom)");
                    if *amplitude != 0.0 {
                        let (step, period) = lattice(*scale, target, self.style.scale);
                        format!(
                            "dg_ridge({y}, {level:?}, {amplitude:?}, {width}, vec2(({q}).x, 0.0) / {step}, {period}, {salt}, {octaves}, {scale:?} * zoom)"
                        )
                    } else {
                        format!("clamp(0.5 + ({y} - ({level:?})) / {width}, 0.0, 1.0)")
                    }
                }
                Field::Clouds {
                    scale,
                    velocity,
                    parallax,
                } => {
                    let (step, period) = lattice(*scale, target, self.style.scale);
                    let p = coords(*velocity, 0.0, *parallax);
                    format!("dg_clouds(({p}) / {step}, {period}, {salt}, {scale:?} * zoom)")
                }
                Field::Cells {
                    scale,
                    metric,
                    warp,
                    velocity,
                    parallax,
                } => {
                    let (step, period) = lattice(*scale, target, self.style.scale);
                    let p = warped(coords(*velocity, 0.0, *parallax), warp);
                    let channel = match metric {
                        CellMetric::Distance => "x",
                        CellMetric::Edge => "y",
                        CellMetric::Facet => "z",
                    };
                    format!(
                        "dg_cells(({p}) / {step}, {period}, {salt}, {scale:?} * zoom).{channel}"
                    )
                }
                Field::Noise {
                    scale,
                    octaves,
                    warp,
                    velocity,
                    drift,
                    parallax,
                    ..
                } => {
                    let (step, period) = lattice(*scale, target, self.style.scale);
                    let p = warped(coords(*velocity, *drift, *parallax), warp);
                    format!("dg_fbm(({p}) / {step}, {period}, {salt}, {octaves}, {scale:?} * zoom)")
                }
                Field::Dots {
                    scale,
                    radius,
                    density,
                    stretch,
                    twinkle,
                    velocity,
                    drift,
                    parallax,
                    ..
                } => {
                    let (step, period) = lattice(*scale, target, self.style.scale);
                    let length = velocity[0].hypot(velocity[1]);
                    let axis = if length > 0.0 && *stretch != 1.0 {
                        velocity.map(|v| v / length)
                    } else {
                        [0.0, 1.0]
                    };
                    let q = format!("({}) / {step}", coords(*velocity, *drift, *parallax));
                    let dots = format!(
                        "dg_dots({q}, {period}, {salt}, {:?}, {density:?}, {scale:?} * zoom, {}, {stretch:?})",
                        radius / scale,
                        vec2(axis)
                    );
                    if *twinkle > 0.0 {
                        animated = true;
                        format!(
                            "dg_twinkle({q}, {period}, {salt}, t, {twinkle:?}, {:?}, {scale:?} * zoom, {dots})",
                            radius / scale
                        )
                    } else {
                        dots
                    }
                }
                Field::Motion { speed, zoom_speed } if matches!(target, Target::Canvas) => {
                    pan = true;
                    zoom = true;
                    format!(
                        "smoothstep(0.0, 1.0, length(pan * zoom / {speed:?}) + abs(zoomSpeed / {zoom_speed:?}))"
                    )
                }
                Field::Motion { .. } => "0.0".to_owned(),
                Field::Contours {
                    source,
                    count,
                    width,
                } => format!("dg_contours({}, {count:?}, {width:?})", id(source)),
                Field::Ramp {
                    source,
                    low,
                    high,
                    invert,
                } => {
                    let prefix = if *invert { "1.0 - " } else { "" };
                    format!("{prefix}smoothstep({low:?}, {high:?}, {})", id(source))
                }
                Field::Mix { a, b, weight } => format!("mix({}, {}, {weight:?})", id(a), id(b)),
            };
            let (lo, hi) = ranges[name];
            let mut guards = Vec::new();
            if lo > 0.0 {
                guards.push(format!("zoom > {lo:?}"));
            }
            if hi.is_finite() {
                guards.push(format!("zoom < {hi:?}"));
            }
            nodes.insert(name, (expr, guards));
        }
        writeln!(
            gl,
            "    vec3 c = {};\n    vec3 paint;",
            rgb(&self.background)?
        )?;
        let mut body = Body {
            scene: self,
            ids: &ids,
            nodes,
            done: BTreeSet::new(),
            gl,
        };
        // Derivatives are undefined inside pixel-dependent branches.
        for &name in &order {
            if matches!(self.fields[name], Field::Contours { .. }) {
                body.field(name, None)?;
            }
        }
        for (i, l) in self.layers.iter().enumerate() {
            if l.narrow() {
                body.field(&l.field, None)?;
                writeln!(
                    body.gl,
                    "    float span{i} = 0.0005;\n#ifdef DG_DERIVATIVES\n    span{i} = max(0.0005, fwidth({}));\n#endif",
                    id(&l.field)
                )?;
            }
        }
        body.layers(self.layers.len())?;
        let mut gl = body.gl;
        if matches!(target, Target::Canvas) {
            if !self.zones.is_empty() || self.halo.is_some() {
                gl.push_str("    p = world;\n");
            }
            for z in &self.zones {
                let d = frame(z.center, z.size);
                writeln!(
                    gl,
                    "    {{ float d = {d}; c = mix(c, {}, 0.11*(1.0-smoothstep(-80.0,100.0,d)) + 0.28*exp(-abs(d)*0.45)); }}",
                    rgb(&z.tint)?
                )?;
            }
            if let Some(h) = &self.halo {
                let mut visible: Vec<_> = windows
                    .iter()
                    .filter(|w| !w.is_widget && !w.suspended)
                    .collect();
                visible.sort_by_key(|w| (!w.is_focused, w.id));
                for w in visible.into_iter().take(32).rev() {
                    let d = frame(w.position, w.size);
                    let tint = rgb(if w.is_focused { &h.focus } else { &h.color })?;
                    writeln!(
                        gl,
                        "    {{ float d = abs({d}); c = mix(c, {tint}, {:?} * (0.65*exp(-3.0*d/{:?}) + 0.35*exp(-d*0.4))); }}",
                        h.opacity, h.radius
                    )?;
                }
            }
        }
        if styled {
            gl.push_str("    c = dg_grade(c);\n");
        }
        gl.push_str("    return clamp(c,0.0,1.0);\n}\n");
        gl.push_str("\nvec3 dg_view(vec2 p, float t, vec2 pan, float zoomSpeed, float zoom, vec2 cameraCenter) {\n    return dg_paint(p,t,pan,zoomSpeed,zoom,cameraCenter,p);\n}\n");
        gl.push_str("\nvec3 dg_scene(vec2 p, float t, vec2 pan, float zoomSpeed) {\n    return dg_view(p,t,pan,zoomSpeed,1.0,vec2(0.0));\n}\n");
        Ok(Program {
            functions: gl,
            animated: animated && (interactive || self.style.speed > 0.0),
            pan,
            zoom,
            view_zoom: canvas,
            parallax,
            panorama,
            vertical_parallax: self.vertical_parallax,
            cyclic: self.cyclic,
        })
    }
}
