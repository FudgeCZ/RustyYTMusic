use std::env;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let ico_path = out_dir.join("rusty_ytmusic.ico");
        if write_procedural_ico(&ico_path, 48).is_ok() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon(ico_path.to_str().unwrap());
            res.set("FileDescription", "Rusty YouTube Music");
            res.set("ProductName", "RustyYTMusic");
            res.set("OriginalFilename", "rusty-ytmusic.exe");
            let _ = res.compile();
        }
    }
}

/// Writes a valid 32-bit BGRA Windows `.ico` file (YTMusic-style red circle + white ring & play triangle).
fn write_procedural_ico(path: &PathBuf, size: u32) -> std::io::Result<()> {
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    let cx = size as f32 * 0.5;
    let cy = size as f32 * 0.5;
    let r_outer = size as f32 * 0.46;
    let r_ring_out = size as f32 * 0.30;
    let r_ring_in = size as f32 * 0.25;

    // ICO DIB pixel rows are stored bottom-up
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - cx;
            let dy = (size - 1 - y) as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * size + x) * 4) as usize;
            if dist <= r_outer {
                let mut r = 255u8;
                let mut g = 0u8;
                let mut b = 0u8;
                let a = ((r_outer - dist).clamp(0.0, 1.0) * 255.0) as u8;
                if dist >= r_ring_in && dist <= r_ring_out {
                    r = 255;
                    g = 255;
                    b = 255;
                }
                let tx = dx / (size as f32 * 0.18);
                let ty = dy / (size as f32 * 0.18);
                if tx >= -0.45 && tx <= 0.75 && ty.abs() <= (0.75 - tx) * 0.58 {
                    r = 255;
                    g = 255;
                    b = 255;
                }
                bgra[idx] = b;
                bgra[idx + 1] = g;
                bgra[idx + 2] = r;
                bgra[idx + 3] = a;
            }
        }
    }

    let and_mask_row = ((size + 31) / 32) * 4;
    let and_mask = vec![0u8; (and_mask_row * size) as usize];
    let dib_size = 40 + bgra.len() + and_mask.len();

    let mut f = File::create(path)?;
    // ICONDIR header (6 bytes)
    f.write_all(&0u16.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?; // ICO type
    f.write_all(&1u16.to_le_bytes())?; // 1 image
    // ICONDIRENTRY (16 bytes)
    f.write_all(&[size as u8, size as u8, 0, 0])?;
    f.write_all(&1u16.to_le_bytes())?; // planes
    f.write_all(&32u16.to_le_bytes())?; // bpp
    f.write_all(&(dib_size as u32).to_le_bytes())?;
    f.write_all(&22u32.to_le_bytes())?; // offset = 6 + 16
    // BITMAPINFOHEADER (40 bytes)
    f.write_all(&40u32.to_le_bytes())?;
    f.write_all(&(size as i32).to_le_bytes())?;
    f.write_all(&((size * 2) as i32).to_le_bytes())?; // height * 2 for XOR + AND masks
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&32u16.to_le_bytes())?;
    f.write_all(&0u32.to_le_bytes())?; // BI_RGB
    f.write_all(&((bgra.len() + and_mask.len()) as u32).to_le_bytes())?;
    f.write_all(&[0u8; 16])?;
    f.write_all(&bgra)?;
    f.write_all(&and_mask)?;
    Ok(())
}
