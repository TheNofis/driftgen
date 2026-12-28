//! Explicit opt-in installation. Keep one original, even across scene switches.
use crate::{ipc, render, write};
use anyhow::{Context, Result, ensure};
use driftgen_core::Window;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};
use tempfile::NamedTempFile;
use toml_edit::{DocumentMut, Item, Table, value};

fn config_dir() -> Result<PathBuf> {
    let dir = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .context("не найдена папка конфигурации")?;
    Ok(dir.join("driftwm"))
}

pub const MAX_FPS: u32 = 1000;

pub fn animate_fps() -> Result<u32> {
    let doc: DocumentMut = fs::read_to_string(config_dir()?.join("config.toml"))?.parse()?;
    Ok(doc
        .get("background")
        .and_then(|bg| bg.get("animate_fps"))
        .and_then(Item::as_integer)
        .unwrap_or(0)
        .clamp(0, i64::from(MAX_FPS)) as u32)
}

fn configure(doc: &mut DocumentMut, path: &Path, installed: bool, fps: Option<u32>) -> Result<()> {
    if !installed {
        let mut bg = Table::new();
        bg["type"] = value("shader");
        bg["path"] = value(path.to_str().context("путь должен быть в UTF-8")?);
        bg["animate_fps"] = doc
            .get("background")
            .and_then(|old| old.get("animate_fps"))
            .cloned()
            .unwrap_or_else(|| value(0));
        doc["background"] = Item::Table(bg);
    }
    if let Some(fps) = fps {
        doc["background"]["animate_fps"] = value(i64::from(fps));
    }
    Ok(())
}

fn active(doc: &DocumentMut, shader: &Path) -> bool {
    let Some(bg) = doc.get("background").and_then(Item::as_table_like) else {
        return false;
    };
    bg.get("type").and_then(Item::as_str) == Some("shader")
        && bg.get("path").and_then(Item::as_str) == shader.to_str()
}

/// Stop if another invocation has switched scenes or restored the original.
pub fn follow(mut last: String, compile: impl Fn(&[Window]) -> Result<String>) -> Result<()> {
    let dir = config_dir()?;
    let path = dir.join("driftgen/active.glsl");
    eprintln!("Подсветка окон включена до Ctrl+C.");
    ipc::watch(|windows| {
        let next = compile(windows)?;
        if last == next {
            return Ok(());
        }
        let doc = fs::read_to_string(dir.join("config.toml"))?.parse()?;
        ensure!(
            active(&doc, &path) && fs::read_to_string(&path)? == last,
            "фон изменён, обновление остановлено"
        );
        write(&path, |f| Ok(f.write_all(next.as_bytes())?))?;
        last = next;
        ipc::reload()
    })
}

pub fn set(shader: Option<&str>, fps: Option<u32>) -> Result<()> {
    let dir = config_dir()?;
    let config = dir
        .join("config.toml")
        .canonicalize()
        .context("не найден config.toml driftwm")?;
    let before = fs::read_to_string(&config)?;
    let mut doc: DocumentMut = before.parse()?;
    let output = dir.join("driftgen/active.glsl");
    let backup = dir.join("driftgen/before.toml");
    let installed = active(&doc, &output);
    if let Some(shader) = shader {
        // Fail early if the local driver cannot compile this program.
        render::check(shader)?;
        if installed {
            ensure!(
                backup.is_file(),
                "не найдена резервная копия {}",
                backup.display()
            );
        } else {
            ensure!(
                !backup.exists(),
                "уже есть резервная копия {}. Проверь секцию [background]",
                backup.display()
            );
        }
        configure(&mut doc, &output, installed, fps)?;
        if !installed {
            write(&output, |f| Ok(f.write_all(shader.as_bytes())?))?;
        }
    } else {
        ensure!(installed, "текущий фон не управляется driftgen");
        let original: DocumentMut = fs::read_to_string(&backup)
            .with_context(|| format!("нет копии {}", backup.display()))?
            .parse()?;
        if let Some(bg) = original.get("background") {
            doc["background"] = bg.clone();
        } else {
            doc.remove("background");
        }
    }

    let after = doc.to_string();
    let mut temp =
        NamedTempFile::new_in(config.parent().context("неизвестная папка config.toml")?)?;
    temp.write_all(after.as_bytes())?;
    temp.as_file()
        .set_permissions(fs::metadata(&config)?.permissions())?;
    ensure!(
        Command::new("driftwm")
            .arg("--config")
            .arg(temp.path())
            .arg("--check-config")
            .status()?
            .success(),
        "driftwm отклонил конфигурацию"
    );
    ensure!(
        fs::read_to_string(&config)? == before,
        "config.toml поменялся во время проверки, запись отменена"
    );
    if shader.is_some() && !installed {
        let mut save = NamedTempFile::new_in(dir.join("driftgen"))?;
        save.write_all(before.as_bytes())?;
        save.persist_noclobber(&backup)?;
    }
    if installed && let Some(shader) = shader {
        write(&output, |f| Ok(f.write_all(shader.as_bytes())?))?;
    }
    if before != after {
        temp.persist(&config)?;
    }
    if shader.is_none() {
        fs::remove_file(backup)?;
    }
    ipc::reload().context("файлы сохранены, но не удалось вызвать reload-config")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_configured_fps() -> Result<()> {
        for (config, fps) in [
            ("", 0),
            ("[background]\ntype = \"shader\"", 0),
            ("[background]\nanimate_fps = 60", 60),
            ("background = { animate_fps = 60 }", 60),
        ] {
            let mut doc: DocumentMut = config.parse()?;
            configure(&mut doc, Path::new("/active.glsl"), false, None)?;
            let doc: DocumentMut = doc.to_string().parse()?;
            assert_eq!(doc["background"]["animate_fps"].as_integer(), Some(fps));
        }
        Ok(())
    }

    #[test]
    fn editor_can_change_and_remove_cap_across_scene_switches() -> Result<()> {
        let path = Path::new("/active.glsl");
        let mut doc: DocumentMut = "[background]\nanimate_fps = 30".parse()?;
        configure(&mut doc, path, false, Some(60))?;
        assert!(active(&doc, path));
        doc["background"]["cache_budget_mb"] = value(256);
        configure(&mut doc, path, true, None)?;
        assert_eq!(doc["background"]["animate_fps"].as_integer(), Some(60));
        configure(&mut doc, path, true, Some(0))?;
        assert_eq!(doc["background"]["animate_fps"].as_integer(), Some(0));
        assert_eq!(doc["background"]["cache_budget_mb"].as_integer(), Some(256));
        assert!(active(&doc, path));
        Ok(())
    }
}
