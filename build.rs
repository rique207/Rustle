#[allow(dead_code)]
#[path = "src/crab.rs"]
mod crab;

// The icon of the program in all its sizes, drawn by the same hand as the opening.
fn icon() -> Vec<u8> {
    let sizes = [16usize, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut head = vec![0u8, 0, 1, 0, sizes.len() as u8, 0];
    let mut body: Vec<u8> = vec![];
    for n in sizes {
        // The mask at the end is empty: the pictures carry their own transparency.
        let mask = n.div_ceil(32) * 4 * n;
        head.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        head.extend(((40 + n * n * 4 + mask) as u32).to_le_bytes());
        head.extend(((6 + 16 * sizes.len() + body.len()) as u32).to_le_bytes());
        for v in [40, n as u32, n as u32 * 2, 0x200001, 0, 0, 0, 0, 0, 0] {
            body.extend(v.to_le_bytes());
        }
        for row in crab::icon(n).chunks_exact(n * 4).rev() {
            body.extend(row.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
        }
        body.resize(body.len() + mask, 0);
    }
    head.extend(body);
    head
}
fn main() {
    let ico = icon();
    if std::fs::read("rustle.ico").ok().as_ref() != Some(&ico) {
        std::fs::write("rustle.ico", ico).unwrap();
    }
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
