mod native_pgo;

fn main() {
    let src_dir = std::path::Path::new("src");
    println!("cargo:rerun-if-changed={}", src_dir.display());

    let mut c_config = cc::Build::new();
    c_config.std("c11").include(src_dir);

    #[cfg(target_env = "msvc")]
    c_config.flag("-utf-8");

    if std::env::var("TARGET").unwrap() == "wasm32-unknown-unknown" {
        let Ok(wasm_headers) = std::env::var("DEP_TREE_SITTER_LANGUAGE_WASM_HEADERS") else {
            panic!(
                "Environment variable DEP_TREE_SITTER_LANGUAGE_WASM_HEADERS must be set by the language crate"
            );
        };

        c_config.include(&wasm_headers);
    }

    let parser_path = src_dir.join("parser.c");
    let mut sources = vec![parser_path];

    let scanner_path = src_dir.join("scanner.c");
    if scanner_path.exists() {
        sources.push(scanner_path);
    }

    let profile = std::path::Path::new("bindings/rust/native-pgo-vbnet.proftext");
    if !native_pgo::add_objects(&mut c_config, &sources, "s", profile) {
        c_config.files(&sources);
    }
    c_config.compile("tree-sitter-vbnet");
}
