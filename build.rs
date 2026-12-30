use windows::{core::*, Win32::Graphics::Direct3D::{Fxc::*, ID3DBlob}};

fn main() {
    for file in ["app.manifest", "assets/waxtop.ico", "src/lamp.hlsl", "src/classic.hlsl"] { println!("cargo:rerun-if-changed={file}"); }
    let mut resources = winresource::WindowsResource::new();
    resources.set_manifest_file("app.manifest").set_icon("assets/waxtop.ico");
    resources.set("ProductName", "Waxtop").set("FileDescription", "Waxtop").set("LegalCopyright", "");
    resources.compile().expect("the icon and manifest should build");

    let folder = std::env::var("OUT_DIR").unwrap();
    for name in ["lamp", "classic"] {
        let source = std::fs::read_to_string(format!("src/{name}.hlsl")).unwrap();
        for (entry, target) in [("vs", "vs_5_0"), ("ps", "ps_5_0")] { std::fs::write(format!("{folder}/{name}.{entry}"), compile(&source, entry, target)).unwrap(); }
    }
}

fn compile(source: &str, entry: &str, target: &str) -> Vec<u8> {
    let (entry, target) = (format!("{entry}\0"), format!("{target}\0"));
    let (mut code, mut errors) = (None, None);
    unsafe {
        let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec();
        let done = D3DCompile(source.as_ptr() as *const _, source.len(), None, None, None, PCSTR(entry.as_ptr()), PCSTR(target.as_ptr()), D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, Some(&mut errors));
        if let Err(e) = done { panic!("{e} {}", errors.map(|b| String::from_utf8_lossy(&bytes(&b)).into_owned()).unwrap_or_default()); }
        bytes(&code.unwrap())
    }
}
