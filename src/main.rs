mod background;
mod demo;
mod ipc;
mod render;
mod ui;

use anyhow::{Context, Result, bail, ensure};
use driftgen_core::{Scene, Target, Window, plan};
use pico_args::Arguments;
use render::View;
use std::{fs, io::Write, path::Path};
use tempfile::NamedTempFile;

const HELP: &str = "\
driftgen — процедурные фоны и зоны driftwm

  driftgen ui [--no-open] [--port N]
  driftgen demo СЦЕНА [--seed N] [--still] [--check]
  driftgen enable СЦЕНА [--seed N] [--still] [--watch]
  driftgen restore
  driftgen shader СЦЕНА -o ФАЙЛ.glsl [--seed N] [--still] [--state ИСТОЧНИК]
  driftgen preview СЦЕНА -o ФАЙЛ.png [--seed N] [--size ШxВ] [--time СЕК]
                   [--center X,Y] [--zoom К] [--pan VX,VY] [--zoom-speed V]
                   [--state ИСТОЧНИК] [--planned]
  driftgen tile СЦЕНА -o ФАЙЛ.png [--seed N] [--size ШxВ] [--time СЕК]
  driftgen watch СЦЕНА -o ФАЙЛ.glsl [--seed N] [--still] [--reload]
  driftgen layout СЦЕНА [--state ИСТОЧНИК] [--apply]

ИСТОЧНИК — live или файл JSON от driftwm msg --json state.
По умолчанию layout читает live и выводит план. --apply доступен только с live.
watch следит за окнами через IPC. --reload вызывает reload-config после записи.
preview по умолчанию 1600x900 с центром 0,0 (Y вверх). tile по умолчанию 2048x2048.
enable сохраняет исходный config.toml и меняет фон, restore возвращает прежний фон.
--watch обновляет подсветку окон. Реакция на движение камеры работает и без него.
ui открывает локальный редактор. Фон меняется только по кнопке «Применить».
Выходной файл заменяется атомарно.
";

fn finish(args: Arguments) -> Result<()> {
    let rest = args.finish();
    ensure!(rest.is_empty(), "лишние аргументы {rest:?}");
    Ok(())
}

fn write(path: &Path, fill: impl FnOnce(&mut fs::File) -> Result<()>) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    fill(tmp.as_file_mut())?;
    tmp.persist(path)?;
    println!("{}", path.display());
    Ok(())
}

fn load(state: Option<&str>) -> Result<Vec<Window>> {
    Ok(state.map(ipc::snapshot).transpose()?.unwrap_or_default())
}

fn compile(scene: &Scene, windows: &[Window], still: bool) -> Result<String> {
    let mut program = scene.compile(Target::Canvas, windows)?;
    if still {
        program.freeze();
    }
    Ok(program.driftwm())
}

fn main() -> Result<()> {
    let mut args = Arguments::from_env();
    if args.contains(["-h", "--help"]) {
        print!("{HELP}");
        return Ok(());
    }
    let Some(command) = args.subcommand()? else {
        finish(args)?;
        print!("{HELP}");
        return Ok(());
    };
    if command == "ui" {
        let open = !args.contains("--no-open");
        let port = args.opt_value_from_str("--port")?.unwrap_or(0);
        finish(args)?;
        return ui::run(port, open);
    }
    if command == "restore" {
        finish(args)?;
        return background::set(None, None);
    }
    ensure!(
        matches!(
            command.as_str(),
            "layout" | "demo" | "enable" | "shader" | "watch" | "preview" | "tile"
        ),
        "неизвестная команда {command:?}\n{HELP}"
    );
    let input: String = args.free_from_str()?;
    let mut scene = Scene::parse(&fs::read_to_string(&input).with_context(|| input.clone())?)
        .with_context(|| input.clone())?;
    if command == "layout" {
        let source = args
            .opt_value_from_str::<_, String>("--state")?
            .unwrap_or_else(|| "live".into());
        let apply = args.contains("--apply");
        finish(args)?;
        ensure!(
            !apply || source == "live",
            "--apply требует актуального состояния live"
        );
        let windows = ipc::snapshot(&source)?;
        let moves = plan(&scene, &windows)?;
        println!(
            "{} перемещений ({})",
            moves.len(),
            if apply {
                "применение"
            } else {
                "план"
            }
        );
        for m in &moves {
            println!("#{}  {:?} → {:?}  {}", m.id, m.from, m.to, m.zone);
        }
        if apply && !moves.is_empty() {
            ipc::apply(windows, &moves)?;
        }
        return Ok(());
    }

    if let Some(seed) = args.opt_value_from_str("--seed")? {
        scene.seed = seed;
    }
    if command == "demo" || command == "enable" {
        let still = args.contains("--still");
        let check = command == "demo" && args.contains("--check");
        let follow = command == "enable" && args.contains("--watch");
        finish(args)?;
        if command == "demo" {
            return demo::run(&compile(&scene, &[], still)?, check);
        }
        ensure!(
            !follow || scene.halo.is_some(),
            "--watch требует секцию [halo]"
        );
        let shader = compile(&scene, &ipc::snapshot("live")?, still)?;
        background::set(Some(&shader), None)?;
        if follow {
            return background::follow(shader, |windows| compile(&scene, windows, still));
        }
        return Ok(());
    }

    let output: String = args.value_from_str(["-o", "--output"])?;
    let path = Path::new(&output);
    if path.exists() {
        ensure!(
            path.canonicalize()? != fs::canonicalize(&input)?,
            "выход совпадает со сценой"
        );
    }

    match command.as_str() {
        "shader" | "watch" => {
            ensure!(
                path.extension().is_some_and(|s| s == "glsl"),
                "ожидается файл .glsl"
            );
            let watch = command == "watch";
            let reload = watch && args.contains("--reload");
            let still = args.contains("--still");
            let state: Option<String> = if watch {
                None
            } else {
                args.opt_value_from_str("--state")?
            };
            finish(args)?;
            let emit = |windows: &[Window]| -> Result<()> {
                let shader = compile(&scene, windows, still)?;
                if watch && fs::read_to_string(path).is_ok_and(|s| s == shader) {
                    return Ok(());
                }
                write(path, |out| Ok(out.write_all(shader.as_bytes())?))?;
                if reload {
                    ipc::reload()?;
                }
                Ok(())
            };
            if watch {
                ensure!(scene.halo.is_some(), "watch требует секцию [halo]");
                ipc::watch(emit)
            } else {
                emit(&load(state.as_deref())?)
            }
        }
        "preview" | "tile" => {
            ensure!(
                path.extension().is_some_and(|s| s == "png"),
                "ожидается файл .png"
            );
            let tile = command == "tile";
            let dims: String = args.opt_value_from_str("--size")?.unwrap_or_else(|| {
                if tile {
                    "2048x2048".into()
                } else {
                    "1600x900".into()
                }
            });
            let (w, h) = dims.split_once('x').context("пример --size 1920x1080")?;
            let size = [w.parse()?, h.parse()?];
            let time = args.opt_value_from_str("--time")?.unwrap_or(0.0);
            let mut view = View {
                size,
                time,
                zoom: 1.0,
                origin: [0.0, 0.0],
                pan: [0.0, 0.0],
                zoom_speed: 0.0,
            };
            let (target, windows) = if tile {
                finish(args)?;
                (Target::Tile(size), vec![])
            } else {
                let center: String = args
                    .opt_value_from_str("--center")?
                    .unwrap_or_else(|| "0,0".into());
                let (x, y) = center.split_once(',').context("пример --center -250,100")?;
                view.zoom = args.opt_value_from_str("--zoom")?.unwrap_or(1.0);
                if let Some(pan) = args.opt_value_from_str::<_, String>("--pan")? {
                    let (vx, vy) = pan.split_once(',').context("пример --pan 900,-300")?;
                    view.pan = [vx.parse()?, vy.parse()?];
                }
                view.zoom_speed = args.opt_value_from_str("--zoom-speed")?.unwrap_or(0.0);
                view.origin = [
                    x.parse::<f32>()? - size[0] as f32 / (2.0 * view.zoom),
                    -y.parse::<f32>()? - size[1] as f32 / (2.0 * view.zoom),
                ];
                let planned = args.contains("--planned");
                let source: Option<String> = args.opt_value_from_str("--state")?;
                finish(args)?;
                ensure!(!planned || source.is_some(), "--planned требует --state");
                let mut windows = load(source.as_deref())?;
                if planned {
                    for m in plan(&scene, &windows)? {
                        if let Some(w) = windows.iter_mut().find(|w| w.id == m.id) {
                            w.position = m.to;
                        }
                    }
                }
                (Target::Canvas, windows)
            };
            let shader = scene.compile(target, &windows)?.driftwm();
            let data = render::pixels(&shader, view)?;
            write(path, |file| render::encode(file, view, &data))
        }
        _ => bail!("неизвестная команда {command:?}\n{HELP}"),
    }
}
