use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let repo_proto_dir = manifest_dir.join("../../../../proto");
    let local_proto_dir = manifest_dir.join("proto");

    println!("cargo:rerun-if-changed={}", repo_proto_dir.display());
    println!("cargo:rerun-if-changed={}", local_proto_dir.display());

    let mut config = prost_build::Config::new();
    config.type_attribute(".", "#[derive(serde::Serialize, serde::Deserialize)]");

    config.compile_protos(
        &[
            repo_proto_dir.join("lab_instrument.proto"),
            repo_proto_dir.join("sim_bench.proto"),
            local_proto_dir.join("pw_rpc_packet.proto"),
        ],
        &[repo_proto_dir, local_proto_dir],
    )?;

    Ok(())
}
