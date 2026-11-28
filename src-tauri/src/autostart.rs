use std::{env, fs, path::{Path, PathBuf}};

#[cfg(not(target_os = "macos"))]
fn entry_path() -> Result<PathBuf, String> {
    let base = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .ok_or("Cannot find the user configuration directory")?;
    Ok(base.join("autostart/linux-download-manager.desktop"))
}

#[cfg(not(target_os = "macos"))]
fn enabled_at(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|s| !s.lines().any(|line|
        matches!(line.trim(), "Hidden=true" | "X-GNOME-Autostart-enabled=false")))
}

pub fn enabled() -> bool {
    entry_path().is_ok_and(|p| enabled_at(&p))
}

#[cfg(not(target_os = "macos"))]
fn write_entry(path: &Path, executable: &Path, enabled: bool) -> Result<(), String> {
    if !enabled {
        return match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Could not disable login startup: {e}")),
        };
    }
    let raw = executable.to_str().ok_or("Executable path is not valid UTF-8")?;
    if raw.contains(['\n', '\r']) { return Err("Unsupported executable path".into()); }
    // Escape Exec arguments first, then desktop-entry string backslashes.
    let mut quoted = String::new();
    for c in raw.chars() {
        if matches!(c, '\\' | '"' | '$' | '`') { quoted.push('\\'); }
        if c == '%' { quoted.push('%'); }
        quoted.push(c);
    }
    let exec = quoted.replace('\\', "\\\\");
    let contents = format!("[Desktop Entry]\nType=Application\nName=Linux Download Manager\nExec=\"{exec}\"\nTerminal=false\nX-GNOME-Autostart-enabled=true\n");
    let parent = path.parent().ok_or("Invalid autostart path")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temp = path.with_extension("desktop.tmp");
    fs::write(&temp, contents).map_err(|e| format!("Could not save login startup: {e}"))?;
    fs::rename(temp, path).map_err(|e| format!("Could not enable login startup: {e}"))
}

pub fn set_enabled(value: bool) -> Result<(), String> {
    let appimage = if cfg!(target_os = "macos") { None } else { env::var_os("APPIMAGE") };
    let executable = appimage.map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .map(Ok).unwrap_or_else(env::current_exe).map_err(|e| e.to_string())?;
    write_entry(&entry_path()?, &executable, value)
}

// macOS: a per-user LaunchAgent starts the app hidden at login.
#[cfg(target_os = "macos")]
const AGENT_LABEL: &str = "com.eko.macdownloadmanager";

#[cfg(target_os = "macos")]
fn entry_path() -> Result<PathBuf, String> {
    let home = env::var_os("HOME").map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("Cannot find the home directory")?;
    Ok(home.join(format!("Library/LaunchAgents/{AGENT_LABEL}.plist")))
}

#[cfg(target_os = "macos")]
fn enabled_at(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|s| s.contains("<key>RunAtLoad</key>") && !s.contains("<key>Disabled</key>"))
}

#[cfg(target_os = "macos")]
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(target_os = "macos")]
fn write_entry(path: &Path, executable: &Path, enabled: bool) -> Result<(), String> {
    if !enabled {
        return match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Could not disable login startup: {e}")),
        };
    }
    let raw = executable.to_str().ok_or("Executable path is not valid UTF-8")?;
    if raw.contains(['\n', '\r']) { return Err("Unsupported executable path".into()); }
    let contents = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n<dict>\n\
\t<key>Label</key>\n\t<string>{AGENT_LABEL}</string>\n\
\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{}</string>\n\t\t<string>--background</string>\n\t</array>\n\
\t<key>RunAtLoad</key>\n\t<true/>\n\
\t<key>ProcessType</key>\n\t<string>Interactive</string>\n\
</dict>\n</plist>\n",
        xml_escape(raw)
    );
    let parent = path.parent().ok_or("Invalid autostart path")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temp = path.with_extension("plist.tmp");
    fs::write(&temp, contents).map_err(|e| format!("Could not save login startup: {e}"))?;
    fs::rename(temp, path).map_err(|e| format!("Could not enable login startup: {e}"))
}

#[cfg(test)]
#[cfg(not(target_os = "macos"))]
mod tests {
    use super::*;
    #[test]
    fn login_startup_can_be_enabled_disabled_and_reenabled() {
        let root = env::temp_dir().join(format!("ldm-autostart-{}", std::process::id()));
        let path = root.join("autostart/linux-download-manager.desktop");
        assert!(!enabled_at(&path));
        write_entry(&path, Path::new("/home/test user/LDM"), true).unwrap();
        assert!(enabled_at(&path));
        assert!(fs::read_to_string(&path).unwrap().contains("Exec=\"/home/test user/LDM\""));
        fs::write(&path, "[Desktop Entry]\nHidden=true\n").unwrap();
        assert!(!enabled_at(&path));
        write_entry(&path, Path::new("/home/test user/LDM"), true).unwrap();
        assert!(enabled_at(&path));
        write_entry(&path, Path::new("/unused"), false).unwrap();
        write_entry(&path, Path::new("/unused"), false).unwrap();
        assert!(!path.exists());
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
#[cfg(target_os = "macos")]
mod mac_tests {
    use super::*;
    #[test]
    fn launch_agent_can_be_enabled_disabled_and_reenabled() {
        let root = env::temp_dir().join(format!("ldm-agent-{}", std::process::id()));
        let path = root.join("LaunchAgents/com.eko.macdownloadmanager.plist");
        assert!(!enabled_at(&path));
        write_entry(&path, Path::new("/Applications/Mac Download Manager.app/Contents/MacOS/a&b"), true).unwrap();
        assert!(enabled_at(&path));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("<string>/Applications/Mac Download Manager.app/Contents/MacOS/a&amp;b</string>"));
        assert!(text.contains("<string>--background</string>"));
        write_entry(&path, Path::new("/unused"), false).unwrap();
        write_entry(&path, Path::new("/unused"), false).unwrap();
        assert!(!path.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
