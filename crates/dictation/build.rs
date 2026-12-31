fn main() {
    #[cfg(feature = "engine")]
    bind_the_engine();
}

#[cfg(feature = "engine")]
fn bind_the_engine() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    println!("cargo:rustc-link-lib=sherpa-onnx-c-api");
    bindgen::builder()
        .header_contents("engine.h", "#include <sherpa-onnx/c-api/c-api.h>")
        .allowlist_function("SherpaOnnx.*Online(Recognizer|Stream).*")
        .generate()
        .expect("sherpa-onnx's headers were not found")
        .write_to_file(out.join("sherpa.rs"))
        .unwrap();
}
