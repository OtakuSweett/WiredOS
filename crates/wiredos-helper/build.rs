use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src/media_shim.c");
    let pkgs = [
        "libavformat",
        "libavcodec",
        "libavutil",
        "libswscale",
        "libswresample",
        "libpipewire-0.3",
    ];
    let mut build = cc::Build::new();
    build.file("src/media_shim.c").flag_if_supported("-O2");

    if let Ok(out) = Command::new("pkg-config")
        .arg("--cflags")
        .args(pkgs)
        .output()
        && out.status.success()
    {
        for flag in String::from_utf8_lossy(&out.stdout).split_whitespace() {
            if let Some(inc) = flag.strip_prefix("-I") {
                build.include(inc);
            } else {
                build.flag(flag);
            }
        }
    } else {
        build
            .include("/usr/include/pipewire-0.3")
            .include("/usr/include/spa-0.2");
    }

    build.compile("wiredos_media_shim");

    if let Ok(out) = Command::new("pkg-config").arg("--libs").args(pkgs).output()
        && out.status.success()
    {
        for flag in String::from_utf8_lossy(&out.stdout).split_whitespace() {
            if let Some(lib) = flag.strip_prefix("-l") {
                println!("cargo:rustc-link-lib={lib}");
            } else if let Some(dir) = flag.strip_prefix("-L") {
                println!("cargo:rustc-link-search=native={dir}");
            }
        }
    } else {
        for lib in [
            "avformat",
            "avcodec",
            "swscale",
            "swresample",
            "avutil",
            "pipewire-0.3",
        ] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
}
