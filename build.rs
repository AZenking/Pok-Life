fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/pokelife.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return Ok(());
    }

    let mut res = winresource::WindowsResource::new();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        // winresource passes the manifest path as -I to windres. Its Windows
        // preprocessor cannot spawn with a non-ASCII include path.
        std::env::set_var("CARGO_MANIFEST_DIR", ".");
        res.set_toolkit_path(".");
    }
    res.set_icon_with_id("assets/pokelife.ico", "1")
        .set("FileDescription", "PokéLife")
        .set("ProductName", "PokéLife")
        .set("OriginalFilename", "pokelife.exe")
        .compile()
}
