//! Local editor. Only named, bundled scenes can be compiled or installed.
use crate::{background, compile, ipc, render};
use anyhow::{Context, Result, bail, ensure};
use driftgen_core::{Scene, Style};
use serde::Deserialize;
use serde_json::json;
use std::{fs::File, io::Read, process::Command};
use tiny_http::{Header, Method, Request, Response, Server};

struct Preset {
    id: &'static str,
    text: &'static str,
    colors: [&'static str; 5],
}

macro_rules! preset {
    ($id:literal, $($color:literal),+) => {
        Preset {
            id: $id,
            text: include_str!(concat!("../scenes/", $id, ".toml")),
            colors: [$(concat!("#", $color)),+],
        }
    };
}

const SCENES: &[Preset] = &[
    preset!("clouds", "143575", "327ebc", "9bcfe3", "e2ebf5", "fff5db"),
    preset!("summit", "111d31", "334365", "6788a1", "ec9b91", "ffcb95"),
    preset!("dusk", "171e50", "81578d", "dd6680", "ff9f6b", "fff4aa"),
    preset!("storm", "02051b", "13253c", "284e73", "389cae", "bfe9fb"),
    preset!("eclipse", "020408", "14172a", "693411", "fa8038", "fffbe2"),
    preset!(
        "singularity",
        "020408",
        "070d19",
        "14172a",
        "86acd3",
        "fff1d2"
    ),
    preset!("lagoon", "031124", "063757", "076877", "149894", "e0ecc3"),
    preset!("ember", "0d0a11", "5a0d04", "b52105", "ff4707", "fff4a2"),
    preset!("dunes", "30152a", "922727", "e98139", "fcad53", "fff4b1"),
    preset!("prism", "081422", "1b3257", "4f4881", "207889", "75e2c6"),
    preset!("bokeh", "09102c", "155589", "af1d53", "fa8d84", "ffbd6d"),
    preset!("silk", "0b1725", "145560", "67c8b3", "ffe2a1", "d97142"),
    preset!("tidal", "081622", "113b4d", "347e7e", "98b6a4", "b98052"),
    preset!("aurora", "10142b", "352661", "624d88", "39b99c", "cef3be"),
    preset!("flow", "0b172a", "1c2a48", "185866", "75a799", "e5ba79"),
    preset!("studio", "0c101c", "205152", "282332", "704941", "c98c5d"),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    id: String,
    seed: u32,
    #[serde(default)]
    style: Style,
    view: Option<Camera>,
    animate_fps: Option<u32>,
    vertical_parallax: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Camera {
    size: [u32; 2],
    center: [f32; 2],
    zoom: f32,
    time: f32,
}

impl Camera {
    fn view(self) -> Result<render::View> {
        let [w, h] = self.size;
        ensure!(
            (1..=4096).contains(&w) && (1..=4096).contains(&h),
            "invalid image size"
        );
        ensure!(
            self.center.iter().all(|v| v.abs() <= 16_000_000.0),
            "invalid center"
        );
        Ok(render::View {
            size: self.size,
            origin: [
                self.center[0] - w as f32 / (2.0 * self.zoom),
                self.center[1] - h as f32 / (2.0 * self.zoom),
            ],
            zoom: self.zoom,
            time: self.time,
            pan: [0.0; 2],
            zoom_speed: 0.0,
        })
    }
}

impl Edit {
    fn source(&self) -> Result<String> {
        let preset = SCENES
            .iter()
            .find(|s| s.id == self.id)
            .context("Неизвестная сцена")?;
        let mut doc = preset.text.parse::<toml_edit::DocumentMut>()?;
        doc["seed"] = toml_edit::value(i64::from(self.seed));
        if let Some(vertical) = self.vertical_parallax {
            ensure!(
                doc.contains_key("vertical_parallax"),
                "Сцена без настройки вертикального параллакса"
            );
            doc["vertical_parallax"] = toml_edit::value(vertical);
        }
        if self.style != Style::default() {
            let mut table = toml_edit::Table::new();
            for (key, value) in [
                ("scale", self.style.scale),
                ("brightness", self.style.brightness),
                ("saturation", self.style.saturation),
                ("contrast", self.style.contrast),
                ("speed", self.style.speed),
            ] {
                table[key] = toml_edit::value(value.to_string().parse::<f64>()?);
            }
            if let Some(colors) = &self.style.palette {
                table["palette"] = toml_edit::value(colors.iter().collect::<toml_edit::Array>());
            }
            doc["style"] = toml_edit::Item::Table(table);
        }
        Ok(doc.to_string())
    }
}

type Payload = (&'static str, Vec<u8>);
const JSON: &str = "application/json";
const TEXT: &str = "text/plain; charset=utf-8";

fn api(path: &str, data: &[u8]) -> Result<Payload> {
    if path == "/settings" {
        // The editor also runs on machines without a driftwm config.
        let fps = background::animate_fps().unwrap_or(0);
        return Ok((JSON, serde_json::to_vec(&json!({"animate_fps": fps}))?));
    }
    if path == "/catalog" {
        let mut list = Vec::new();
        for preset in SCENES {
            let scene = Scene::parse(preset.text)?;
            let program = scene.interactive()?;
            list.push(
                json!({"id": preset.id, "colors":preset.colors, "seed": scene.seed, "animated": program.animated,
                             "panorama": scene.panorama, "vertical_parallax":scene.vertical_parallax,
                             "shader": program.driftwm()}),
            );
        }
        return Ok((JSON, serde_json::to_vec(&list)?));
    }
    let edit: Edit = serde_json::from_slice(data)?;
    if let Some(fps) = edit.animate_fps {
        ensure!(
            path == "/apply" && fps <= background::MAX_FPS,
            "Недопустимый лимит FPS"
        );
    }
    let source = edit.source()?;
    let scene = Scene::parse(&source)?;
    match path {
        "/preview" => Ok((TEXT, scene.interactive()?.driftwm().into_bytes())),
        "/toml" => Ok((TEXT, source.into_bytes())),
        "/glsl" => Ok((TEXT, compile(&scene, &[], false)?.into_bytes())),
        "/frame" => {
            let view = edit.view.context("Нужны параметры камеры")?.view()?;
            let pixels = render::pixels(&compile(&scene, &[], false)?, view)?;
            let mut png = Vec::new();
            render::encode(&mut png, view, &pixels)?;
            Ok(("image/png", png))
        }
        "/apply" => {
            let windows = ipc::snapshot("live").context("Нет соединения с driftwm")?;
            background::set(Some(&compile(&scene, &windows, false)?), edit.animate_fps)?;
            Ok((TEXT, "Фон применён".as_bytes().to_vec()))
        }
        _ => bail!("Неизвестная команда"),
    }
}

fn header(req: &Request, name: &'static str, value: &str) -> bool {
    req.headers()
        .iter()
        .any(|h| h.field.equiv(name) && h.value.as_str() == value)
}

fn route(req: &mut Request, host: &str, key: &str) -> Result<Payload> {
    ensure!(header(req, "Host", host), "Invalid host");
    if *req.method() == Method::Get {
        let (mime, file) = match req.url() {
            "/" => ("text/html; charset=utf-8", include_str!("../ui/index.html")),
            "/styles.css" => ("text/css", include_str!("../ui/styles.css")),
            "/editor.js" => ("text/javascript", include_str!("../ui/editor.js")),
            "/renderer.js" => ("text/javascript", include_str!("../ui/renderer.js")),
            "/logo.svg" => ("image/svg+xml", include_str!("../ui/logo.svg")),
            _ => bail!("Not found"),
        };
        return Ok((mime, file.as_bytes().to_vec()));
    }
    ensure!(
        *req.method() == Method::Post
            && header(req, "Origin", &format!("http://{host}"))
            && header(req, "X-Driftgen", key)
            && header(req, "Content-Type", JSON),
        "Открой ссылку из терминала DriftGen заново"
    );
    ensure!(
        req.body_length().is_some_and(|n| n <= 4096),
        "Invalid body length"
    );
    let mut body = Vec::new();
    req.as_reader().take(4097).read_to_end(&mut body)?;
    ensure!(body.len() <= 4096, "Request too large");
    api(req.url(), &body)
}

pub fn run(port: u16, open: bool) -> Result<()> {
    let server = Server::http(("127.0.0.1", port)).map_err(anyhow::Error::from_boxed)?;
    let host = server.server_addr().to_string();
    let mut bytes = [0; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let key = format!("{:032x}", u128::from_le_bytes(bytes));
    // The URL fragment is local to the tab and is never part of a GET request.
    let url = format!("http://{host}/#{key}");
    println!("{url}");
    eprintln!("DriftGen запущен локально. Ctrl+C останавливает редактор.");
    if open {
        std::thread::spawn(move || {
            if !Command::new("xdg-open")
                .arg(url)
                .status()
                .is_ok_and(|s| s.success())
            {
                eprintln!("Открой ссылку в браузере вручную.");
            }
        });
    }
    // Serialize writes to driftwm and renders on the shared EGL display.
    for mut req in server.incoming_requests() {
        let (status, (mime, bytes)) = match route(&mut req, &host, &key) {
            Ok(data) => (200, data),
            Err(error) => (400, (TEXT, format!("{error:#}").into_bytes())),
        };
        let mut response = Response::from_data(bytes).with_status_code(status);
        for (name, value) in [
            ("Content-Type", mime),
            ("Cache-Control", "no-store"),
            ("X-Content-Type-Options", "nosniff"),
            ("Referrer-Policy", "no-referrer"),
            (
                "Content-Security-Policy",
                "default-src 'self'; img-src 'self' blob: data:; frame-ancestors 'none'; base-uri 'none'; object-src 'none'",
            ),
        ] {
            response.add_header(Header::from_bytes(name, value).unwrap());
        }
        let _ = req.respond(response);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use tiny_http::TestRequest;

    #[test]
    fn catalog_has_unique_ids_and_reproducible_exports() -> Result<()> {
        let mut ids = std::collections::BTreeSet::new();
        for preset in SCENES {
            assert!(ids.insert(preset.id));
            let original = Scene::parse(preset.text)?;
            let request = serde_json::to_vec(&json!({"id":preset.id, "seed":original.seed}))?;
            assert_eq!(
                api("/glsl", &request)?.1,
                compile(&original, &[], false)?.as_bytes()
            );
            assert_eq!(
                api("/preview", &request)?.1,
                original.interactive()?.driftwm().as_bytes()
            );
        }
        Ok(())
    }

    #[test]
    fn editor_exports_reusable_scene_and_matching_shader() -> Result<()> {
        let data = br##"{"id":"silk","seed":777,"style":{"scale":1.4,"brightness":1.05,
            "saturation":0.61,"contrast":1.2,"speed":0,
            "palette":["#070f1c","#082751","#148190","#55b399","#ffefca"]}}"##;
        let (_, text) = api("/toml", data)?;
        let scene = Scene::parse(std::str::from_utf8(&text)?)?;
        assert_eq!(scene.seed, 777);
        assert_eq!(scene.style.scale, 1.4);
        assert_eq!(scene.style.brightness, 1.05);
        assert_eq!(scene.style.palette.as_ref().unwrap()[2], "#148190");
        let shader = compile(&scene, &[], false)?;
        assert_eq!(api("/glsl", data)?.1, shader.as_bytes());
        assert!(!shader.contains("u_time") && !shader.contains("uniform vec3 dg_adjust"));
        assert!(shader.contains("dg_grade"));
        let live = scene.interactive()?.driftwm();
        assert!(live.contains("u_time") && live.contains("uniform vec3 dg_adjust"));
        Ok(())
    }

    #[test]
    fn editor_accepts_only_known_scenes_and_valid_values() {
        for request in [
            r#"{"id":"../silk","seed":1}"#,
            r#"{"id":"tidal","seed":-5}"#,
            r#"{"id":"flow","seed":1,"shader":"arbitrary"}"#,
            r#"{"id":"flow","seed":1,"style":{"scale":0}}"#,
            r#"{"id":"flow","seed":1,"style":{"speed":4}}"#,
            r##"{"id":"aurora","seed":1,"style":{"palette":["#f00000"]}}"##,
        ] {
            assert!(api("/glsl", request.as_bytes()).is_err());
        }
    }

    #[test]
    fn editor_exports_vertical_parallax_choice() -> Result<()> {
        for vertical in [true, false] {
            let data = serde_json::to_vec(
                &json!({"id":"singularity","seed":315,"vertical_parallax":vertical}),
            )?;
            let scene = Scene::parse(std::str::from_utf8(&api("/toml", &data)?.1)?)?;
            assert_eq!(scene.vertical_parallax, Some(vertical));
            assert_eq!(
                api("/glsl", &data)?.1,
                compile(&scene, &[], false)?.as_bytes()
            );
        }
        assert!(
            api(
                "/toml",
                br#"{"id":"eclipse","seed":922,"vertical_parallax":false}"#
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn editor_rejects_invalid_fps_before_contacting_driftwm() {
        for fps in ["-1", "12.5", "1001", "\"60\""] {
            let request = format!(r#"{{"id":"storm","seed":654,"animate_fps":{fps}}}"#);
            let err = api("/apply", request.as_bytes()).unwrap_err();
            assert!(err.to_string().contains("FPS") || err.is::<serde_json::Error>());
        }
    }

    #[test]
    fn editor_limits_access_to_the_local_session() {
        let host = "127.0.0.1:8000";
        let request = |origin: &str, secret: &str| -> Request {
            TestRequest::new()
                .with_method(Method::Post)
                .with_path("/catalog")
                .with_header(Header::from_bytes("Host", host).unwrap())
                .with_header(Header::from_bytes("Origin", origin).unwrap())
                .with_header(Header::from_bytes("Content-Type", JSON).unwrap())
                .with_header(Header::from_bytes("X-Driftgen", secret).unwrap())
                .with_body("{}")
                .into()
        };
        let local = "http://127.0.0.1:8000";
        assert!(route(&mut request(local, "token"), host, "token").is_ok());
        assert!(route(&mut request(local, "other"), host, "token").is_err());
        assert!(
            route(
                &mut request("http://elsewhere.test", "token"),
                host,
                "token"
            )
            .is_err()
        );
        assert!(route(&mut request(local, "token"), "other", "token").is_err());
    }
}
