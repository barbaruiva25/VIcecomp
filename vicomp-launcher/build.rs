// Build script for Nvidia VIce Launcher
// Embeds icon and sets version info for Windows executable

use std::env;
use std::path::PathBuf;

fn main() {
    // Tell cargo to rerun if icon files change
    println!("cargo:rerun-if-changed=../assets/icon.ico");
    println!("cargo:rerun-if-changed=../assets/icon.png");

    // Only run winres on Windows
    if cfg!(target_os = "windows") {
        let mut res = winres::WindowsResource::new();
        
        // Set icon for the executable
        let icon_path = PathBuf::from("../assets/icon.ico");
        if icon_path.exists() {
            res.set_icon(icon_path.to_str().unwrap());
            println!("cargo:rustc-env=NVISI_ICON_PATH={}", icon_path.display());
        }

        // Set executable name
        res.set("FileDescription", "Nvidia VIce Launcher - RTX 5060 8GB VRAM Optimizer");
        res.set("ProductName", "Nvidia VIce");
        res.set("CompanyName", "Nvidia VIce Team");
        res.set("LegalCopyright", "Copyright © 2026 Nvidia VIce Team");
        res.set("OriginalFilename", "Nvidia VIce.exe");
        res.set("InternalName", "Nvidia VIce");
        res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        res.set("FileVersion", env!("CARGO_PKG_VERSION"));

        // Set manifest for DPI awareness and high DPI support
        res.set_manifest(r#"
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">True/PM</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#);

        if let Err(e) = res.compile() {
            eprintln!("Failed to compile Windows resources: {}", e);
        }
    }

    // Embed icon bytes for eframe
    let icon_png_path = PathBuf::from("../assets/icon.png");
    if icon_png_path.exists() {
        println!("cargo:rustc-env=NVISI_ICON_PNG={}", icon_png_path.display());
    }
}