use std::env;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

const ICON_SIZES: &[u32] = &[16, 24, 32, 48, 64, 256];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../Cargo.toml");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR must be set"));
        let ico_path = out_dir.join("rusty_ytmusic.ico");
        write_procedural_ico(&ico_path, ICON_SIZES)
            .expect("Failed to generate multi-resolution rusty_ytmusic.ico");

        let pkg_version =
            env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION must be set by Cargo");
        let manifest_path = out_dir.join("rusty_ytmusic.manifest");
        let manifest = build_windows_manifest(&pkg_version);
        std::fs::write(&manifest_path, manifest.as_bytes())
            .expect("Failed to write rusty_ytmusic.manifest");

        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().expect("OUT_DIR icon path must be valid UTF-8"));
        res.set_manifest_file(
            manifest_path
                .to_str()
                .expect("OUT_DIR manifest path must be valid UTF-8"),
        );
        res.set("FileDescription", "Rusty YouTube Music");
        res.set("ProductName", "RustyYTMusic");
        res.set("OriginalFilename", "rusty-ytmusic.exe");
        res.set("FileVersion", &pkg_version);
        res.set("ProductVersion", &pkg_version);

        if let Err(err) = res.compile() {
            panic!("Failed to compile Windows resources (icon/manifest): {err}");
        }
    }
}

/// Builds an application manifest declaring PerMonitorV2 DPI awareness and asInvoker execution level.
fn build_windows_manifest(pkg_version: &str) -> String {
    let mut parts = pkg_version
        .split(['.', '-', '+'])
        .filter_map(|p| p.parse::<u16>().ok());
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    let build = parts.next().unwrap_or(0);
    let quad_version = format!("{major}.{minor}.{patch}.{build}");

    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <assemblyIdentity version="{quad_version}" processorArchitecture="*" name="FudgeCZ.RustyYTMusic" type="win32"/>
  <description>Rusty YouTube Music</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
    </application>
  </compatibility>
  <asmv3:application>
    <asmv3:windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </asmv3:windowsSettings>
  </asmv3:application>
</assembly>
"#
    )
}

/// Renders a single supersampled 32-bit BGRA bottom-up DIB image matching the app's
/// YTMusic-style red circle + white ring & play triangle logo.
fn render_dib(size: u32) -> (Vec<u8>, Vec<u8>) {
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    let samples = if size <= 64 { 4u32 } else { 2u32 };
    let inv_samples = 1.0 / (samples * samples) as f32;
    let cx = size as f32 * 0.5;
    let cy = size as f32 * 0.5;
    let r_outer = size as f32 * 0.46;
    let r_ring_out = size as f32 * 0.30;
    let r_ring_in = size as f32 * 0.25;
    let tri_scale = size as f32 * 0.18;

    // ICO DIB pixel rows are stored bottom-up
    for y in 0..size {
        for x in 0..size {
            let mut r_acc = 0.0f32;
            let mut g_acc = 0.0f32;
            let mut b_acc = 0.0f32;
            let mut a_acc = 0.0f32;

            for sy in 0..samples {
                for sx in 0..samples {
                    let fx = x as f32 + (sx as f32 + 0.5) / samples as f32;
                    let fy = (size - 1 - y) as f32 + (sy as f32 + 0.5) / samples as f32;
                    let dx = fx - cx;
                    let dy = fy - cy;
                    let dist = (dx * dx + dy * dy).sqrt();

                    if dist <= r_outer {
                        let mut r = 255.0f32;
                        let mut g = 0.0f32;
                        let mut b = 0.0f32;
                        if dist >= r_ring_in && dist <= r_ring_out {
                            r = 255.0;
                            g = 255.0;
                            b = 255.0;
                        }
                        let tx = dx / tri_scale;
                        let ty = dy / tri_scale;
                        if (-0.45..=0.75).contains(&tx) && ty.abs() <= (0.75 - tx) * 0.58 {
                            r = 255.0;
                            g = 255.0;
                            b = 255.0;
                        }
                        r_acc += r;
                        g_acc += g;
                        b_acc += b;
                        a_acc += 1.0;
                    }
                }
            }

            let idx = ((y * size + x) * 4) as usize;
            if a_acc > 0.0 {
                // Unpremultiplied straight alpha for Windows 32-bit DIB icons
                bgra[idx] = (b_acc / a_acc).round().clamp(0.0, 255.0) as u8;
                bgra[idx + 1] = (g_acc / a_acc).round().clamp(0.0, 255.0) as u8;
                bgra[idx + 2] = (r_acc / a_acc).round().clamp(0.0, 255.0) as u8;
                bgra[idx + 3] = (a_acc * inv_samples * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    let and_mask_row = size.div_ceil(32) * 4;
    let and_mask = vec![0u8; (and_mask_row * size) as usize];
    (bgra, and_mask)
}

/// Writes a valid multi-resolution 32-bit BGRA Windows `.ico` file.
fn write_procedural_ico(path: &PathBuf, sizes: &[u32]) -> std::io::Result<()> {
    let mut frames = Vec::with_capacity(sizes.len());
    for &size in sizes {
        let (bgra, and_mask) = render_dib(size);
        let dib_size = 40 + bgra.len() + and_mask.len();
        frames.push((size, bgra, and_mask, dib_size));
    }

    let mut f = File::create(path)?;
    // ICONDIR header (6 bytes)
    f.write_all(&0u16.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?; // ICO type
    f.write_all(&(frames.len() as u16).to_le_bytes())?;

    // ICONDIRENTRY table (16 bytes per frame)
    let mut offset = (6 + 16 * frames.len()) as u32;
    for &(size, _, _, dib_size) in &frames {
        let dim = if size >= 256 { 0u8 } else { size as u8 };
        f.write_all(&[dim, dim, 0, 0])?;
        f.write_all(&1u16.to_le_bytes())?; // planes
        f.write_all(&32u16.to_le_bytes())?; // bpp
        f.write_all(&(dib_size as u32).to_le_bytes())?;
        f.write_all(&offset.to_le_bytes())?;
        offset += dib_size as u32;
    }

    // DIB payloads
    for &(size, ref bgra, ref and_mask, _) in &frames {
        let image_bytes = (bgra.len() + and_mask.len()) as u32;
        f.write_all(&40u32.to_le_bytes())?; // biSize
        f.write_all(&(size as i32).to_le_bytes())?; // biWidth
        f.write_all(&((size * 2) as i32).to_le_bytes())?; // biHeight (XOR + AND)
        f.write_all(&1u16.to_le_bytes())?; // biPlanes
        f.write_all(&32u16.to_le_bytes())?; // biBitCount
        f.write_all(&0u32.to_le_bytes())?; // biCompression = BI_RGB
        f.write_all(&image_bytes.to_le_bytes())?; // biSizeImage
        f.write_all(&[0u8; 16])?;
        f.write_all(bgra)?;
        f.write_all(and_mask)?;
    }

    Ok(())
}
