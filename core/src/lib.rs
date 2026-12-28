//! Driftgen's pure scene compiler and layout planner. No GPU, filesystem or IPC.
mod layout;
mod shader;
mod style;

pub use layout::{Move, Window, plan};
pub use shader::{Program, Target};
pub use style::Style;

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// One scene owns reusable scalar fields, an ordered paint stack and optional zones.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub version: u8,
    pub seed: u64,
    pub background: String,
    /// Keep a horizon in view while the camera crosses an unbounded landscape.
    #[serde(default)]
    pub panorama: bool,
    /// None preserves the bounded vertical travel of landscape panoramas.
    pub vertical_parallax: Option<bool>,
    pub object_grid: Option<ObjectGrid>,
    /// Close velocity tracks over the compositor's 4096-second time cycle.
    #[serde(default)]
    pub cyclic: bool,
    #[serde(default)]
    pub style: Style,
    #[serde(default)]
    pub fields: BTreeMap<String, Field>,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub zones: Vec<Zone>,
    pub halo: Option<Halo>,
}

/// Move radial fields together. Only repeat them when spacing is specified.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectGrid {
    pub spacing: Option<[f32; 2]>,
    pub parallax: f32,
    #[serde(default)]
    pub velocity: [f32; 2],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Field {
    Lensing {
        center: [f32; 2],
        radius: f32,
        strength: f32,
    },
    BlackHole {
        center: [f32; 2],
        radius: f32,
        component: HolePart,
        #[serde(default)]
        tilt: f32,
        #[serde(default = "one")]
        speed: f32,
    },
    Planet {
        center: [f32; 2],
        radius: f32,
        component: PlanetPart,
        #[serde(default)]
        tilt: f32,
        #[serde(default)]
        speed: f32,
        /// Direction to the light in screen space, degrees clockwise from right.
        #[serde(default)]
        light: f32,
    },
    /// Sun, moon or halo, falling from 1 at the centre to 0 at the radius.
    Radial {
        center: [f32; 2],
        radius: f32,
    },
    /// Vertical ramp, optionally displaced by a one-dimensional profile.
    Horizon {
        level: f32,
        width: f32,
        #[serde(default)]
        amplitude: f32,
        #[serde(default = "one")]
        scale: f32,
        #[serde(default = "one_octave")]
        octaves: u8,
        #[serde(default = "one")]
        parallax: f32,
    },
    Clouds {
        scale: f32,
        #[serde(default)]
        velocity: [f32; 2],
        #[serde(default = "one")]
        parallax: f32,
    },
    Cells {
        scale: f32,
        metric: CellMetric,
        warp: Option<Warp>,
        #[serde(default)]
        velocity: [f32; 2],
        #[serde(default = "one")]
        parallax: f32,
    },
    /// Fractal noise in world pixels. Optional displacement sources are centered on 0.5.
    Noise {
        lens: Option<String>,
        scale: f32,
        octaves: u8,
        #[serde(default)]
        velocity: [f32; 2],
        #[serde(default)]
        drift: f32,
        #[serde(default = "one")]
        parallax: f32,
        warp: Option<Warp>,
    },
    /// A sparse set of variable-size, soft points, one candidate per lattice cell.
    Dots {
        lens: Option<String>,
        #[serde(default)]
        twinkle: f32,
        scale: f32,
        radius: f32,
        density: f32,
        /// Ratio of length to width along velocity, e.g. for falling rain.
        #[serde(default = "one")]
        stretch: f32,
        #[serde(default)]
        velocity: [f32; 2],
        #[serde(default)]
        drift: f32,
        #[serde(default = "one")]
        parallax: f32,
    },
    /// Smooth response to pan and zoom. Zero at rest, one at the supplied speeds.
    Motion {
        speed: f32,
        zoom_speed: f32,
    },
    Contours {
        source: String,
        count: f32,
        width: f32,
    },
    Ramp {
        source: String,
        low: f32,
        high: f32,
        #[serde(default)]
        invert: bool,
    },
    Mix {
        a: String,
        b: String,
        weight: f32,
    },
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HolePart {
    Shadow,
    Disk,
    PhotonRing,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanetPart {
    Mask,
    Surface,
    Rocky,
    Atmosphere,
    Rings,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellMetric {
    Distance,
    Edge,
    Facet,
}

fn one_octave() -> u8 {
    1
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Warp {
    pub x: String,
    pub y: String,
    pub amount: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub field: String,
    pub mask: Option<String>,
    pub stops: Vec<(f32, String)>,
    #[serde(default)]
    pub blend: Blend,
    #[serde(default = "one")]
    pub opacity: f32,
    /// Opacity rises from zero to one over this interval in log zoom.
    pub fade_in: Option<[f32; 2]>,
}
fn one() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    #[default]
    Normal,
    Add,
    Multiply,
    Screen,
}

/// Zone centers are in driftwm IPC coordinates (Y up). Size is the full extent.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub name: String,
    pub center: [i32; 2],
    pub size: [u32; 2],
    pub gap: u32,
    pub apps: Vec<String>,
    pub tint: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Halo {
    pub color: String,
    pub focus: String,
    pub radius: f32,
    pub opacity: f32,
}

fn color(s: &str) -> Result<u32> {
    ensure!(
        s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()),
        "expected #rrggbb, got {s:?}"
    );
    Ok(u32::from_str_radix(&s[1..], 16)?)
}

fn unit(n: f32) -> bool {
    (0.0..=1.0).contains(&n)
}

impl Field {
    fn lens(&self) -> Option<&str> {
        match self {
            Self::Noise { lens, .. } | Self::Dots { lens, .. } => lens.as_deref(),
            _ => None,
        }
    }

    fn inputs(&self) -> Vec<&str> {
        let mut inputs: Vec<&str> = match self {
            Self::Noise { warp: Some(w), .. } | Self::Cells { warp: Some(w), .. } => {
                vec![&w.x, &w.y]
            }
            Self::Mix { a, b, .. } => vec![a, b],
            Self::Contours { source, .. } | Self::Ramp { source, .. } => vec![source],
            _ => vec![],
        };
        inputs.extend(self.lens());
        inputs
    }

    fn validate(&self) -> Result<()> {
        if let Self::BlackHole { tilt, speed, .. } | Self::Planet { tilt, speed, .. } = self {
            ensure!(
                tilt.is_finite() && speed.abs() <= 4.0,
                "invalid tilt or speed"
            );
        }
        if let Self::Planet { light, .. } = self {
            ensure!(light.is_finite(), "invalid light angle");
        }
        if let Self::Lensing { strength, .. } = self {
            ensure!(unit(*strength), "lens strength must be in 0..1");
        }
        if let Self::Noise {
            scale, parallax, ..
        }
        | Self::Dots {
            scale, parallax, ..
        }
        | Self::Clouds {
            scale, parallax, ..
        }
        | Self::Cells {
            scale, parallax, ..
        }
        | Self::Horizon {
            scale, parallax, ..
        } = self
        {
            ensure!((1.0..=100_000.0).contains(scale), "scale must be 1..100000");
            ensure!((0.0..=2.0).contains(parallax), "parallax must be in 0..2");
        }
        if let Self::Noise { velocity, .. }
        | Self::Dots { velocity, .. }
        | Self::Clouds { velocity, .. }
        | Self::Cells { velocity, .. } = self
        {
            ensure!(
                velocity.iter().all(|x| x.abs() <= 1000.0),
                "invalid velocity"
            );
        }
        if let Self::Noise { drift, .. } | Self::Dots { drift, .. } = self {
            ensure!(drift.abs() <= 1000.0, "drift must be in -1000..1000");
        }
        if let Self::Noise { warp: Some(w), .. } | Self::Cells { warp: Some(w), .. } = self {
            ensure!(w.amount.abs() <= 100_000.0, "invalid warp amount");
        }
        match self {
            Self::Radial { radius, center }
            | Self::Lensing { radius, center, .. }
            | Self::Planet { radius, center, .. }
            | Self::BlackHole { radius, center, .. } => ensure!(
                (1.0..=100000.0).contains(radius) && center.iter().all(|x| x.abs() <= 100000.0),
                "invalid radial field"
            ),
            Self::Horizon {
                level,
                width,
                amplitude,
                octaves,
                ..
            } => ensure!(
                level.abs() <= 100000.0
                    && (0.1..=100000.0).contains(width)
                    && amplitude.abs() <= 100000.0
                    && (1..=8).contains(octaves),
                "invalid horizon"
            ),
            Self::Cells { .. } | Self::Clouds { .. } => {}
            Self::Motion { speed, zoom_speed } => {
                ensure!(
                    (1.0..=100000.0).contains(speed) && (0.01..=1000.0).contains(zoom_speed),
                    "invalid motion thresholds"
                );
            }
            Self::Noise { octaves, .. } => {
                ensure!((1..=8).contains(octaves), "octaves must be 1..8");
            }
            Self::Dots {
                density,
                twinkle,
                radius,
                stretch,
                scale,
                ..
            } => ensure!(
                unit(*density)
                    && unit(*twinkle)
                    && *radius > 0.0
                    && *radius <= scale * 0.24
                    && (1.0..=64.0).contains(stretch),
                "invalid density, radius (max 24% of scale) or stretch (1..64)"
            ),
            Self::Contours { count, width, .. } => ensure!(
                (0.1..=256.0).contains(count) && (0.001..=0.5).contains(width),
                "invalid contour width or count"
            ),
            Self::Ramp { low, high, .. } => ensure!(
                unit(*low) && unit(*high) && high > low,
                "expected 0 <= low < high <= 1"
            ),
            Self::Mix { weight, .. } => ensure!(unit(*weight), "invalid weight"),
        }
        Ok(())
    }
}

impl Scene {
    pub fn parse(source: &str) -> Result<Self> {
        let scene: Self = toml::from_str(source)?;
        scene.validate()?;
        Ok(scene)
    }

    // Bound the offset of every component together, including the outer lens.
    fn object_extent(&self) -> f32 {
        self.fields
            .values()
            .map(|field| match field {
                Field::Radial { radius, .. } => *radius,
                Field::Lensing { radius, .. } | Field::BlackHole { radius, .. } => 5.0 * radius,
                Field::Planet { radius, .. } => 2.2 * radius,
                _ => 0.0,
            })
            .fold(0.0, f32::max)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1,
            "unsupported scene version {}",
            self.version
        );
        color(&self.background)?;
        self.style.validate()?;
        ensure!(
            self.panorama || (self.vertical_parallax.is_none() && self.object_grid.is_none()),
            "vertical_parallax and object_grid require panorama"
        );
        if let Some(grid) = &self.object_grid {
            ensure!(
                (0.0..=2.0).contains(&grid.parallax)
                    && grid.velocity.iter().all(|v| v.abs() <= 1000.0),
                "invalid object grid"
            );
            if let Some(spacing) = grid.spacing {
                let margin = self.object_extent();
                ensure!(
                    spacing
                        .iter()
                        .all(|v| (1.0..=100_000.0).contains(v) && margin <= 0.5 * v),
                    "invalid spacing or object exceeds grid cell"
                );
            }
        }
        ensure!(
            self.fields.len() <= 128 && self.layers.len() <= 128 && self.zones.len() <= 64,
            "scene exceeds the field, layer or zone limit"
        );
        for (name, field) in &self.fields {
            if let Some(lens) = field.lens() {
                ensure!(
                    matches!(self.fields.get(lens), Some(Field::Lensing { .. })),
                    "field {name:?} needs a lensing field, got {lens:?}"
                );
            }
            field
                .validate()
                .with_context(|| format!("field {name:?}"))?;
        }
        let mut apps = BTreeSet::new();
        let mut zones = BTreeSet::new();
        for z in &self.zones {
            color(&z.tint)?;
            ensure!(
                !z.name.trim().is_empty() && zones.insert(&z.name),
                "invalid or duplicate zone name {:?}",
                z.name
            );
            ensure!(
                z.gap <= 10000
                    && z.size.iter().all(|&s| s > 2 * z.gap && s <= 1_000_000)
                    && z.center.iter().all(|c| c.unsigned_abs() <= 16_000_000),
                "invalid bounds for zone {}",
                z.name
            );
            for app in &z.apps {
                ensure!(
                    !app.trim().is_empty() && apps.insert(app.to_ascii_lowercase()),
                    "invalid or repeated app {app:?}"
                );
            }
        }
        if let Some(h) = &self.halo {
            color(&h.color)?;
            color(&h.focus)?;
            ensure!(
                (1.0..=10000.0).contains(&h.radius) && unit(h.opacity),
                "invalid halo"
            );
        }
        for (i, layer) in self.layers.iter().enumerate() {
            if let Some([low, high]) = layer.fade_in {
                ensure!(
                    low >= 0.001 && high <= 100.0 && low < high,
                    "layer {i} needs 0.001 <= fade_in[0] < fade_in[1] <= 100"
                );
            }
            ensure!(
                unit(layer.opacity) && (1..=32).contains(&layer.stops.len()),
                "invalid layer {i}"
            );
            let mut last = -1.0;
            for (p, col) in &layer.stops {
                ensure!(
                    unit(*p) && *p > last,
                    "layer {i} needs strictly increasing stops in [0,1]"
                );
                color(col)?;
                last = *p;
            }
        }
        self.order()?;
        Ok(())
    }

    // Visit roots first. Check disconnected subgraphs too, but omit them from output.
    fn order(&self) -> Result<Vec<&str>> {
        fn visit<'a>(
            scene: &'a Scene,
            name: &'a str,
            stack: &mut BTreeSet<&'a str>,
            done: &mut Vec<&'a str>,
        ) -> Result<()> {
            if done.contains(&name) {
                return Ok(());
            }
            ensure!(stack.insert(name), "cycle at field {name:?}");
            let node = scene
                .fields
                .get(name)
                .with_context(|| format!("unknown field {name:?}"))?;
            for input in node.inputs() {
                visit(scene, input, stack, done)?;
            }
            stack.remove(name);
            done.push(name);
            Ok(())
        }
        let mut stack = BTreeSet::new();
        let mut done = Vec::new();
        for layer in &self.layers {
            visit(self, &layer.field, &mut stack, &mut done)?;
            if let Some(mask) = &layer.mask {
                visit(self, mask, &mut stack, &mut done)?;
            }
        }
        let live = done.len();
        for name in self.fields.keys() {
            visit(self, name, &mut stack, &mut done)?;
        }
        done.truncate(live);
        Ok(done)
    }
}
