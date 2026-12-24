use crate::core::paths::Paths;
use chrono::Utc;
use regex::Regex;
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CrashIssue {
    pub id: String,
    pub severity: String,
    pub title: String,
    pub summary: String,
    pub detail: String,
    pub fix_kind: Option<String>,
    pub fix_label: Option<String>,
    pub fix_payload: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CrashAnalysis {
    pub found: bool,
    pub source_name: String,
    pub source_kind: String,
    pub analyzed_at: String,
    pub issues: Vec<CrashIssue>,
    pub excerpt: String,
}

fn read_tail_lossy(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let offset = len.saturating_sub(max_bytes);
    let _ = file.seek(SeekFrom::Start(offset));
    let mut buf = Vec::new();
    file.take(max_bytes).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn newest_file(dir: &Path, ext: &str, prefix: Option<&str>) -> Option<(SystemTime, PathBuf)> {
    let mut list: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() {
                return None;
            }
            let name = p.file_name()?.to_string_lossy().to_string();
            if let Some(pref) = prefix {
                if !name.starts_with(pref) {
                    return None;
                }
            }
            if p.extension()?.to_str()?.eq_ignore_ascii_case(ext) {
                let m = e.metadata().ok()?.modified().ok()?;
                return Some((m, p));
            }
            None
        })
        .collect();
    list.sort_by(|a, b| b.0.cmp(&a.0));
    list.into_iter().next()
}

fn clean_mod_slug(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .trim_matches(|c: char| matches!(c, '\'' | '"' | '`' | ',' | ';' | ')' | '('))
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .take(48)
        .collect();
    let lower = cleaned.trim().to_ascii_lowercase();
    match lower.as_str() {
        "fabric" | "fabric-api" | "fabricapi" => "fabric-api".to_string(),
        "fabric-language-kotlin" | "fabric_language_kotlin" => "fabric-language-kotlin".to_string(),
        "cloth-config" | "cloth-config2" | "cloth_config" => "cloth-config".to_string(),
        "architectury" | "architectury-api" => "architectury-api".to_string(),
        "geckolib" | "geckolib3" => "geckolib".to_string(),
        "curios" | "curios-api" => "curios".to_string(),
        "sodium" | "embeddium" => lower,
        _ => cleaned.trim().to_string(),
    }
}

fn re_fabric_missing() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:could not find required mod|requires any version of|mod\s+.+\s+requires)\s*:?\s*([a-z0-9][a-z0-9_-]{1,40})")
            .expect("valid regex")
    })
}

fn re_forge_missing() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)Mod\s+([a-z0-9_-]{2,40})\s+requires\s+([a-z0-9_-]{2,40})")
            .expect("valid regex")
    })
}

fn re_class_version() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"class file version\s+(\d+)\.\d+").expect("valid regex")
    })
}

fn java_for_class_version(major: u32) -> &'static str {
    match major {
        52 => "Java 8",
        55 => "Java 11",
        61 => "Java 17",
        65 => "Java 21",
        69 => "Java 25",
        _ => "более свежая Java",
    }
}

fn extract_excerpt(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let interesting_idx = lines.iter().position(|l| {
        let lower = l.to_ascii_lowercase();
        lower.contains("caused by:")
            || lower.contains("exception")
            || lower.contains("outofmemoryerror")
            || lower.contains("could not find required mod")
            || lower.contains("incompatible mod set")
            || lower.contains("duplicate mods")
            || lower.contains("missing or unsupported mandatory dependencies")
            || lower.contains("glfw error")
    });
    let start = interesting_idx.unwrap_or_else(|| lines.len().saturating_sub(14));
    let end = (start + 14).min(lines.len());
    lines[start..end]
        .join("\n")
        .chars()
        .take(1800)
        .collect()
}

pub fn analyze_text(text: &str, source_name: &str, source_kind: &str) -> CrashAnalysis {
    let lower = text.to_ascii_lowercase();
    let mut issues: Vec<CrashIssue> = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    let mut push_issue = |issue: CrashIssue| {
        if seen_ids.insert(issue.id.clone()) {
            issues.push(issue);
        }
    };

    // 1. Out of memory
    if lower.contains("outofmemoryerror")
        || lower.contains("java heap space")
        || lower.contains("gc overhead limit exceeded")
        || lower.contains("insufficient memory for the java runtime")
    {
        push_issue(CrashIssue {
            id: "oom".into(),
            severity: "critical".into(),
            title: "Не хватило оперативной памяти".into(),
            summary: "Minecraft упёрся в выделенный лимит ОЗУ и закрылся. Это часто бывает со сборками, шейдерами или большой дальностью прорисовки.".into(),
            detail: "В логе найдена ошибка нехватки памяти Java (OutOfMemoryError).".into(),
            fix_kind: Some("bump_ram".into()),
            fix_label: Some("Добавить +2 ГБ ОЗУ".into()),
            fix_payload: Some("2048".into()),
        });
    }

    // 2. Missing Fabric API / MixinBooter / known class dependencies / required mods
    let mut found_missing_mod = false;
    let known_class_deps: &[(&str, &str, &str, &str)] = &[
        ("zone/rong/mixinbooter", "mixinbooter", "MixinBooter", "Мод для Forge 1.12.2 требует библиотеку MixinBooter (используется EntityCulling и другими модами с Mixin)."),
        ("me/shedaniel/cloth", "cloth-config", "Cloth Config", "Один из модов требует библиотеку Cloth Config."),
        ("dev/architectury", "architectury-api", "Architectury API", "Один из модов требует библиотеку Architectury API."),
        ("software/bernie/geckolib", "geckolib", "GeckoLib", "Один из модов требует библиотеку анимаций GeckoLib."),
        ("top/theillusivec4/curios", "curios", "Curios API", "Один из модов требует библиотеку Curios API."),
        ("net/fabricmc/fabric/api", "fabric-api", "Fabric API", "Один из модов требует библиотеку Fabric API."),
        ("net/fabricmc/language/kotlin", "fabric-language-kotlin", "Fabric Language Kotlin", "Один из модов требует библиотеку Fabric Language Kotlin."),
    ];
    for (pattern, slug, title, summary) in known_class_deps {
        if lower.contains(pattern) {
            found_missing_mod = true;
            push_issue(CrashIssue {
                id: format!("missing-mod-{slug}"),
                severity: "critical".into(),
                title: format!("Не хватает мода {title}"),
                summary: (*summary).into(),
                detail: format!("Нажмите кнопку ниже — Helios сам скачает и установит {title} вместе со всеми нужными зависимостями."),
                fix_kind: Some("install_mod".into()),
                fix_label: Some(format!("Исправить автоматически (поставить {title})")),
                fix_payload: Some((*slug).into()),
            });
        }
    }

    if !found_missing_mod
        && lower.contains("fabric-api")
        && (lower.contains("could not find")
            || lower.contains("requires")
            || lower.contains("missing")
            || lower.contains("not installed"))
    {
        found_missing_mod = true;
        push_issue(CrashIssue {
            id: "missing-fabric-api".into(),
            severity: "critical".into(),
            title: "Не хватает мода Fabric API".into(),
            summary: "Один или несколько модов просят библиотеку Fabric API, но она не установлена в эту сборку.".into(),
            detail: "Нажмите кнопку ниже — Helios сам установит Fabric API под версию игры.".into(),
            fix_kind: Some("install_mod".into()),
            fix_label: Some("Исправить автоматически (поставить Fabric API)".into()),
            fix_payload: Some("fabric-api".into()),
        });
    } else if !found_missing_mod {
        if let Some(caps) = re_fabric_missing().captures(text) {
            let candidate = clean_mod_slug(&caps[1]);
            if !candidate.is_empty()
                && !matches!(
                    candidate.to_ascii_lowercase().as_str(),
                    "java" | "minecraft" | "fabricloader" | "forge" | "neoforge" | "quilt_loader" | "the" | "a" | "any"
                )
            {
                found_missing_mod = true;
                push_issue(CrashIssue {
                    id: format!("missing-mod-{}", candidate.to_ascii_lowercase()),
                    severity: "critical".into(),
                    title: format!("Похоже, не хватает мода «{candidate}»"),
                    summary: format!("Один из установленных модов требует зависимость «{candidate}», которой нет в папке mods."),
                    detail: "Helios может попробовать найти и поставить этот мод вместе с зависимостями автоматически.".into(),
                    fix_kind: Some("install_mod".into()),
                    fix_label: Some(format!("Исправить автоматически (поставить «{candidate}»)")),
                    fix_payload: Some(candidate),
                });
            }
        } else if let Some(caps) = re_forge_missing().captures(text) {
            let dep = clean_mod_slug(&caps[2]);
            if !dep.is_empty()
                && !matches!(
                    dep.to_ascii_lowercase().as_str(),
                    "java" | "minecraft" | "forge" | "neoforge" | "fabricloader"
                )
            {
                found_missing_mod = true;
                push_issue(CrashIssue {
                    id: format!("missing-mod-{}", dep.to_ascii_lowercase()),
                    severity: "critical".into(),
                    title: format!("Не хватает зависимости «{dep}»"),
                    summary: format!("Мод «{}» не запускается без мода «{dep}».", clean_mod_slug(&caps[1])),
                    detail: "Helios может автоматически найти и установить этот мод под вашу версию игры и загрузчик.".into(),
                    fix_kind: Some("install_mod".into()),
                    fix_label: Some(format!("Исправить автоматически (поставить «{dep}»)")),
                    fix_payload: Some(dep),
                });
            }
        }
    }

    // 3. Java version mismatch
    if lower.contains("unsupportedclassversionerror") || lower.contains("compiled by a more recent version of the java runtime") {
        let needed = re_class_version()
            .captures(text)
            .and_then(|c| c[1].parse::<u32>().ok())
            .map(java_for_class_version)
            .unwrap_or("подходящая версия Java");
        push_issue(CrashIssue {
            id: "java-mismatch".into(),
            severity: "critical".into(),
            title: "Неподходящая версия Java".into(),
            summary: format!("Игра или один из модов собран под {needed}, а сейчас используется другая Java."),
            detail: "Очистите поле «Путь к Java» в настройках Helios, чтобы лаунчер сам выбрал нужный runtime от Mojang.".into(),
            fix_kind: Some("open_settings".into()),
            fix_label: Some("Открыть настройки Java".into()),
            fix_payload: None,
        });
    }

    // 4. Duplicate mods
    if lower.contains("duplicate mods found") || lower.contains("found duplicate mods") || lower.contains("mod loading error has occurred") && lower.contains("duplicate") {
        push_issue(CrashIssue {
            id: "duplicate-mods".into(),
            severity: "critical".into(),
            title: "Две копии одного и того же мода".into(),
            summary: "В папке mods лежат две версии или два файла одного мода — игра не знает, какой выбрать.".into(),
            detail: "Откройте вкладку установленных модов или папку сборки и удалите старый дубликат.".into(),
            fix_kind: Some("open_mods".into()),
            fix_label: Some("Открыть установленные моды".into()),
            fix_payload: None,
        });
    }

    // 5. Incompatible mods / Mixin conflict
    if lower.contains("incompatible mod set") || lower.contains("missing or unsupported mandatory dependencies") {
        push_issue(CrashIssue {
            id: "incompatible-mods".into(),
            severity: "critical".into(),
            title: "Несовместимые моды в сборке".into(),
            summary: "Часть модов не подходит под текущую версию Minecraft или конфликтует между собой.".into(),
            detail: "Проверьте обновления модов (кнопка «Обновить всё») или уберите недавно добавленный мод.".into(),
            fix_kind: Some("open_mods".into()),
            fix_label: Some("Проверить моды".into()),
            fix_payload: None,
        });
    } else if lower.contains("mixinapplyerror") || lower.contains("mixin transformation") || lower.contains("spongepowered.asm.mixin") {
        push_issue(CrashIssue {
            id: "mixin-conflict".into(),
            severity: "warning".into(),
            title: "Конфликт модов при запуске (Mixin)".into(),
            summary: "Два мода попытались изменить одну и ту же часть игры по-разному и помешали друг другу.".into(),
            detail: "Часто помогает обновить все моды до последних версий или откатить последнее обновление.".into(),
            fix_kind: Some("open_mods".into()),
            fix_label: Some("Открыть моды".into()),
            fix_payload: None,
        });
    }

    // 6. GPU / OpenGL / Drivers
    if lower.contains("glfw error")
        || lower.contains("driver does not appear to support opengl")
        || lower.contains("nvoglv64")
        || lower.contains("atio6axx")
        || lower.contains("igxelpicd")
        || lower.contains("pixel format not accelerated")
    {
        push_issue(CrashIssue {
            id: "gpu-opengl".into(),
            severity: "critical".into(),
            title: "Ошибка видеокарты или OpenGL".into(),
            summary: "Драйвер видеокарты не справился с окном Minecraft или тяжёлым шейдером.".into(),
            detail: "Попробуйте обновить драйвер видеокарты, временно выключить шейдеры или перезагрузить компьютер.".into(),
            fix_kind: Some("open_folder".into()),
            fix_label: Some("Открыть папку сборки".into()),
            fix_payload: None,
        });
    }

    // 7. World / Chunk / NBT corruption
    if lower.contains("exception in server tick loop")
        || lower.contains("failed to load level")
        || lower.contains("corrupted") && lower.contains("chunk")
        || lower.contains("reportedexception: loading entity nbt")
    {
        push_issue(CrashIssue {
            id: "world-error".into(),
            severity: "warning".into(),
            title: "Ошибка при загрузке мира".into(),
            summary: "Игра споткнулась о повреждённый чанк, сущность или данные сохранения.".into(),
            detail: "Проверьте резервные копии мира и попробуйте восстановиться из последней точки сохранения.".into(),
            fix_kind: Some("open_worlds".into()),
            fix_label: Some("Открыть миры и копии".into()),
            fix_payload: None,
        });
    }

    // 8. Missing main class / broken classpath or library (only if no specific mod dependency was already diagnosed)
    if !found_missing_mod
        && (lower.contains("could not find or load main class")
            || lower.contains("classnotfoundexception")
            || lower.contains("noclassdeffounderror"))
    {
        push_issue(CrashIssue {
            id: "missing-class".into(),
            severity: "critical".into(),
            title: "Не найдена библиотека или главный класс запуска".into(),
            summary: "Java не смогла найти нужный класс игры или загрузчика — обычно это повреждённая/недокачанная библиотека или ошибка аргументов запуска.".into(),
            detail: "Попробуйте обновить Helios до последней версии или заново подготовить сборку.".into(),
            fix_kind: Some("open_folder".into()),
            fix_label: Some("Открыть папку сборки".into()),
            fix_payload: None,
        });
    }

    // 9. Access violation / native crash
    drop(push_issue);
    if lower.contains("hs_err_pid") || (lower.contains("exception_access_violation") && issues.is_empty()) {
        if seen_ids.insert("native-crash".into()) {
            issues.push(CrashIssue {
                id: "native-crash".into(),
                severity: "critical".into(),
                title: "Сбой внутри Java или драйвера".into(),
                summary: "Процесс игры аварийно завершился на системном уровне — чаще всего из-за видеодрайвера или нестабильного мода.".into(),
                detail: "Попробуйте обновить драйверы или проверить последний мод, который вы ставили.".into(),
                fix_kind: Some("open_folder".into()),
                fix_label: Some("Открыть папку сборки".into()),
                fix_payload: None,
            });
        }
    }

    if issues.is_empty() {
        issues.push(CrashIssue {
            id: "unknown".into(),
            severity: "info".into(),
            title: "Неизвестная причина завершения".into(),
            summary: "Автоматически точную причину определить не удалось, но ниже показан самый важный фрагмент лога.".into(),
            detail: "Обычно проблема видна в строках со словами Exception или Caused by. При желании можно открыть папку сборки и посмотреть полный отчёт.".into(),
            fix_kind: Some("open_folder".into()),
            fix_label: Some("Открыть папку сборки".into()),
            fix_payload: None,
        });
    }

    CrashAnalysis {
        found: true,
        source_name: source_name.to_string(),
        source_kind: source_kind.to_string(),
        analyzed_at: Utc::now().to_rfc3339(),
        issues,
        excerpt: extract_excerpt(text),
    }
}

pub fn analyze_instance_crash(paths: &Paths, instance_id: &str) -> CrashAnalysis {
    let instance_dir = paths.instance_dir(instance_id);
    let crash_dir = instance_dir.join("crash-reports");
    let logs_dir = instance_dir.join("logs");

    let latest_crash = newest_file(&crash_dir, "txt", Some("crash-"));
    let latest_log = newest_file(&logs_dir, "log", Some("helios-"))
        .or_else(|| newest_file(&logs_dir, "log", None));

    // Prefer whichever is newer between crash-reports and logs.
    let chosen = match (latest_crash, latest_log) {
        (Some((ct, cp)), Some((lt, lp))) => {
            if ct >= lt {
                Some(("crash-report", cp))
            } else {
                Some(("log", lp))
            }
        }
        (Some((_, cp)), None) => Some(("crash-report", cp)),
        (None, Some((_, lp))) => Some(("log", lp)),
        (None, None) => None,
    };

    let Some((kind, path)) = chosen else {
        return CrashAnalysis {
            found: false,
            source_name: String::new(),
            source_kind: String::new(),
            analyzed_at: Utc::now().to_rfc3339(),
            issues: Vec::new(),
            excerpt: String::new(),
        };
    };

    let Some(text) = read_tail_lossy(&path, 2 * 1024 * 1024) else {
        return CrashAnalysis {
            found: false,
            source_name: String::new(),
            source_kind: String::new(),
            analyzed_at: Utc::now().to_rfc3339(),
            issues: Vec::new(),
            excerpt: String::new(),
        };
    };
    let source_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("log")
        .to_string();
    analyze_text(&text, &source_name, kind)
}

#[cfg(test)]
mod tests {
    use super::analyze_text;

    #[test]
    fn diagnoses_oom_and_offers_ram_bump() {
        let log = "Error: java.lang.OutOfMemoryError: Java heap space\n\tat net.minecraft.client.Main.main";
        let res = analyze_text(log, "latest.log", "log");
        assert!(res.found);
        assert!(res.issues.iter().any(|i| i.id == "oom" && i.fix_kind.as_deref() == Some("bump_ram")));
    }

    #[test]
    fn diagnoses_missing_fabric_api() {
        let log = "Could not find required mod: sodium requires {fabric-api @ [*]}";
        let res = analyze_text(log, "crash.txt", "crash-report");
        assert!(res.issues.iter().any(|i| i.id == "missing-fabric-api" && i.fix_kind.as_deref() == Some("install_mod") && i.fix_payload.as_deref() == Some("fabric-api")));
    }

    #[test]
    fn diagnoses_missing_mixinbooter_with_autofix() {
        let log = "Caused by: java.lang.NoClassDefFoundError: zone/rong/mixinbooter/IEarlyMixinLoader";
        let res = analyze_text(log, "latest.log", "log");
        assert!(res.issues.iter().any(|i| i.id == "missing-mod-mixinbooter" && i.fix_kind.as_deref() == Some("install_mod") && i.fix_payload.as_deref() == Some("mixinbooter")));
        assert!(!res.issues.iter().any(|i| i.id == "missing-class"));
    }

    #[test]
    fn diagnoses_java_class_version_mismatch() {
        let log = "java.lang.UnsupportedClassVersionError: mod/Main has been compiled by a more recent version of the Java Runtime (class file version 65.0)";
        let res = analyze_text(log, "latest.log", "log");
        let issue = res.issues.iter().find(|i| i.id == "java-mismatch").unwrap();
        assert!(issue.summary.contains("Java 21"));
    }

    #[test]
    fn diagnoses_generic_missing_mod() {
        let log = "Mod create requires fly_wheel 0.6.10 or above";
        let res = analyze_text(log, "crash.txt", "crash-report");
        assert!(res.issues.iter().any(|i| i.fix_kind.as_deref() == Some("install_mod") && i.fix_payload.as_deref() == Some("fly_wheel")));
    }
}
