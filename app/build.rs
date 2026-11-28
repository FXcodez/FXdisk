use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/icons/FXdisk_icon.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let profile = env::var("PROFILE").unwrap_or_default();
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set"));

    let ico_path = manifest_dir.join("assets").join("icons").join("FXdisk_icon.ico");
    let manifest_path = manifest_dir.join("app.manifest");

    // In release, embed both icon and requireAdministrator manifest; in debug, icon only (no UAC block for cargo test).
    let rc_content = if profile == "release" {
        format!(
            "101 ICON \"{}\"\n1 24 \"{}\"\n",
            ico_path.to_string_lossy().replace('\\', "/"),
            manifest_path.to_string_lossy().replace('\\', "/")
        )
    } else {
        format!(
            "101 ICON \"{}\"\n",
            ico_path.to_string_lossy().replace('\\', "/")
        )
    };

    let gen_rc = out_dir.join("fxdisk_gen.rc");
    std::fs::write(&gen_rc, rc_content).expect("write gen rc");
    let res_path = out_dir.join("fxdisk_res.res");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" && profile == "release" {
        println!("cargo:rustc-link-arg-bin=fxdisk=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=fxdisk=/MANIFESTINPUT:{}",
            manifest_path.display()
        );
    }

    let status = Command::new("windres")
        .arg("-O")
        .arg("coff")
        .arg(&gen_rc)
        .arg(&res_path)
        .status()
        .or_else(|_| {
            Command::new("llvm-rc")
                .arg("/FO")
                .arg(&res_path)
                .arg(&gen_rc)
                .status()
        });

    if let Ok(st) = status {
        if st.success() && res_path.exists() {
            println!("cargo:rustc-link-arg-bin=fxdisk={}", res_path.display());
        }
    }
}
