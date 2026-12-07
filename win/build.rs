//! Embeds the app icon and version info into vnkey-win.exe, so Explorer, Task Manager and
//! notifications show "VnKey" with its icon instead of the bare file name.

fn main() {
    println!("cargo:rerun-if-changed=assets/vnkey.ico");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    // Release builds use MSVC (rc.exe ships with the Windows SDK). A GNU toolchain needs
    // windres, which is often missing, so those dev builds go without the resource.
    if target_env != "msvc" {
        println!("cargo:warning=GNU target: skipping the exe icon and version info (release builds use MSVC)");
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/vnkey.ico")
        .set("ProductName", "VnKey")
        .set("FileDescription", "VnKey")
        .set("LegalCopyright", "namcao502");
    if let Err(error) = resource.compile() {
        panic!("failed to embed the Windows resource: {error}");
    }
}
