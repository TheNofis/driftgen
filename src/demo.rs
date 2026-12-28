use anyhow::{Context, Result, ensure};
use std::fs;
use std::process::Command;

const CONFIG: &str = r#"
autostart = []

[xwayland]
enabled = false

[bindings]
disable_defaults = ["keys"]

[keybindings]
"Escape" = "quit"

[background]
type = "shader"
animate_fps = 0
"#;

/// Keep both files alive only while the nested compositor is running.
pub fn run(shader: &str, check_only: bool) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let shader_file = dir.path().join("scene.glsl");
    let config_file = dir.path().join("config.toml");
    fs::write(&shader_file, shader)?;
    let path = serde_json::to_string(&shader_file.canonicalize()?)?;
    fs::write(&config_file, format!("{CONFIG}path = {path}\n"))?;
    let mut command = Command::new("driftwm");
    command
        .arg("--backend")
        .arg("winit")
        .arg("--config")
        .arg(config_file);
    if check_only {
        crate::render::check(shader)?;
        command.arg("--check-config");
    } else {
        if std::env::var_os("RUST_LOG").is_none() {
            command.env("RUST_LOG", "warn");
        }
        eprintln!("Тяни фон левой кнопкой, меняй масштаб колесом. Esc для выхода.");
    }
    ensure!(
        command
            .status()
            .context("не удалось запустить driftwm")?
            .success(),
        "driftwm завершился с ошибкой"
    );
    Ok(())
}
