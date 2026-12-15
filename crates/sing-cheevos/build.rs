fn main() {
    let mut b = cc::Build::new();
    b.include("c/include").include("c").include("c/src")
        .define("RC_DISABLE_LUA", None).define("RC_STATIC", None)
        .warnings(false)
        .file("c/shim.c").file("c/src/rc_libretro.c").file("c/src/rc_compat.c").file("c/src/rc_util.c").file("c/src/rc_version.c");
    for d in ["c/src/rcheevos", "c/src/rhash"] {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "c") { b.file(&p); }
        }
    }
    b.compile("rcheevos");
    println!("cargo:rerun-if-changed=c");
}
