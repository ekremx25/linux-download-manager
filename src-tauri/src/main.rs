fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|arg| arg == "--package-firefox-extension") {
        if args.len() != 4 {
            eprintln!("Usage: linux-download-manager --package-firefox-extension FIREFOX_DIR OUTPUT_ZIP");
            std::process::exit(2);
        }
        if let Err(error) = linux_download_manager::package_firefox_extension(
            args[2].as_os_str(), args[3].as_os_str()
        ) {
            eprintln!("Could not package browser extensions: {error}");
            std::process::exit(1);
        }
        return;
    }
    linux_download_manager::prepare_process_environment();
    #[cfg(target_os = "linux")]
    configure_webkitgtk();
    linux_download_manager::run();
}

#[cfg(target_os = "linux")]
fn configure_webkitgtk() {
    // WebKit2GTK 4.1 + recent Mesa (Arch rolling, Fedora 40+, Ubuntu 24.04+)
    // has two separate bugs:
    //   1. The dmabuf renderer path crashes with SIGSEGV at startup.
    //   2. With dmabuf off but compositing on, some Mesa drivers still
    //      render a blank window.
    // Turning both off lands on a safe software path that always paints.
    // Users or distro packagers can still override by pre-setting either
    // variable.
    //
    // Safety: program entry on the main thread, no other threads yet —
    // the usual `set_var` race doesn't apply.
    unsafe {
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
        if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() {
            std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        }
        // WebKit2GTK 4.1's Wayland path on Arch/Mesa still renders a blank
        // window even with the two flags above. Route through XWayland, which
        // runs on every modern Wayland session and works reliably.
        if std::env::var_os("GDK_BACKEND").is_none()
            && std::env::var_os("WAYLAND_DISPLAY").is_some()
        {
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }
}
