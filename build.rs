fn main() {
    let include = std::env::var_os("DEP_PLANTBENCH_INCLUDE");
    // The learning code calls the core, and a static linker resolves symbols
    // left to right: the library that uses comes before the one that provides.
    let mut ml = cc::Build::new();
    ml.cpp(true).file("ml/stopsift_ml.cpp").std("c++17");
    if let Some(ref dir) = include {
        ml.include(dir);
    }
    ml.compile("stopsift_ml");
    let mut core = cc::Build::new();
    core.file("core/stopsift_core.c")
        .flag_if_supported("-std=c99");
    if let Some(ref dir) = include {
        core.include(dir);
    }
    core.compile("stopsift_core");
    for path in [
        "core/stopsift_core.c",
        "core/stopsift_core.h",
        "ml/stopsift_ml.cpp",
        "ml/stopsift_ml.h",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
}
