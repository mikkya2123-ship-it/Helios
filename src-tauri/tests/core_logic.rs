use helios_lib::core::{
    auth, launch,
    models::Instance,
    modrinth,
    paths::Paths,
    prepare,
    progress::Progress,
    skins,
    versions::{self, infer_java_major, maven_coordinate, Rule},
};
use std::collections::HashMap;
use uuid::Uuid;

fn temp_paths(label: &str) -> Paths {
    let dir = std::env::temp_dir().join(format!("helios-test-{label}-{}", Uuid::new_v4()));
    Paths::new(dir)
}

fn rule(json: serde_json::Value) -> Rule {
    serde_json::from_value(json).expect("rule")
}

#[test]
fn maven_coordinates_cover_classifiers_and_extensions() {
    assert_eq!(
        maven_coordinate("org.ow2.asm:asm:9.6").0,
        "org/ow2/asm/asm/9.6/asm-9.6.jar"
    );
    assert_eq!(
        maven_coordinate("org.lwjgl:lwjgl:3.3.3:natives-windows").0,
        "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar"
    );
    assert_eq!(
        maven_coordinate("net.fabricmc:intermediary:1.21.1@zip").0,
        "net/fabricmc/intermediary/1.21.1/intermediary-1.21.1.zip"
    );
    assert_eq!(maven_coordinate("a:b:1").1, "a:b");
    assert_eq!(maven_coordinate("a:b:1:win").1, "a:b:win");
}

#[test]
fn rules_follow_windows_arch_and_features() {
    let none = HashMap::new();
    let allow_windows = rule(serde_json::json!({"action":"allow","os":{"name":"windows"}}));
    let allow_osx = rule(serde_json::json!({"action":"allow","os":{"name":"osx"}}));
    let disallow_x86 = rule(serde_json::json!({"action":"disallow","os":{"arch":"x86"}}));
    assert!(launch::rules_allow(&[allow_windows.clone()], &none));
    assert!(!launch::rules_allow(&[allow_osx], &none));
    // Default deny, then allow windows, then disallow x86 — on x64 the disallow rule does not match.
    assert!(launch::rules_allow(
        &[
            rule(serde_json::json!({"action":"allow"})),
            allow_windows,
            disallow_x86
        ],
        &none
    ));
    let feature = rule(serde_json::json!({"action":"allow","features":{"has_custom_resolution":true}}));
    assert!(!launch::rules_allow(&[feature.clone()], &none));
    let mut with = HashMap::new();
    with.insert("has_custom_resolution".to_string(), true);
    assert!(launch::rules_allow(&[feature], &with));
}

#[test]
fn arguments_expand_conditionals() {
    let args: Vec<versions::Argument> = serde_json::from_value(serde_json::json!([
        "--username", "${auth_player_name}",
        {"rules":[{"action":"allow","features":{"has_custom_resolution":true}}],"value":["--width","${resolution_width}"]},
        {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}
    ]))
    .unwrap();
    let mut features = HashMap::new();
    features.insert("has_custom_resolution".to_string(), true);
    let out = launch::expand_arguments(&args, &features);
    assert_eq!(out, vec!["--username", "${auth_player_name}", "--width", "${resolution_width}"]);
}

#[test]
fn java_major_inference() {
    assert_eq!(infer_java_major("26.4.1"), 25);
    assert_eq!(infer_java_major("26.1.2"), 25);
    assert_eq!(infer_java_major("1.21.1"), 21);
    assert_eq!(infer_java_major("1.21"), 21);
    assert_eq!(infer_java_major("1.20.5"), 21);
    assert_eq!(infer_java_major("1.20.5-rc1"), 21);
    assert_eq!(infer_java_major("1.20.4"), 17);
    assert_eq!(infer_java_major("1.20"), 17);
    assert_eq!(infer_java_major("1.18.2"), 17);
    assert_eq!(infer_java_major("1.17"), 17);
    assert_eq!(infer_java_major("1.17.1"), 17);
    assert_eq!(infer_java_major("1.12.2"), 8);
}

#[test]
fn java_entitlement_check_requires_java_edition() {
    assert!(!auth::has_java_entitlement(&serde_json::json!({ "items": [] })));
    assert!(!auth::has_java_entitlement(&serde_json::json!({
        "items": [{ "name": "product_minecraft_bedrock" }]
    })));
    assert!(auth::has_java_entitlement(&serde_json::json!({
        "items": [{ "name": "product_minecraft" }]
    })));
    assert!(auth::has_java_entitlement(&serde_json::json!({
        "items": [{ "name": "game_minecraft" }]
    })));
}

#[test]
fn offline_profile_requires_license_and_valid_nick() {
    assert!(auth::offline_profile("Steve", false).is_err());
    assert!(auth::offline_profile("им", true).is_err());
    assert!(auth::offline_profile("bad name", true).is_err());
    let (session, stored) = auth::offline_profile("Steve", true).unwrap();
    assert_eq!(session.kind, "offline");
    assert_eq!(session.name, "Steve");
    assert_eq!(session.uuid.len(), 32);
    assert_eq!(stored.uuid, session.uuid);
    let (again, _) = auth::offline_profile("Steve", true).unwrap();
    assert_eq!(again.uuid, session.uuid);
}

#[test]
fn skins_helpers_validate_hash_url_and_base64() {
    let sample = "aa7e338234a34a59e91f63c117d3c51fefb5f6a47724e4d32b29bc5e922934d5";
    assert_eq!(
        skins::extract_texture_hash(&format!("http://textures.minecraft.net/texture/{sample}")).as_deref(),
        Some(sample)
    );
    assert_eq!(
        skins::extract_texture_hash(&format!("https://textures.minecraft.net/texture/{sample}?x=1")).as_deref(),
        Some(sample)
    );
    assert!(skins::extract_texture_hash("https://evil.example/texture/abc").is_none());
    assert!(skins::safe_skin_id("../evil").is_err());
    let data = b"HeliosSkinPNG123!";
    let encoded = skins::base64_encode(data);
    assert_eq!(skins::base64_decode(&encoded).unwrap(), data);
    assert!(skins::validate_skin_png(b"not a png").is_err());
    let mut fake_png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R'];
    fake_png.extend_from_slice(&64u32.to_be_bytes());
    fake_png.extend_from_slice(&64u32.to_be_bytes());
    assert_eq!(skins::validate_skin_png(&fake_png).unwrap(), (64, 64));
    fake_png[23] = 32;
    assert_eq!(skins::validate_skin_png(&fake_png).unwrap(), (64, 32));
    fake_png[23] = 128;
    assert!(skins::validate_skin_png(&fake_png).is_err());
}

#[test]
fn bundled_fonts_and_css_exist() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("src");
    assert!(root.join("index.html").exists(), "frontend index.html must exist");
    assert!(root.join("assets/fonts/unbounded-cyrillic.woff2").exists());
    assert!(root.join("assets/fonts/golos-text-cyrillic.woff2").exists());
}

#[tokio::test]
#[ignore = "network: official Mojang and loader metadata"]
async fn online_manifest_resolves_latest_version() {
    let paths = temp_paths("manifest");
    let manifest = versions::load_manifest(&paths, true).await.unwrap();
    assert!(manifest.versions.len() > 500);
    let catalog = versions::catalog_from_manifest(&manifest);
    assert_eq!(catalog.latest_release, manifest.latest.release);
    let latest = manifest.latest.release.clone();
    let resolved = versions::resolve_version(&paths, &latest).await.unwrap();
    assert!(!resolved.main_class.is_empty());
    assert!(resolved.asset_index.is_some());
    assert!(resolved.client.is_some());
    assert!(resolved.jvm_major() >= 21);
}

#[tokio::test]
#[ignore = "network: Fabric, Quilt, Forge and NeoForge metadata"]
async fn online_loaders_and_fabric_profile() {
    let paths = temp_paths("loaders");
    let fabric = helios_lib::core::loaders::fabric_versions("1.21.1").await.unwrap();
    assert!(!fabric.is_empty());
    let stable = fabric.iter().find(|v| v.stable).expect("stable Fabric loader");
    let id = helios_lib::core::loaders::install_fabric_like_profile(
        &paths,
        "1.21.1",
        "fabric",
        &stable.version,
        &Progress::none(),
    )
    .await
    .unwrap();
    assert!(paths.version_json(&id).exists());
    let resolved = versions::resolve_version(&paths, &id).await.unwrap();
    assert!(resolved.main_class.contains("KnotClient"));
    assert!(resolved.libraries.len() > 50);
    assert!(resolved.client.is_some());

    let quilt = helios_lib::core::loaders::quilt_versions("1.21.1").await.unwrap();
    assert!(!quilt.is_empty());
    let forge = helios_lib::core::loaders::get_loader_versions(&paths, "1.20.1", "forge").await.unwrap();
    assert!(forge.iter().any(|v| v.version.starts_with("47.")));
    let neo = helios_lib::core::loaders::get_loader_versions(&paths, "1.21.1", "neoforge").await.unwrap();
    assert!(neo.iter().any(|v| v.version.starts_with("21.1.")));
    let _ = paths;
}

#[tokio::test]
#[ignore = "network: Modrinth API"]
async fn online_modrinth_search_and_versions() {
    let result = modrinth::search("sodium", "mod", "fabric", "1.21.1", "downloads", 0, 5)
        .await
        .unwrap();
    assert!(result.hits.iter().any(|h| h.slug == "sodium"));
    let versions = modrinth::project_versions("sodium", "1.21.1", "fabric", "mod")
        .await
        .unwrap();
    assert!(!versions.is_empty());
    assert!(versions[0].primary_file().is_some());
    let proj = modrinth::project("sodium").await.unwrap();
    assert_eq!(proj.project_type, "mod");
    assert!(!proj.body.is_empty());
}

#[tokio::test]
#[ignore = "network+download: prepares a small classic version end-to-end"]
async fn online_prepare_classic_version() {
    let paths = temp_paths("prepare");
    let progress = Progress::none();
    let mut instance = Instance {
        id: Uuid::new_v4().to_string(),
        name: "Classic".into(),
        avatar: "default".into(),
        version_id: "rd-132211".into(),
        loader: "vanilla".into(),
        loader_version: None,
        resolved_version_id: None,
        memory_mb: 1024,
        created_at: chrono::Utc::now().to_rfc3339(),
        last_played: None,
        playtime_secs: 0,
        launch_count: 0,
        skin_id: None,
        optimize_jvm: true,
        custom_jvm_args: vec![],
        resolution: None,
        notes: String::new(),
    };
    let prepared = prepare::prepare_instance(&paths, &mut instance, None, &progress)
        .await
        .unwrap();
    assert!(prepared.java.java_exe.exists());
    assert!(paths.client_jar("rd-132211").exists());
    assert!(paths.natives_dir("rd-132211").exists());
    assert!(!prepared.resolved.main_class.is_empty());
    println!(
        "prepared {} with {} libraries, java {}",
        prepared.resolved.id,
        prepared.resolved.libraries.len(),
        prepared.java.java_exe.display()
    );
}
