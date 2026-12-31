fn main() {
    let mut ico = vec![0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    ico.extend(16936u32.to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    for n in [40u32, 64, 128, 2097153, 0, 16384, 0, 0, 0, 0] {
        ico.extend(n.to_le_bytes())
    }
    let mut sprite=vec![0u8;64*64*4];
    for y in (0..64i32).rev() {
        for x in 0..64i32 {
            let mut c = if ((x - 32).abs() - 18).max(0).pow(2) + ((y - 32).abs() - 18).max(0).pow(2)
                < 196
            {
                [34, 26, 22, 255]
            } else {
                [0; 4]
            };
            let base=c; c=[0;4];
            let u = (x - 32).abs();
            let d = u * u + (y - 28).pow(2);
            let rust = [96, 144, 255, 255];
            let cream = [197, 232, 255, 255];
            let ink = [34, 26, 22, 255];
            if y < 29 && d < 22 * 22 && d > 18 * 18 {
                c = cream;
            }
            if (u - 21).pow(2) + ((y - 30).abs() - 4).max(0).pow(2) < 16 {
                c = cream;
            }
            if (u - 16).pow(2) + (y - 44).pow(2) < 27 && !(y < 44 && u > 16) {
                c = rust;
            }
            if (u - 9).abs() < 2 && y > 42 && y < 52 || (u - 4).abs() < 2 && y > 44 && y < 54 {
                c = rust;
            }
            if u * u * 4 + (y - 36).pow(2) * 9 < 850 || (u - 8).pow(2) + (y - 26).pow(2) < 27 {
                c = rust;
            }
            if (u - 8).pow(2) + (y - 26).pow(2) < 8 || (u < 5 && y == 38 - u / 3) {
                c = ink;
            }
            let at=((y*64+x)*4) as usize;
            sprite[at..at+4].copy_from_slice(&[c[2],c[1],c[0],c[3]]);
            ico.extend(if c[3]==0{base}else{c})
        }
    }
    let output=std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("crab.png");
    let mut png=png::Encoder::new(std::fs::File::create(output).unwrap(),64,64);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header().unwrap().write_image_data(&sprite).unwrap();
    ico.extend([0; 512]);
    std::fs::write("rustle.ico", ico).unwrap();
    winres::WindowsResource::new()
        .set_icon("rustle.ico")
        .set("ProductName", "Rustle")
        .set("FileDescription", "Rustle Studio")
        .compile()
        .unwrap();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        // Link the resource object explicitly: GNU ld omits archive members without referenced symbols.
        println!(
            "cargo:rustc-link-arg={}/resource.o",
            std::env::var("OUT_DIR").unwrap()
        );
    }
}
