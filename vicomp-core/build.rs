// Build script for nvidia8gb-core
// Embeds icon resources for Windows

use std::env;
use std::path::PathBuf;

fn main() {
    // Tell cargo to rerun if icon files change
    println!("cargo:rerun-if-changed=../assets/icon.ico");
    println!("cargo:rerun-if-changed=../assets/icon.png");

    // Only run winres on Windows
    // NOTE: Disabled for core library to avoid duplicate VERSION resource conflict with launcher executable
    // if cfg!(target_os = "windows") {
    //     let mut res = winres::WindowsResource::new();
    //     
    //     // Set icon for the library (though libraries don't typically have icons)
    //     // This is more relevant for the launcher executable
    //     let icon_path = PathBuf::from("../assets/icon.ico");
    //     if icon_path.exists() {
    //         res.set_icon(icon_path.to_str().unwrap());
    //     }
    //
    //     // Set version info
    //     res.set("FileDescription", "Nvidi VIce Core Library");
    //     res.set("ProductName", "Nvidi VIce");
    //     res.set("CompanyName", "Nvidi VIce Team");
    //     res.set("LegalCopyright", "Copyright © 2026 Nvidi VIce Team");
    //     res.set("OriginalFilename", "nvidia8gb-core.dll");
    //     res.set("InternalName", "nvidia8gb-core");
    //
    //     if let Err(e) = res.compile() {
    //         eprintln!("Failed to compile Windows resources: {}", e);
    //     }
    // }
}