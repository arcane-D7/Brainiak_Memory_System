fn read_meta() -> (String, u64, String) {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    // crates/brainiak-api/ → crates/ → workspace root
    let root = std::path::Path::new(&manifest)
        .parent()
        .and_then(|p| p.parent())
        .expect("could not resolve workspace root");
    let meta_path = root.join("build-meta.json");

    println!("cargo:rerun-if-changed={}", meta_path.display());

    let content = std::fs::read_to_string(&meta_path)
        .unwrap_or_else(|_| r#"{"release":"0.1.0","build":0,"last_built":"unknown"}"#.to_string());

    let release = content
        .lines()
        .find(|l| l.contains("\"release\""))
        .and_then(|l| l.split('"').nth(3))
        .unwrap_or("0.1.0")
        .to_string();

    let build: u64 = content
        .lines()
        .find(|l| l.contains("\"build\""))
        .and_then(|l| l.split(':').nth(1))
        .and_then(|v| {
            v.trim()
                .trim_end_matches([',', '}', '\n', '\r', ' '])
                .parse()
                .ok()
        })
        .unwrap_or(0);

    let last_built = content
        .lines()
        .find(|l| l.contains("\"last_built\""))
        .and_then(|l| l.split('"').nth(3))
        .unwrap_or("unknown")
        .to_string();

    (release, build, last_built)
}

fn main() {
    let (release, build, last_built) = read_meta();
    println!("cargo:rustc-env=BRAINIAK_RELEASE={release}");
    println!("cargo:rustc-env=BRAINIAK_BUILD={build}");
    println!("cargo:rustc-env=BRAINIAK_BUILT_AT={last_built}");
}
