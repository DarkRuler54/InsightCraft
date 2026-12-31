fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=setup/InsightCraft.ico");
        println!("cargo:rerun-if-changed=insight.rc");
        embed_resource::compile("insight.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
