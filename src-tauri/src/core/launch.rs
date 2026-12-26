use crate::core::error::{AppError, AppResult};
use crate::core::http::extract_xml_values;
use crate::core::java::JavaRuntime;
use crate::core::models::{Instance, Session, LAUNCHER_VERSION};
use crate::core::paths::{sanitize_filename, Paths};
use crate::core::versions::{library_artifact, maven_coordinate, Argument, ArgumentValue, ResolvedVersion, Rule};
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub struct LaunchPlan {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub java_home: PathBuf,
}

pub fn current_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    }
}

fn rule_matches(rule: &Rule, features: &HashMap<String, bool>) -> bool {
    if let Some(os) = &rule.os {
        if let Some(name) = &os.name {
            if name != "windows" {
                return false;
            }
        }
        if let Some(version) = &os.version {
            let current = "10.0";
            let matched = Regex::new(version)
                .map(|re| re.is_match(current))
                .unwrap_or_else(|_| current.contains(version.as_str()));
            if !matched {
                return false;
            }
        }
        if let Some(arch) = &os.arch {
            let ours = current_arch();
            let matched = match arch.as_str() {
                "x86" => false,
                "x86_64" | "amd64" => ours == "x86_64",
                "arm64" | "aarch64" => ours == "arm64",
                other => other == ours,
            };
            if !matched {
                return false;
            }
        }
    }
    if let Some(required) = &rule.features {
        for (key, expected) in required {
            let actual = features.get(key).copied().unwrap_or(false);
            if actual != *expected {
                return false;
            }
        }
    }
    true
}

pub fn rules_allow(rules: &[Rule], features: &HashMap<String, bool>) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        if rule_matches(rule, features) {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

fn argument_values(value: &ArgumentValue) -> Vec<String> {
    match value {
        ArgumentValue::Single(s) => vec![s.clone()],
        ArgumentValue::Many(v) => v.clone(),
    }
}

pub fn expand_arguments(args: &[Argument], features: &HashMap<String, bool>) -> Vec<String> {
    let mut out = Vec::new();
    for arg in args {
        match arg {
            Argument::Plain(s) => out.push(s.clone()),
            Argument::Conditional { rules, value } => {
                if rules_allow(rules, features) {
                    out.extend(argument_values(value));
                }
            }
        }
    }
    out
}

fn placeholder_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\$\{[A-Za-z0-9_]+\}").expect("валидное regex"))
}

fn apply_placeholders(input: &str, map: &HashMap<&str, String>) -> String {
    placeholder_regex()
        .replace_all(input, |caps: &regex::Captures<'_>| {
            let token = &caps[0];
            let key = &token[2..token.len() - 1];
            map.get(key).map(|s| s.as_str()).unwrap_or("").to_string()
        })
        .to_string()
}

fn split_args_preserving_quotes(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for ch in input.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_token {
                    out.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            c => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        out.push(cur);
    }
    out
}

fn detect_new_native_layout(version: &ResolvedVersion) -> bool {
    let mut strings = Vec::new();
    for arg in &version.arguments_jvm {
        match arg {
            Argument::Plain(s) => strings.push(s.clone()),
            Argument::Conditional { value, .. } => strings.extend(argument_values(value)),
        }
    }
    strings
        .iter()
        .any(|s| s.contains("${natives_directory}/java"))
}

pub fn needs_java_native_subdir(version: &ResolvedVersion) -> bool {
    detect_new_native_layout(version)
}

pub fn build_classpath(paths: &Paths, resolved: &ResolvedVersion, features: &HashMap<String, bool>) -> AppResult<Vec<PathBuf>> {
    let mut entries: Vec<PathBuf> = Vec::new();
    for lib in &resolved.libraries {
        if !rules_allow(&lib.rules, features) {
            continue;
        }
        let Some(artifact) = library_artifact(lib) else {
            continue;
        };
        let rel = artifact
            .path
            .clone()
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| maven_coordinate(&lib.name).0);
        let file = paths.safe_relative(&paths.libraries_dir(), &rel)?;
        if !file.exists() {
            return Err(AppError::msg(format!(
                "Не найден файл библиотеки {} — подготовьте инстанс заново",
                lib.name
            )));
        }
        entries.push(file);
    }
    let client = paths.client_jar(&resolved.jar_version_id);
    if !client.exists() {
        return Err(AppError::msg(
            "Не найден client.jar — подготовьте инстанс заново",
        ));
    }
    entries.push(client);
    Ok(entries)
}

#[derive(Clone, Debug)]
pub enum QuickPlay {
    Singleplayer(String),
    Multiplayer(String),
}

fn supports_quick_play(version_id: &str) -> bool {
    if version_id.starts_with("26.") || version_id.starts_with("25.") {
        return true;
    }
    if let Some(rest) = version_id.strip_prefix("1.") {
        let minor_str: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(minor) = minor_str.parse::<u32>() {
            return minor >= 20;
        }
    }
    false
}

pub fn build_launch_plan(
    paths: &Paths,
    instance: &Instance,
    resolved: &ResolvedVersion,
    java: &JavaRuntime,
    session: &Session,
    extra_jvm_args: &[String],
    quick_play: Option<&QuickPlay>,
) -> AppResult<LaunchPlan> {
    let game_dir = paths.instance_dir(&instance.id);
    std::fs::create_dir_all(&game_dir)?;
    let natives_dir = paths.natives_dir(&resolved.id);
    if !natives_dir.exists() {
        return Err(AppError::msg(
            "Нативные библиотеки ещё не распакованы — подготовьте инстанс заново",
        ));
    }

    let mut features: HashMap<String, bool> = HashMap::new();
    if let Some(res) = &instance.resolution {
        if res.width > 0 && res.height > 0 {
            features.insert("has_custom_resolution".to_string(), true);
        }
    }

    let classpath_entries = build_classpath(paths, resolved, &features)?;
    let separator = if cfg!(windows) { ";" } else { ":" };
    let classpath = classpath_entries
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(separator);
    let library_dir = paths.libraries_dir();

    let mut jvm_args: Vec<String> = Vec::new();
    let memory = instance.memory_mb.clamp(256, 65536);
    let initial = (memory / 4).clamp(256, 1024);
    jvm_args.push(format!("-Xms{initial}m"));
    jvm_args.push(format!("-Xmx{memory}m"));
    if instance.optimize_jvm {
        if resolved.jvm_major() >= 17 {
            jvm_args.extend(
                [
                    "-XX:+UseG1GC",
                    "-XX:+ParallelRefProcEnabled",
                    "-XX:MaxGCPauseMillis=200",
                    "-XX:+UnlockExperimentalVMOptions",
                    "-XX:+DisableExplicitGC",
                    "-XX:+AlwaysPreTouch",
                    "-XX:G1NewSizePercent=30",
                    "-XX:G1MaxNewSizePercent=40",
                    "-XX:G1HeapRegionSize=8M",
                    "-XX:G1ReservePercent=20",
                    "-XX:G1HeapWastePercent=5",
                    "-XX:G1MixedGCCountTarget=4",
                    "-XX:InitiatingHeapOccupancyPercent=15",
                    "-XX:G1MixedGCLiveThresholdPercent=90",
                    "-XX:G1RSetUpdatingPauseTimePercent=5",
                    "-XX:SurvivorRatio=32",
                    "-XX:+PerfDisableSharedMem",
                    "-XX:MaxTenuringThreshold=1",
                ]
                .iter()
                .map(|s| s.to_string()),
            );
        } else {
            jvm_args.extend(
                [
                    "-XX:+UseG1GC",
                    "-XX:+ParallelRefProcEnabled",
                    "-XX:MaxGCPauseMillis=200",
                    "-XX:+DisableExplicitGC",
                ]
                .iter()
                .map(|s| s.to_string()),
            );
        }
    }
    for arg in &instance.custom_jvm_args {
        jvm_args.extend(split_args_preserving_quotes(arg));
    }
    for arg in extra_jvm_args {
        jvm_args.extend(split_args_preserving_quotes(arg));
    }

    if let Some(logging) = &resolved.logging {
        if let Some(client_log) = &logging.client {
            if !client_log.argument.is_empty() {
                let raw_id = client_log
                    .file
                    .url
                    .rsplit(&['/', '\\'][..])
                    .next()
                    .filter(|s| !s.is_empty() && !s.contains('?'))
                    .map(|s| s.to_string())
                    .or_else(|| {
                        client_log
                            .file
                            .path
                            .as_deref()
                            .and_then(|p| Path::new(p).file_name())
                            .and_then(|s| s.to_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| "client-logging.xml".to_string());
                let file_id = sanitize_filename(&raw_id)?;
                let log_path = paths.assets_dir().join("log_configs").join(file_id);
                if log_path.exists() {
                    jvm_args.push(client_log.argument.replace("${path}", &log_path.to_string_lossy()));
                }
            }
        }
    }

    let version_jvm = expand_arguments(&resolved.arguments_jvm, &features);
    jvm_args.extend(version_jvm);

    let has_library_path = jvm_args
        .iter()
        .any(|a| a.starts_with("-Djava.library.path="));
    if !has_library_path {
        jvm_args.push(format!("-Djava.library.path={}", natives_dir.display()));
    }
    let has_classpath = jvm_args
        .iter()
        .any(|a| a == "-cp" || a == "-classpath");
    if !has_classpath {
        jvm_args.push("-cp".to_string());
        jvm_args.push("${classpath}".to_string());
    }

    let mut game_args: Vec<String> = if let Some(legacy) = &resolved.minecraft_arguments {
        if legacy.trim().is_empty() {
            expand_arguments(&resolved.arguments_game, &features)
        } else {
            legacy.split_whitespace().map(|s| s.to_string()).collect()
        }
    } else {
        expand_arguments(&resolved.arguments_game, &features)
    };
    if let Some(res) = &instance.resolution {
        if res.width > 0 && res.height > 0 && !game_args.iter().any(|a| a == "--width") {
            game_args.push("--width".to_string());
            game_args.push(res.width.to_string());
            game_args.push("--height".to_string());
            game_args.push(res.height.to_string());
        }
    }
    if let Some(qp) = quick_play {
        match qp {
            QuickPlay::Singleplayer(world_folder) => {
                let w = world_folder.trim();
                if !w.is_empty() && !w.starts_with('-') && supports_quick_play(&instance.version_id) {
                    game_args.push("--quickPlaySingleplayer".to_string());
                    game_args.push(w.to_string());
                }
            }
            QuickPlay::Multiplayer(address) => {
                if let Ok((host, port, normalized)) = crate::core::servers::parse_server_address(address) {
                    if supports_quick_play(&instance.version_id) {
                        game_args.push("--quickPlayMultiplayer".to_string());
                        game_args.push(normalized);
                    } else {
                        game_args.push("--server".to_string());
                        game_args.push(host);
                        game_args.push("--port".to_string());
                        game_args.push(port.to_string());
                    }
                }
            }
        }
    }

    let asset_index_id = resolved
        .asset_index
        .as_ref()
        .map(|i| i.id.clone())
        .unwrap_or_else(|| resolved.assets.clone());
    let client_id = session.client_id.clone().unwrap_or_default();
    let xuid = session.xuid.clone().unwrap_or_default();
    let uuid_compact = session.uuid.replace('-', "");
    let auth_session = format!("token:{}:{}", session.access_token, uuid_compact);
    let (res_w, res_h) = instance
        .resolution
        .as_ref()
        .map(|r| (r.width.to_string(), r.height.to_string()))
        .unwrap_or_default();

    let mut map: HashMap<&str, String> = HashMap::new();
    map.insert("auth_player_name", session.name.clone());
    map.insert("version_name", resolved.id.clone());
    map.insert("game_directory", game_dir.to_string_lossy().to_string());
    map.insert("assets_root", paths.assets_dir().to_string_lossy().to_string());
    map.insert("game_assets", paths.assets_dir().to_string_lossy().to_string());
    map.insert("assets_index_name", asset_index_id);
    map.insert("auth_uuid", uuid_compact.clone());
    map.insert("uuid", uuid_compact);
    map.insert("auth_access_token", session.access_token.clone());
    map.insert("auth_session", auth_session);
    map.insert("clientid", client_id);
    map.insert("auth_xuid", xuid);
    map.insert(
        "user_type",
        if session.kind == "microsoft" {
            "msa".to_string()
        } else {
            session.user_type.clone()
        },
    );
    map.insert(
        "version_type",
        if resolved.kind.is_empty() {
            "release".to_string()
        } else {
            resolved.kind.clone()
        },
    );
    map.insert("user_properties", "{}".to_string());
    map.insert("natives_directory", natives_dir.to_string_lossy().to_string());
    map.insert("launcher_name", "Helios".to_string());
    map.insert("launcher_version", LAUNCHER_VERSION.to_string());
    map.insert("classpath", classpath);
    map.insert("classpath_separator", separator.to_string());
    map.insert("library_directory", library_dir.to_string_lossy().to_string());
    map.insert("resolution_width", res_w);
    map.insert("resolution_height", res_h);

    let client_jar_name = paths
        .client_jar(&resolved.jar_version_id)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string());
    let jvm_args: Vec<String> = jvm_args
        .iter()
        .map(|a| {
            let expanded = apply_placeholders(a, &map);
            // Forge 1.17+ / NeoForge put `-DignoreList=...,${version_name}.jar` expecting the
            // client jar to match `${version_name}.jar`. Helios passes the shared base jar
            // (e.g. `1.20.1.jar`), so append it to ignoreList to prevent SecureJarHandler from
            // loading the obfuscated jar as module `_1._20._1` alongside `minecraft`.
            if let (Some(rest), Some(ref jar_name)) =
                (expanded.strip_prefix("-DignoreList="), &client_jar_name)
            {
                let already_present = rest
                    .split(',')
                    .any(|item| item.trim().eq_ignore_ascii_case(jar_name));
                if !already_present {
                    return if rest.is_empty() {
                        format!("-DignoreList={jar_name}")
                    } else {
                        format!("{expanded},{jar_name}")
                    };
                }
            }
            expanded
        })
        .filter(|a| !a.is_empty())
        .collect();
    let game_args: Vec<String> = game_args
        .iter()
        .map(|a| apply_placeholders(a, &map))
        .collect();

    let mut full_args = jvm_args;
    full_args.push(resolved.main_class.clone());
    full_args.extend(game_args);

    Ok(LaunchPlan {
        program: java.java_exe.clone(),
        args: full_args,
        cwd: game_dir,
        java_home: java.home.clone(),
    })
}

#[cfg(windows)]
fn hide_console(cmd: &mut tokio::process::Command) {
    cmd.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide_console(_cmd: &mut tokio::process::Command) {}

pub fn spawn_game(plan: &LaunchPlan) -> AppResult<tokio::process::Child> {
    let mut cmd = tokio::process::Command::new(&plan.program);
    cmd.args(&plan.args)
        .current_dir(&plan.cwd)
        .env("JAVA_HOME", &plan.java_home)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    hide_console(&mut cmd);
    cmd.spawn()
        .map_err(|e| AppError::msg(format!("Не удалось запустить Minecraft: {e}")))
}

#[allow(dead_code)]
pub fn xml_versions_for_test(xml: &str) -> Vec<String> {
    extract_xml_values(xml, "version")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::{Instance, Session};
    use crate::core::versions::ResolvedVersion;
    use uuid::Uuid;

    #[test]
    fn legacy_version_without_jvm_args_still_gets_classpath_and_natives() {
        let base = std::env::temp_dir().join(format!("helios-launch-legacy-{}", Uuid::new_v4()));
        let paths = Paths::new(base.clone());
        let natives = paths.natives_dir("1.12.2-forge-14.23.5.2864");
        std::fs::create_dir_all(&natives).unwrap();
        let jar = paths.client_jar("1.12.2");
        std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
        std::fs::write(&jar, b"jar").unwrap();

        let inst = Instance {
            id: "test-inst".into(),
            name: "Проверка".into(),
            avatar: "default".into(),
            version_id: "1.12.2".into(),
            loader: "forge".into(),
            loader_version: Some("14.23.5.2864".into()),
            resolved_version_id: Some("1.12.2-forge-14.23.5.2864".into()),
            memory_mb: 2048,
            created_at: String::new(),
            last_played: None,
            playtime_secs: 0,
            launch_count: 0,
            skin_id: None,
            optimize_jvm: false,
            custom_jvm_args: vec![],
            resolution: None,
            notes: String::new(),
        };
        let resolved = ResolvedVersion {
            id: "1.12.2-forge-14.23.5.2864".into(),
            kind: "release".into(),
            main_class: "net.minecraft.launchwrapper.Launch".into(),
            assets: "1.12".into(),
            asset_index: None,
            libraries: vec![],
            arguments_game: vec![],
            arguments_jvm: vec![],
            minecraft_arguments: Some("--username ${auth_player_name}".into()),
            java_version: None,
            logging: None,
            client: None,
            jar_version_id: "1.12.2".into(),
            release_time: None,
        };
        let java = JavaRuntime {
            java_exe: PathBuf::from("java.exe"),
            home: PathBuf::from("."),
            major: 8,
            component: "jre-legacy".into(),
        };
        let session = Session::offline("Player", "00000000000030008000000000000000");

        let plan = build_launch_plan(&paths, &inst, &resolved, &java, &session, &[], None).unwrap();
        let cp_idx = plan.args.iter().position(|a| a == "-cp").expect("-cp flag must be present");
        assert!(plan.args[cp_idx + 1].contains("1.12.2.jar"));
        assert!(plan.args.iter().any(|a| a.starts_with("-Djava.library.path=")));
        assert!(plan.args.iter().any(|a| a == "net.minecraft.launchwrapper.Launch"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn forge_1_20_ignore_list_includes_shared_base_client_jar() {
        let base = std::env::temp_dir().join(format!("helios-launch-ignore-{}", Uuid::new_v4()));
        let paths = Paths::new(base.clone());
        let natives = paths.natives_dir("1.20.1-forge-47.4.32");
        std::fs::create_dir_all(&natives).unwrap();
        let jar = paths.client_jar("1.20.1");
        std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
        std::fs::write(&jar, b"jar").unwrap();

        let inst = Instance {
            id: "test-forge".into(),
            name: "Forge".into(),
            avatar: "default".into(),
            version_id: "1.20.1".into(),
            loader: "forge".into(),
            loader_version: Some("47.4.32".into()),
            resolved_version_id: Some("1.20.1-forge-47.4.32".into()),
            memory_mb: 4096,
            created_at: String::new(),
            last_played: None,
            playtime_secs: 0,
            launch_count: 0,
            skin_id: None,
            optimize_jvm: false,
            custom_jvm_args: vec![],
            resolution: None,
            notes: String::new(),
        };
        let resolved = ResolvedVersion {
            id: "1.20.1-forge-47.4.32".into(),
            kind: "release".into(),
            main_class: "cpw.mods.bootstraplauncher.BootstrapLauncher".into(),
            assets: "5".into(),
            asset_index: None,
            libraries: vec![],
            arguments_game: vec![],
            arguments_jvm: vec![Argument::Plain(
                "-DignoreList=bootstraplauncher,securejarhandler,client-extra,forge-,${version_name}.jar".into(),
            )],
            minecraft_arguments: None,
            java_version: None,
            logging: None,
            client: None,
            jar_version_id: "1.20.1".into(),
            release_time: None,
        };
        let java = JavaRuntime {
            java_exe: PathBuf::from("java.exe"),
            home: PathBuf::from("."),
            major: 17,
            component: "java-runtime-gamma".into(),
        };
        let session = Session::offline("Player", "00000000000030008000000000000000");

        let plan = build_launch_plan(&paths, &inst, &resolved, &java, &session, &[], None).unwrap();
        let ignore_arg = plan
            .args
            .iter()
            .find(|a| a.starts_with("-DignoreList="))
            .expect("-DignoreList must be present");
        assert!(ignore_arg.contains("1.20.1-forge-47.4.32.jar"));
        assert!(ignore_arg.split(',').any(|p| p == "1.20.1.jar" || p.ends_with("=1.20.1.jar")));
        let _ = std::fs::remove_dir_all(&base);
    }
}
