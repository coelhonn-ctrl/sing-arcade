fn main() {
    println!("cargo:rerun-if-changed=c/log.c");
    cc::Build::new().file("c/log.c").opt_level(2).compile("singlog");
}
