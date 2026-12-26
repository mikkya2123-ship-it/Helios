use crate::core::paths::{sanitize_filename, Paths};
use chrono::Utc;
use regex::Regex;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};
use zip::ZipArchive;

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

const MAX_MISSING_MOD_ISSUES: usize = 12;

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

fn is_ignored_mod_id(raw: &str) -> bool {
    let s = raw.trim().to_ascii_lowercase();
    s.is_empty()
        || s.len() < 2
        || s.len() > 48
        || matches!(
            s.as_str(),
            "java"
                | "jre"
                | "jdk"
                | "minecraft"
                | "mc"
                | "mcp"
                | "forge"
                | "fml"
                | "minecraftforge"
                | "neoforge"
                | "fabricloader"
                | "fabric-loader"
                | "quilt_loader"
                | "quilt-loader"
                | "cleanroom"
                | "language"
                | "provider"
                | "javafml"
                | "lowcodefml"
                | "gml"
                | "fmlcore"
                | "mclanguage"
                | "javafmllanguage"
                | "builtin"
                | "the"
                | "a"
                | "an"
                | "any"
                | "all"
                | "one"
                | "both"
                | "either"
                | "version"
                | "versions"
                | "mod"
                | "mods"
                | "loader"
                | "above"
                | "below"
                | "later"
                | "earlier"
                | "between"
                | "installed"
                | "loaded"
                | "present"
                | "missing"
                | "available"
                | "compatible"
                | "incompatible"
                | "requires"
                | "required"
                | "only"
                | "supports"
                | "or"
                | "and"
                | "is"
                | "to"
                | "be"
                | "of"
                | "in"
                | "for"
                | "at"
                | "with"
                | "from"
                | "not"
                | "no"
                | "this"
                | "that"
                | "it"
                | "you"
                | "please"
                | "true"
                | "false"
                | "null"
                | "none"
                | "unknown"
        )
        || s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

pub fn normalize_mod_slug(raw: &str) -> String {
    let stripped = raw
        .trim()
        .trim_matches(|c: char| matches!(c, '\'' | '"' | '`' | ',' | ';' | ':' | ')' | '(' | '[' | ']' | '{' | '}' | '.'));
    // Strip legacy Forge version suffix like `baubles@[1.5.2,)`
    let stripped = stripped.split('@').next().unwrap_or(stripped).trim();
    let cleaned: String = stripped
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .take(48)
        .collect();
    let lower = cleaned.trim().to_ascii_lowercase().replace(' ', "-");
    // Any Fabric API sub-module (e.g. fabric-networking-api-v1, fabric-lifecycle-events-v1) belongs to fabric-api
    if lower == "fabric-api-base"
        || (lower.starts_with("fabric-")
            && (lower.ends_with("-v0")
                || lower.ends_with("-v1")
                || lower.ends_with("-v2")
                || lower.ends_with("-v3")))
    {
        return "fabric-api".to_string();
    }
    if lower.starts_with("quilted_fabric_") || lower.starts_with("quilted-fabric-") {
        return "qsl".to_string();
    }
    let compact: String = lower
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    match lower.as_str() {
        "fabric" | "fabric-api" | "fabricapi" | "fabric_api" | "quilted_fabric_api" | "qsl" => {
            if lower == "quilted_fabric_api" || lower == "qsl" {
                "qsl".to_string()
            } else {
                "fabric-api".to_string()
            }
        }
        "fabric-language-kotlin" | "fabric_language_kotlin" | "flk" => {
            "fabric-language-kotlin".to_string()
        }
        "kotlinforforge" | "kotlin_for_forge" | "kotlin-for-forge" | "kff" => {
            "kotlin-for-forge".to_string()
        }
        "cloth-config" | "cloth-config2" | "cloth_config" | "cloth_config2" | "clothconfig"
        | "clothconfig2" => "cloth-config".to_string(),
        "architectury" | "architectury-api" | "architectury_api" => "architectury-api".to_string(),
        "geckolib" | "geckolib3" | "geckolib4" => "geckolib".to_string(),
        "curios" | "curios-api" | "curios_api" => "curios".to_string(),
        "trinkets" | "trinkets-api" => "trinkets".to_string(),
        "yacl" | "yacl3" | "yet_another_config_lib" | "yet_another_config_lib_v3"
        | "yet-another-config-lib" => "yacl".to_string(),
        "puzzleslib" | "puzzles_lib" | "puzzles-lib" => "puzzles-lib".to_string(),
        "bookshelf" | "bookshelf_lib" | "bookshelf-lib" => "bookshelf-lib".to_string(),
        "supermartijn642corelib" | "supermartijn642s-core-lib" => {
            "supermartijn642s-core-lib".to_string()
        }
        "supermartijn642configlib" | "supermartijn642s-config-lib" => {
            "supermartijn642s-config-lib".to_string()
        }
        "forgeconfigapiport" | "forge_config_api_port" | "forge-config-api-port" => {
            "forge-config-api-port".to_string()
        }
        "resourcefullib" | "resourceful_lib" | "resourceful-lib" => "resourceful-lib".to_string(),
        "resourcefulconfig" | "resourceful_config" | "resourceful-config" => {
            "resourceful-config".to_string()
        }
        "entity_texture_features" | "entitytexturefeatures" | "etf" => {
            "entitytexturefeatures".to_string()
        }
        "entity_model_features" | "entitymodelfeatures" | "emf" => {
            "entity-model-features".to_string()
        }
        "owo" | "owolib" | "owo_lib" | "owo-lib" | "owo-sentinel" | "owo_sentinel" => {
            "owo-lib".to_string()
        }
        "cardinal-components" | "cardinal_components" | "cardinal-components-base"
        | "cardinal_components_base" | "cardinal-components-api" => {
            "cardinal-components-api".to_string()
        }
        "placeholder-api" | "placeholder_api" | "placeholderapi" => "placeholder-api".to_string(),
        "modmenu" | "mod_menu" | "mod-menu" => "modmenu".to_string(),
        "polymer" | "polymer-core" | "polymer_core" => "polymer".to_string(),
        "moonlight" | "moonlight_lib" | "moonlight-lib" | "selene" => "moonlight".to_string(),
        "lionfishapi" | "lionfish_api" | "lionfish-api" => "lionfishapi".to_string(),
        "playeranimator" | "player_animator" | "player-animator" | "player-animation-library" => {
            "playeranimator".to_string()
        }
        "smartbrainlib" | "smart_brain_lib" => "smartbrainlib".to_string(),
        "fzzy_config" | "fzzy-config" | "fzzyconfig" => "fzzy-config".to_string(),
        "corgilib" | "corgi_lib" | "corgi-lib" => "corgilib".to_string(),
        "athena" | "athena_ctm" | "athena-ctm" => "athena-ctm".to_string(),
        "ferritecore" | "ferrite_core" | "ferrite-core" => "ferrite-core".to_string(),
        "reeses-sodium-options" | "reeses_sodium_options" => "reeses-sodium-options".to_string(),
        "fly_wheel" | "flywheel" => "flywheel".to_string(),
        "iceandfire" | "ice_and_fire" | "ice-and-fire" => "ice-and-fire".to_string(),
        "creativecore" | "creative_core" => "creativecore".to_string(),
        "cofhcore" | "cofh_core" | "cofh-core" => "cofh-core".to_string(),
        "codechickenlib" | "codechicken_lib" => "codechicken-lib-1-8".to_string(),
        "mixinbooter" | "mixin_booter" => "mixinbooter".to_string(),
        "fermiumbooter" | "fermium_booter" => "fermiumbooter".to_string(),
        "midnightlib" | "midnight_lib" => "midnightlib".to_string(),
        "cloth-basic-math" | "cloth_basic_math" => "cloth-config".to_string(),
        "biomesoplenty" | "biomes_o_plenty" => "biomes-o-plenty".to_string(),
        "yungsapi" | "yungs_api" => "yungs-api".to_string(),
        "cristellib" | "cristel_lib" => "cristel-lib".to_string(),
        "modernfix" | "modern_fix" => "modernfix".to_string(),
        "immediatelyfast" => "immediatelyfast".to_string(),
        "entityculling" | "entity_culling" => "entityculling".to_string(),
        "xaerominimap" | "xaeros_minimap" => "xaeros-minimap".to_string(),
        "xaeroworldmap" | "xaeros_world_map" => "xaeros-world-map".to_string(),
        "voicechat" | "simplevoicechat" => "simple-voice-chat".to_string(),
        "plasmovoice" => "plasmo-voice".to_string(),
        "prism" => "prism-lib".to_string(),
        "octolib" | "octo_lib" => "octo-lib".to_string(),
        "kuma_api" | "kuma-api" => "kuma-api".to_string(),
        "forgified_fabric_api" | "forgified-fabric-api" => "forgified-fabric-api".to_string(),
        "mousetweaks" | "mouse_tweaks" => "mouse-tweaks".to_string(),
        "obscure_api" | "obscure-api" => "obscure-api".to_string(),
        "attributeslib" | "apothic_attributes" => "apothic-attributes".to_string(),
        "irons_spellbooks" | "irons-spellbooks" => "irons-spells-n-spellbooks".to_string(),
        "sophisticatedcore" | "sophisticated_core" => "sophisticated-core".to_string(),
        "sophisticatedbackpacks" | "sophisticated_backpacks" => {
            "sophisticated-backpacks".to_string()
        }
        "naturescompass" | "natures_compass" => "natures-compass".to_string(),
        "explorerscompass" | "explorers_compass" => "explorers-compass".to_string(),
        "carryon" | "carry_on" | "carry-on" => "carry-on".to_string(),
        "craftingtweaks" | "crafting_tweaks" | "crafting-tweaks" => "crafting-tweaks".to_string(),
        "epicfight" | "epic_fight" => "epic-fight".to_string(),
        "bettercombat" | "better_combat" => "better-combat".to_string(),
        "combatroll" | "combat_roll" => "combat-roll".to_string(),
        "spell_engine" | "spell-engine" => "spell-engine".to_string(),
        "spell_power" | "spell-power" => "spell-power".to_string(),
        "elytraslot" | "elytra_slot" => "elytra-slot".to_string(),
        "ae2" | "appliedenergistics2" => "ae2".to_string(),
        "tconstruct" | "tinkers" => "tinkers-construct".to_string(),
        "balm" | "collective" | "citadel" | "patchouli" | "glitchcore" | "konkrete" | "melody"
        | "lodestone" | "caelus" | "indium" | "bclib" | "cupboard" | "iceberg" | "searchables"
        | "framework" | "placebo" | "blueprint" | "zeta" | "autoreglib" | "malilib"
        | "botarium" | "polylib" | "accessories" | "connector" | "spectrelib" | "mixinextras"
        | "fancymenu" | "libipn" | "unionlib" | "expandability" | "appleskin" | "journeymap"
        | "quark" | "supplementaries" => lower,
        "terrablender" | "terra_blender" => "terrablender".to_string(),
        "azurelib" | "azure_lib" => "azurelib".to_string(),
        "jade" | "waila" | "hwyla" => "jade".to_string(),
        "sodium" | "embeddium" | "iris" | "oculus" => lower,
        "jei" | "rei" | "emi" | "wthit" | "mantle" | "ctm" | "baubles" | "pehkui"
        | "apoli" | "calio" | "rhino" | "kubejs" | "ldlib" | "coroutil" | "ponder" | "create" => {
            lower
        }
        _ => match compact.as_str() {
            "roughlyenoughitems" => "rei".to_string(),
            "justenoughitems" => "jei".to_string(),
            _ => lower,
        },
    }
}

fn friendly_mod_title(slug: &str) -> String {
    match slug {
        "fabric-api" => "Fabric API".into(),
        "fabric-language-kotlin" => "Fabric Language Kotlin".into(),
        "kotlin-for-forge" => "Kotlin for Forge".into(),
        "cloth-config" => "Cloth Config".into(),
        "architectury-api" => "Architectury API".into(),
        "geckolib" => "GeckoLib".into(),
        "curios" => "Curios API".into(),
        "trinkets" => "Trinkets".into(),
        "cardinal-components-api" => "Cardinal Components API".into(),
        "yacl" => "YetAnotherConfigLib (YACL)".into(),
        "puzzles-lib" => "Puzzles Lib".into(),
        "bookshelf-lib" => "Bookshelf".into(),
        "supermartijn642s-core-lib" => "SuperMartijn642's Core Lib".into(),
        "supermartijn642s-config-lib" => "SuperMartijn642's Config Lib".into(),
        "forge-config-api-port" => "Forge Config API Port".into(),
        "resourceful-lib" => "Resourceful Lib".into(),
        "resourceful-config" => "Resourceful Config".into(),
        "entitytexturefeatures" => "Entity Texture Features".into(),
        "entity-model-features" => "Entity Model Features".into(),
        "owo-lib" => "oωo (owo-lib)".into(),
        "placeholder-api" => "Text Placeholder API".into(),
        "modmenu" => "Mod Menu".into(),
        "polymer" => "Polymer".into(),
        "moonlight" => "Moonlight Lib".into(),
        "lionfishapi" => "Lionfish API".into(),
        "playeranimator" => "playerAnimator".into(),
        "smartbrainlib" => "SmartBrainLib".into(),
        "fzzy-config" => "Fzzy Config".into(),
        "corgilib" => "CorgiLib".into(),
        "athena-ctm" => "Athena".into(),
        "ferrite-core" => "FerriteCore".into(),
        "reeses-sodium-options" => "Reese's Sodium Options".into(),
        "flywheel" => "Flywheel".into(),
        "creativecore" => "CreativeCore".into(),
        "cofh-core" => "CoFH Core".into(),
        "mixinbooter" => "MixinBooter".into(),
        "fermiumbooter" => "FermiumBooter".into(),
        "midnightlib" => "MidnightLib".into(),
        "balm" => "Balm".into(),
        "collective" => "Collective".into(),
        "citadel" => "Citadel".into(),
        "patchouli" => "Patchouli".into(),
        "terrablender" => "TerraBlender".into(),
        "glitchcore" => "GlitchCore".into(),
        "konkrete" => "Konkrete".into(),
        "melody" => "Melody".into(),
        "lodestone" => "Lodestone".into(),
        "azurelib" => "AzureLib".into(),
        "caelus" => "Caelus API".into(),
        "indium" => "Indium".into(),
        "sodium" => "Sodium".into(),
        "embeddium" => "Embeddium".into(),
        "iris" => "Iris Shaders".into(),
        "oculus" => "Oculus".into(),
        "jei" => "JEI".into(),
        "rei" => "Roughly Enough Items".into(),
        "emi" => "EMI".into(),
        "qsl" => "Quilted Fabric API / QSL".into(),
        "baubles" => "Baubles".into(),
        "ctm" => "ConnectedTexturesMod".into(),
        "mantle" => "Mantle".into(),
        "pehkui" => "Pehkui".into(),
        "rhino" => "Rhino".into(),
        "kubejs" => "KubeJS".into(),
        "coroutil" => "CoroUtil".into(),
        "yungs-api" => "YUNG's API".into(),
        "cristel-lib" => "Cristel Lib".into(),
        "modernfix" => "ModernFix".into(),
        "immediatelyfast" => "ImmediatelyFast".into(),
        "entityculling" => "Entity Culling".into(),
        "forgified-fabric-api" => "Forgified Fabric API".into(),
        "prism-lib" => "Prism".into(),
        "iceberg" => "Iceberg".into(),
        "malilib" => "MaLiLib".into(),
        "autoreglib" => "AutoRegLib".into(),
        "placebo" => "Placebo".into(),
        "blueprint" => "Blueprint".into(),
        "zeta" => "Zeta".into(),
        "framework" => "Framework".into(),
        "searchables" => "Searchables".into(),
        "kuma-api" => "Kuma API".into(),
        "botarium" => "Botarium".into(),
        "sophisticated-core" => "Sophisticated Core".into(),
        "obscure-api" => "Obscure API".into(),
        "apothic-attributes" => "Apothic Attributes".into(),
        "irons-spells-n-spellbooks" => "Iron's Spells 'n Spellbooks".into(),
        "better-combat" => "Better Combat".into(),
        "combat-roll" => "Combat Roll".into(),
        "spell-engine" => "Spell Engine".into(),
        "spell-power" => "Spell Power".into(),
        "biomes-o-plenty" => "Biomes O' Plenty".into(),
        "connector" => "Sinytra Connector".into(),
        "mixinextras" => "MixinExtras".into(),
        "bclib" => "BCLib".into(),
        "jade" => "Jade".into(),
        "ae2" => "Applied Energistics 2".into(),
        "fancymenu" => "FancyMenu".into(),
        "accessories" => "Accessories".into(),
        "simple-voice-chat" => "Simple Voice Chat".into(),
        other => other.to_string(),
    }
}

// ----------------------------- Regexes -----------------------------

fn re_forge_dep_block() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)Mod ID:\s*'([^']+)'\s*,\s*Requested by:\s*'([^']+)'\s*,\s*Expected range:\s*'([^']+)'\s*,\s*Actual version:\s*'([^']+)'",
        )
        .expect("valid regex")
    })
}

fn re_fabric_missing_line() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)Mod\s+'([^']+)'\s*\(([^)]+)\)\s+[^\n]*?requires\s+(?:version\s+([^\n,]+?)\s+of\s+|any\s+version\s+of\s+)(?:mod\s+)?(?:'[^']+'\s*\(([^)]+)\)|([a-z0-9][a-z0-9_.-]{1,48}))\s*,\s*(?:which is missing|but only (?:the wrong version is present:\s*([^\n!]+)|version\s+([^\s!,]+)\s+is present))",
        )
        .expect("valid regex")
    })
}

fn re_fabric_solution_install() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?im)^\s*-\s*Install\s+([a-z0-9][a-z0-9_.-]{1,48})(?:\s*,\s*([^.\r\n]+))?",
        )
        .expect("valid regex")
    })
}

fn re_forge_language_provider() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)needs\s+language\s+provider\s+([a-z0-9_-]{2,40}):([0-9][^\s]*)",
        )
        .expect("valid regex")
    })
}

fn re_legacy_missing_mods_colon() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?im)^\t+([a-zA-Z][a-zA-Z0-9_-]{1,40})\s*:\s*([\[\(]?[^\r\n]{1,32})\r?$")
            .expect("valid regex")
    })
}

fn re_fabric_incompat_line() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)Mod\s+'([^']+)'\s*\(([^)]+)\)\s+[^\n]*?is incompatible with\s+[^\n]*?(?:'([^']+)'\s*\(([^)]+)\)|mod\s+([a-z0-9_-]{2,48}))",
        )
        .expect("valid regex")
    })
}

fn re_fabric_old_required() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)could not find required mod:\s*([a-z0-9_-]{2,48})\s+requires\s+\{?\s*([a-z0-9_-]{2,48})",
        )
        .expect("valid regex")
    })
}

fn re_quilt_missing() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)missing (?:mandatory )?dependency\s+'([a-z0-9_-]{2,48})'\s+for\s+mod\s+'([^']+)'")
            .expect("valid regex")
    })
}

fn re_legacy_missing_mods_exc() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)MissingModsException:\s*Mod\s+([a-z0-9_.-]+)(?:\s*\([^)]+\))?\s+requires\s+\[([^\]]+)\]",
        )
        .expect("valid regex")
    })
}

fn re_legacy_requires_mod() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)The mod\s+([a-z0-9_.-]+)(?:\s*\([^)]+\))?\s+requires\s+mods?\s+\[?([a-z0-9_.,@\s\(\)\[\]-]+?)\]?\s+to be available",
        )
        .expect("valid regex")
    })
}

fn re_forge_prose_requires() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:Failure message:\s*)?Mod\s+([a-z0-9_-]{2,40})\s+requires\s+([a-z0-9_-]{2,40})\s+(?:version\s+)?([0-9][0-9A-Za-z_.+-]*(?:\s+or\s+(?:above|later|below|earlier)(?:,\s*and\s+(?:below|above)\s+[0-9][0-9A-Za-z_.+-]*)?)?)(?:\r?\n\s*Currently,\s*[a-z0-9_-]+\s+is\s+(not installed|[0-9][^\r\n.]*))?",
        )
        .expect("valid regex")
    })
}

fn re_forge_duplicate_block() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)Mod ID:\s*'([^']+)'\s+from mod files:\s*([^\r\n]+)")
            .expect("valid regex")
    })
}

fn re_corrupt_jar() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:ZipException|Invalid mod file|error in opening zip file|Failed to load mod file|corrupt(?:ed)? mod)[^\r\n]{0,120}?([A-Za-z0-9][A-Za-z0-9_.+ ()-]{2,80}\.jar)",
        )
        .expect("valid regex")
    })
}

fn re_jar_filename() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"([A-Za-z0-9][A-Za-z0-9_.+()-]{2,80}\.jar)").expect("valid regex")
    })
}

fn re_class_version() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"class file version\s+(\d+)\.\d+").expect("valid regex"))
}

fn re_module_resolution() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)ResolutionException:\s*Modules?\s+([A-Za-z0-9_.-]+)\s+and\s+([A-Za-z0-9_.-]+)\s+export package\s+([A-Za-z0-9_.-]+)")
            .expect("valid regex")
    })
}

fn re_requires_java() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)requires?\s+java\s+(\d+)").expect("valid regex"))
}

fn re_mixin_culprit() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:from mod|mod)\s+'?([a-z0-9_-]{2,40})'?\s+(?:failed|caused|mixins)|(?:mixins\.|mixin\.)([a-z0-9_-]{2,40})\.json")
            .expect("valid regex")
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

fn find_matching_jar(installed_jars: &[String], mod_id_or_file: &str) -> Option<String> {
    let needle = mod_id_or_file.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    if let Some(exact) = installed_jars
        .iter()
        .find(|j| j.eq_ignore_ascii_case(&needle))
    {
        return Some(exact.clone());
    }
    let clean_needle: String = needle
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if clean_needle.len() < 4 {
        return None;
    }
    installed_jars
        .iter()
        .find(|j| {
            let jl = j.to_ascii_lowercase();
            let jc: String = jl.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            jl.starts_with(&needle) || jc.starts_with(&clean_needle)
        })
        .cloned()
}

fn extract_excerpt(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let interesting_idx = lines.iter().position(|l| {
        let lower = l.to_ascii_lowercase();
        lower.contains("missing or unsupported mandatory dependencies")
            || lower.contains("missingmodsexception")
            || lower.contains("incompatible mod set")
            || lower.contains("could not find required mod")
            || lower.contains("duplicate mods")
            || lower.contains("failure message:")
            || lower.contains("mod id: '")
            || lower.contains("outofmemoryerror")
            || lower.contains("unsupportedclassversionerror")
            || lower.contains("noclassdeffounderror")
            || lower.contains("classnotfoundexception")
            || lower.contains("zipexception")
            || lower.contains("resolutionexception")
            || lower.contains("caused by:")
            || lower.contains("glfw error")
    });
    let start = interesting_idx.unwrap_or_else(|| lines.len().saturating_sub(18));
    let end = (start + 18).min(lines.len());
    lines[start..end]
        .join("\n")
        .chars()
        .take(2200)
        .collect()
}

struct MissingDepEntry {
    slug: String,
    requester: Option<String>,
    expected: Option<String>,
    actual: Option<String>,
    reason: Option<String>,
    is_outdated: bool,
}

fn known_class_deps() -> &'static [(&'static str, &'static str, &'static str)] {
    // (lowercase class path substring, modrinth slug, loader scope: "any" | "fabric" | "forge")
    &[
        ("zone/rong/mixinbooter", "mixinbooter", "forge"),
        ("fermiumbooter/", "fermiumbooter", "forge"),
        ("baubles/api", "baubles", "forge"),
        ("team/chisel/ctm", "ctm", "forge"),
        ("cofh/core", "cofh-core", "forge"),
        ("codechicken/lib", "codechicken-lib-1-8", "forge"),
        ("slimeknights/mantle", "mantle", "forge"),
        ("net/fabricmc/fabric/api", "fabric-api", "fabric"),
        ("net/fabricmc/language/kotlin", "fabric-language-kotlin", "fabric"),
        ("thedarkcolour/kotlinforforge", "kotlin-for-forge", "forge"),
        ("me/shedaniel/cloth", "cloth-config", "any"),
        ("me/shedaniel/math", "cloth-config", "any"),
        ("dev/architectury", "architectury-api", "any"),
        ("software/bernie/geckolib", "geckolib", "any"),
        ("vazkii/autoreglib", "autoreglib", "forge"),
        ("org/violetmoon/zeta", "zeta", "forge"),
        ("com/blamejared/searchables", "searchables", "any"),
        ("com/mrcrayfish/framework", "framework", "any"),
        ("dev/shadowsoffire/placebo", "placebo", "forge"),
        ("com/teamabnormals/blueprint", "blueprint", "forge"),
        ("fi/dy/masa/malilib", "malilib", "fabric"),
        ("com/anthonyhilyard/iceberg", "iceberg", "any"),
        ("com/anthonyhilyard/prism", "prism-lib", "any"),
        ("earth/terrarium/botarium", "botarium", "any"),
        ("net/p3pp3rf1y/sophisticatedcore", "sophisticated-core", "forge"),
        ("com/llamalad7/mixinextras", "mixinextras", "any"),
        ("net/blay09/mods/kuma", "kuma-api", "any"),
        ("org/embeddedt/modernfix", "modernfix", "any"),
        ("net/coderbot/batchedentityrendering", "iris", "fabric"),
        ("com/obscuria/obscureapi", "obscure-api", "any"),
        ("net/spell_engine", "spell-engine", "any"),
        ("net/spell_power", "spell-power", "any"),
        ("de/keksuccino/fancymenu", "fancymenu", "any"),
        ("org/quiltmc/qsl", "qsl", "fabric"),
        ("org/sinytra/connector", "connector", "forge"),
        ("com/simibubi/create", "create", "any"),
        ("top/theillusivec4/curios", "curios", "forge"),
        ("dev/emi/trinkets", "trinkets", "fabric"),
        ("dev/onyxstudios/cca", "cardinal-components-api", "fabric"),
        ("org/ladysnake/cca", "cardinal-components-api", "fabric"),
        ("dev/isxander/yacl", "yacl", "any"),
        ("eu/midnightdust/lib", "midnightlib", "any"),
        ("com/terraformersmc/modmenu", "modmenu", "fabric"),
        ("eu/pb4/placeholders", "placeholder-api", "fabric"),
        ("eu/pb4/polymer", "polymer", "fabric"),
        ("fuzs/puzzleslib", "puzzles-lib", "any"),
        ("net/blay09/mods/balm", "balm", "any"),
        ("com/natamus/collective", "collective", "any"),
        ("net/darkhax/bookshelf", "bookshelf-lib", "any"),
        ("net/mehvahdjukaar/moonlight", "moonlight", "any"),
        ("team/creative/creativecore", "creativecore", "any"),
        ("com/jozufozu/flywheel", "flywheel", "any"),
        ("dev/engine_room/flywheel", "flywheel", "any"),
        ("dev/kosmx/playeranim", "playeranimator", "any"),
        ("com/github/alexthe666/citadel", "citadel", "forge"),
        ("com/github/l_ender/lionfishapi", "lionfishapi", "forge"),
        ("mod/azure/azurelib", "azurelib", "any"),
        ("net/tslat/smartbrainlib", "smartbrainlib", "any"),
        ("me/fzzyhm4strs/fzzy_config", "fzzy-config", "any"),
        ("traben/entity_texture_features", "entitytexturefeatures", "any"),
        ("traben/entity_model_features", "entity-model-features", "any"),
        ("link/infra/indium", "indium", "fabric"),
        ("me/jellysquid/mods/sodium", "sodium", "fabric"),
        ("net/caffeinemc/mods/sodium", "sodium", "any"),
        ("org/embeddedt/embeddium", "embeddium", "forge"),
        ("net/irisshaders/iris", "iris", "any"),
        ("net/coderbot/iris", "iris", "fabric"),
        ("io/wispforest/owo", "owo-lib", "fabric"),
        ("fuzs/forgeconfigapiport", "forge-config-api-port", "fabric"),
        ("com/supermartijn642/core", "supermartijn642s-core-lib", "any"),
        ("com/supermartijn642/config", "supermartijn642s-config-lib", "any"),
        ("com/teamresourceful/resourcefullib", "resourceful-lib", "any"),
        ("com/teamresourceful/resourcefulconfig", "resourceful-config", "any"),
        ("team/lodestar/lodestone", "lodestone", "any"),
        ("vazkii/patchouli", "patchouli", "any"),
        ("terrablender/api", "terrablender", "any"),
        ("glitchcore/event", "glitchcore", "any"),
        ("corgitaco/corgilib", "corgilib", "any"),
        ("de/keksuccino/konkrete", "konkrete", "any"),
        ("de/keksuccino/melody", "melody", "any"),
        ("mezz/jei", "jei", "any"),
        ("me/shedaniel/rei", "rei", "any"),
        ("dev/emi/emi", "emi", "any"),
        ("io/github/apace100/apoli", "apoli", "fabric"),
        ("virtuoel/pehkui", "pehkui", "any"),
        ("dev/latvian/mods/rhino", "rhino", "any"),
        ("dev/latvian/mods/kubejs", "kubejs", "any"),
        ("coroutil/", "coroutil", "forge"),
    ]
}

fn scope_matches_loader(scope: &str, loader: &str) -> bool {
    if loader.is_empty() || scope == "any" {
        return true;
    }
    match scope {
        "fabric" => matches!(loader, "fabric" | "quilt"),
        "forge" => matches!(loader, "forge" | "neoforge"),
        _ => true,
    }
}

fn push_missing_dep(
    map: &mut HashMap<String, MissingDepEntry>,
    order: &mut Vec<String>,
    entry: MissingDepEntry,
) {
    if entry.slug.is_empty() || is_ignored_mod_id(&entry.slug) {
        return;
    }
    let key = entry.slug.to_ascii_lowercase();
    if let Some(existing) = map.get_mut(&key) {
        if existing.requester.is_none() {
            existing.requester = entry.requester;
        }
        if existing.expected.is_none() {
            existing.expected = entry.expected;
        }
        if existing.actual.is_none() {
            existing.actual = entry.actual;
        }
        if existing.reason.is_none() {
            existing.reason = entry.reason;
        }
        existing.is_outdated |= entry.is_outdated;
    } else {
        order.push(key.clone());
        map.insert(key, entry);
    }
}

fn loader_label(loader: &str) -> &'static str {
    match loader {
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        _ => "загрузчика",
    }
}

pub fn analyze_text_for_instance(
    text: &str,
    source_name: &str,
    source_kind: &str,
    loader: &str,
    installed_jars: &[String],
) -> CrashAnalysis {
    let loader_norm = loader.trim().to_ascii_lowercase();
    let lower = text.to_ascii_lowercase();
    let mut issues: Vec<CrashIssue> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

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
            summary: "Minecraft упёрся в выделенный лимит ОЗУ и закрылся. Часто бывает со сборками, шейдерами или большой дальностью прорисовки.".into(),
            detail: "В логе найдена ошибка нехватки памяти Java (OutOfMemoryError).".into(),
            fix_kind: Some("bump_ram".into()),
            fix_label: Some("Добавить +2 ГБ ОЗУ".into()),
            fix_payload: Some("2048".into()),
        });
    }

    // 2. Collect ALL missing/outdated dependencies across Forge, NeoForge, Fabric, Quilt, 1.7.10–1.12.2, and class errors!
    let mut missing_map: HashMap<String, MissingDepEntry> = HashMap::new();
    let mut missing_order: Vec<String> = Vec::new();
    let mut needs_newer_loader = false;
    let mut loader_need_note: Option<String> = None;
    let mut needs_other_mc: Option<String> = None;

    // 2a. Forge 1.13–1.20.4 & NeoForge mandatory dependency block (captures EVERY entry)
    for caps in re_forge_dep_block().captures_iter(text) {
        let dep_raw = caps[1].trim();
        let req_raw = caps[2].trim();
        let expected = caps[3].trim();
        let actual = caps[4].trim();
        let dep_lower = dep_raw.to_ascii_lowercase();
        if matches!(dep_lower.as_str(), "forge" | "neoforge" | "fabricloader" | "quilt_loader") {
            needs_newer_loader = true;
            loader_need_note = Some(format!(
                "Мод «{req_raw}» требует {dep_raw} версии {expected} (сейчас: {actual})."
            ));
            continue;
        }
        if dep_lower == "minecraft" {
            needs_other_mc = Some(format!(
                "Мод «{req_raw}» сделан под Minecraft {expected} (сейчас: {actual})."
            ));
            continue;
        }
        if dep_lower == "java" {
            continue;
        }
        let is_missing = actual.eq_ignore_ascii_case("[missing]")
            || actual.eq_ignore_ascii_case("missing")
            || actual.eq_ignore_ascii_case("none");
        let slug = normalize_mod_slug(dep_raw);
        push_missing_dep(
            &mut missing_map,
            &mut missing_order,
            MissingDepEntry {
                slug,
                requester: Some(req_raw.to_string()),
                expected: Some(expected.to_string()),
                actual: if is_missing { None } else { Some(actual.to_string()) },
                reason: None,
                is_outdated: !is_missing,
            },
        );
    }

    // 2b. Fabric / Quilt multi-line Incompatible mod set! (captures EVERY line)
    for caps in re_fabric_missing_line().captures_iter(text) {
        let req_name = caps[1].trim();
        let expected = caps.get(3).map(|m| m.as_str().trim().to_string());
        let dep_raw = caps
            .get(4)
            .or_else(|| caps.get(5))
            .map(|m| m.as_str().trim())
            .unwrap_or("");
        let wrong_actual = caps
            .get(6)
            .or_else(|| caps.get(7))
            .map(|m| m.as_str().trim().to_string());
        let dep_lower = dep_raw.to_ascii_lowercase();

        if matches!(dep_lower.as_str(), "fabricloader" | "fabric-loader" | "quilt_loader" | "forge" | "neoforge") {
            needs_newer_loader = true;
            loader_need_note = Some(format!(
                "Мод «{req_name}» просит {dep_raw} {}{}.",
                expected.as_deref().unwrap_or("новее"),
                wrong_actual
                    .as_deref()
                    .map(|a| format!(" (сейчас: {a})"))
                    .unwrap_or_default()
            ));
            continue;
        }
        if dep_lower == "minecraft" {
            needs_other_mc = Some(format!(
                "Мод «{req_name}» требует Minecraft {}{}.",
                expected.as_deref().unwrap_or("другой версии"),
                wrong_actual
                    .as_deref()
                    .map(|a| format!(" (сейчас: {a})"))
                    .unwrap_or_default()
            ));
            continue;
        }
        if dep_lower == "java" {
            continue;
        }
        let slug = normalize_mod_slug(dep_raw);
        let is_outdated = wrong_actual.is_some();
        push_missing_dep(
            &mut missing_map,
            &mut missing_order,
            MissingDepEntry {
                slug,
                requester: Some(req_name.to_string()),
                expected,
                actual: wrong_actual,
                reason: None,
                is_outdated,
            },
        );
    }

    // 2b-ii. Fabric Loader's own SAT-solver suggestion block ("A potential solution has been determined:")
    if lower.contains("a potential solution") {
        for caps in re_fabric_solution_install().captures_iter(text) {
            let dep_raw = caps[1].trim();
            let expected = caps.get(2).map(|m| m.as_str().trim().to_string());
            let dep_lower = dep_raw.to_ascii_lowercase();
            if matches!(dep_lower.as_str(), "fabricloader" | "fabric-loader" | "quilt_loader" | "forge" | "neoforge") {
                needs_newer_loader = true;
                loader_need_note.get_or_insert_with(|| {
                    format!(
                        "Для запуска нужен {dep_raw} {}.",
                        expected.as_deref().unwrap_or("более свежей версии")
                    )
                });
                continue;
            }
            if dep_lower == "minecraft" || dep_lower == "java" || is_ignored_mod_id(&dep_lower) {
                continue;
            }
            let slug = normalize_mod_slug(dep_raw);
            push_missing_dep(
                &mut missing_map,
                &mut missing_order,
                MissingDepEntry {
                    slug,
                    requester: None,
                    expected,
                    actual: None,
                    reason: Some("Fabric подсказал доустановить этот мод для решения конфликта.".into()),
                    is_outdated: false,
                },
            );
        }
    }

    // 2b-iii. Forge / NeoForge language provider errors (most famously kotlinforforge!)
    for caps in re_forge_language_provider().captures_iter(text) {
        let provider = caps[1].trim().to_ascii_lowercase();
        let ver = caps[2].trim();
        if provider.contains("kotlin") {
            push_missing_dep(
                &mut missing_map,
                &mut missing_order,
                MissingDepEntry {
                    slug: "kotlin-for-forge".to_string(),
                    requester: None,
                    expected: Some(ver.to_string()),
                    actual: None,
                    reason: Some(format!("Один из модов написан на Kotlin и требует Kotlin for Forge {ver} или выше.")),
                    is_outdated: false,
                },
            );
        } else if matches!(provider.as_str(), "javafml" | "lowcodefml" | "gml") {
            needs_newer_loader = true;
            loader_need_note.get_or_insert_with(|| {
                format!("Моду нужен загрузчик {provider} версии {ver} или выше — обновите Forge/NeoForge.")
            });
        }
    }

    // 2c. Older Fabric format
    for caps in re_fabric_old_required().captures_iter(text) {
        let req_raw = caps[1].trim();
        let dep_raw = caps[2].trim();
        let slug = normalize_mod_slug(dep_raw);
        push_missing_dep(
            &mut missing_map,
            &mut missing_order,
            MissingDepEntry {
                slug,
                requester: Some(req_raw.to_string()),
                expected: None,
                actual: None,
                reason: None,
                is_outdated: false,
            },
        );
    }

    // 2d. Quilt missing dependency format
    for caps in re_quilt_missing().captures_iter(text) {
        let dep_raw = caps[1].trim();
        let req_raw = caps[2].trim();
        let slug = normalize_mod_slug(dep_raw);
        push_missing_dep(
            &mut missing_map,
            &mut missing_order,
            MissingDepEntry {
                slug,
                requester: Some(req_raw.to_string()),
                expected: None,
                actual: None,
                reason: None,
                is_outdated: false,
            },
        );
    }

    // 2e. Legacy Forge 1.7.10 & 1.12.2 MissingModsException
    for caps in re_legacy_missing_mods_exc().captures_iter(text) {
        let req_raw = caps[1].trim();
        let list_raw = &caps[2];
        for part in list_raw.split(',') {
            let trimmed = part.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('[')
                || !trimmed.as_bytes()[0].is_ascii_alphabetic()
                || (trimmed.ends_with(')') && !trimmed.contains('@'))
            {
                continue;
            }
            let slug = normalize_mod_slug(trimmed);
            push_missing_dep(
                &mut missing_map,
                &mut missing_order,
                MissingDepEntry {
                    slug,
                    requester: Some(req_raw.to_string()),
                    expected: None,
                    actual: None,
                    reason: None,
                    is_outdated: false,
                },
            );
        }
    }

    // 2e-ii. Legacy Forge 1.7.10 "Missing Mods:\n\tCoFHCore : [3.1.4,)"
    if let Some(idx) = lower.find("missing mods:") {
        let block: String = text[idx..]
            .lines()
            .take(25)
            .collect::<Vec<_>>()
            .join("\n");
        for caps in re_legacy_missing_mods_colon().captures_iter(&block) {
            let dep_raw = caps[1].trim();
            let range = caps[2].trim();
            if is_ignored_mod_id(dep_raw) {
                continue;
            }
            let slug = normalize_mod_slug(dep_raw);
            push_missing_dep(
                &mut missing_map,
                &mut missing_order,
                MissingDepEntry {
                    slug,
                    requester: None,
                    expected: if range.eq_ignore_ascii_case("any") {
                        None
                    } else {
                        Some(range.to_string())
                    },
                    actual: None,
                    reason: Some(format!("Forge сообщил об отсутствии «{}».", friendly_mod_title(&normalize_mod_slug(dep_raw)))),
                    is_outdated: false,
                },
            );
        }
    }

    // 2f. Legacy Forge "The mod foo requires mods [bar, baz] to be available"
    for caps in re_legacy_requires_mod().captures_iter(text) {
        let req_raw = caps[1].trim();
        let list_raw = &caps[2];
        for part in list_raw.split(',') {
            let slug = normalize_mod_slug(part);
            push_missing_dep(
                &mut missing_map,
                &mut missing_order,
                MissingDepEntry {
                    slug,
                    requester: Some(req_raw.to_string()),
                    expected: None,
                    actual: None,
                    reason: None,
                    is_outdated: false,
                },
            );
        }
    }

    // 2g. Forge / NeoForge prose "Mod X requires Y 1.2 or above"
    for caps in re_forge_prose_requires().captures_iter(text) {
        let req_raw = caps[1].trim();
        let dep_raw = caps[2].trim();
        let expected = caps.get(3).map(|m| m.as_str().trim().to_string());
        let currently = caps.get(4).map(|m| m.as_str().trim().to_string());
        let dep_lower = dep_raw.to_ascii_lowercase();
        if is_ignored_mod_id(&dep_lower) {
            if matches!(dep_lower.as_str(), "forge" | "neoforge" | "fabricloader" | "quilt_loader") {
                needs_newer_loader = true;
                loader_need_note = Some(format!(
                    "Мод «{req_raw}» требует {dep_raw} {}.",
                    expected.as_deref().unwrap_or("более свежей версии")
                ));
            } else if dep_lower == "minecraft" {
                needs_other_mc = Some(format!(
                    "Мод «{req_raw}» требует Minecraft {}.",
                    expected.as_deref().unwrap_or("другой версии")
                ));
            }
            continue;
        }
        let is_outdated = currently
            .as_deref()
            .map(|c| !c.eq_ignore_ascii_case("not installed"))
            .unwrap_or(false);
        let slug = normalize_mod_slug(dep_raw);
        push_missing_dep(
            &mut missing_map,
            &mut missing_order,
            MissingDepEntry {
                slug,
                requester: Some(req_raw.to_string()),
                expected,
                actual: if is_outdated { currently } else { None },
                reason: None,
                is_outdated,
            },
        );
    }

    // 2h. Known class dependencies (NoClassDefFoundError / ClassNotFoundException across 60+ libraries)
    // Only match class paths when it looks like a missing class/link error so ordinary stack traces don't false-positive.
    let has_class_error = lower.contains("noclassdeffounderror")
        || lower.contains("classnotfoundexception")
        || lower.contains("could not find or load main class")
        || lower.contains("nosuchmethoderror")
        || lower.contains("unable to locate class");
    if has_class_error {
        for (pattern, slug, scope) in known_class_deps() {
            if scope_matches_loader(scope, &loader_norm) && lower.contains(pattern) {
                let mut picked_slug = *slug;
                // Loader-smart swap if a cross-loader class leaks into error text
                if loader_norm == "forge" || loader_norm == "neoforge" {
                    if picked_slug == "fabric-language-kotlin" {
                        picked_slug = "kotlin-for-forge";
                    } else if picked_slug == "sodium" {
                        picked_slug = "embeddium";
                    }
                }
                push_missing_dep(
                    &mut missing_map,
                    &mut missing_order,
                    MissingDepEntry {
                        slug: picked_slug.to_string(),
                        requester: None,
                        expected: None,
                        actual: None,
                        reason: Some(format!("В логе не найден класс из «{}».", friendly_mod_title(picked_slug))),
                        is_outdated: false,
                    },
                );
            }
        }
    }

    // Emit missing / outdated mod issues (capped cleanly)
    let found_missing_mod = !missing_order.is_empty();
    for key in missing_order.into_iter().take(MAX_MISSING_MOD_ISSUES) {
        let Some(entry) = missing_map.remove(&key) else {
            continue;
        };
        let title_name = friendly_mod_title(&entry.slug);
        let title = if entry.is_outdated {
            format!("Нужна другая версия «{title_name}»")
        } else {
            format!("Не хватает мода «{title_name}»")
        };
        let mut summary = if let Some(req) = &entry.requester {
            if entry.is_outdated {
                format!("Мод «{req}» требует «{title_name}» версии {}, а установлена {}.", entry.expected.as_deref().unwrap_or("новее"), entry.actual.as_deref().unwrap_or("другая"))
            } else {
                format!("Мод «{req}» не запускается без «{title_name}».")
            }
        } else if let Some(reason) = &entry.reason {
            reason.clone()
        } else {
            format!("В сборке не хватает обязательной библиотеки «{title_name}».")
        };
        if !entry.is_outdated {
            if let Some(exp) = &entry.expected {
                summary.push_str(&format!(" Требуемая версия: {exp}."));
            }
        }
        let detail = if entry.is_outdated {
            "Нажмите кнопку ниже — Helios скачает актуальную совместимую версию из SolsticeMods и заменит старый файл.".into()
        } else {
            format!("Нажмите кнопку ниже — Helios сам найдёт и поставит «{title_name}» вместе со всеми зависимостями.")
        };
        let fix_label = if entry.is_outdated {
            format!("Обновить «{title_name}»")
        } else {
            format!("Поставить «{title_name}»")
        };
        push_issue(CrashIssue {
            id: format!("missing-mod-{}", entry.slug),
            severity: "critical".into(),
            title,
            summary,
            detail,
            fix_kind: Some("install_mod".into()),
            fix_label: Some(fix_label),
            fix_payload: Some(entry.slug),
        });
    }

    // 3. Loader version mismatch (Fabric Loader / Forge / NeoForge too old)
    if needs_newer_loader {
        push_issue(CrashIssue {
            id: "loader-mismatch".into(),
            severity: "critical".into(),
            title: format!("Нужна другая версия {}", loader_label(&loader_norm)),
            summary: loader_need_note.unwrap_or_else(|| "Один из модов требует более свежую версию загрузчика.".into()),
            detail: "Создайте новый инстанс с актуальной версией загрузчика (или обновите моды до совместимой версии).".into(),
            fix_kind: Some("open_mods".into()),
            fix_label: Some("Открыть установленные моды".into()),
            fix_payload: None,
        });
    }

    // 4. Wrong Minecraft version mod
    if let Some(ref note) = needs_other_mc {
        push_issue(CrashIssue {
            id: "mc-version-mismatch".into(),
            severity: "critical".into(),
            title: "Мод от другой версии Minecraft".into(),
            summary: note.clone(),
            detail: "Откройте установленные моды, обновите всё под текущую версию или удалите неподходящий мод.".into(),
            fix_kind: Some("open_mods".into()),
            fix_label: Some("Открыть установленные моды".into()),
            fix_payload: None,
        });
    }

    // 5. Explicit mod incompatibilities (Fabric / Quilt)
    let mut found_incompat = false;
    for caps in re_fabric_incompat_line().captures_iter(text).take(5) {
        let mod_a = caps[1].trim();
        let mod_b_name = caps.get(3).or_else(|| caps.get(5)).map(|m| m.as_str().trim()).unwrap_or("");
        let mod_b_id = caps.get(4).or_else(|| caps.get(5)).map(|m| m.as_str().trim()).unwrap_or(mod_b_name);
        if is_ignored_mod_id(mod_b_id) {
            continue;
        }
        found_incompat = true;
        let jar_match = find_matching_jar(installed_jars, mod_b_id);
        let (fix_kind, fix_label, fix_payload) = if let Some(jar) = jar_match {
            (
                Some("disable_mod".into()),
                Some(format!("Отключить «{jar}»")),
                Some(jar),
            )
        } else {
            (
                Some("open_mods".into()),
                Some("Открыть установленные моды".into()),
                None,
            )
        };
        push_issue(CrashIssue {
            id: format!("incompat-{}-{}", mod_a.to_ascii_lowercase(), mod_b_id.to_ascii_lowercase()),
            severity: "critical".into(),
            title: format!("Конфликт: «{mod_a}» и «{mod_b_name}»"),
            summary: format!("Эти два мода несовместимы друг с другом — вместе они не запустятся."),
            detail: "Отключите один из конфликтующих модов (файл перенесётся в безопасную папку .helios/disabled_mods).".into(),
            fix_kind,
            fix_label,
            fix_payload,
        });
    }

    // 6. Duplicate mods (exact files from Forge / Fabric log)
    let mut found_dup_detail = false;
    for caps in re_forge_duplicate_block().captures_iter(text).take(5) {
        let mod_id = caps[1].trim();
        let files_raw = caps[2].trim();
        let jars: Vec<String> = re_jar_filename()
            .captures_iter(files_raw)
            .map(|c| c[1].trim().to_string())
            .collect();
        found_dup_detail = true;
        let disable_target = jars
            .iter()
            .skip(1)
            .find(|j| installed_jars.iter().any(|x| x.eq_ignore_ascii_case(j)))
            .cloned();
        let (fix_kind, fix_label, fix_payload) = if let Some(target) = disable_target {
            (
                Some("disable_mod".into()),
                Some(format!("Отключить дубликат «{target}»")),
                Some(target),
            )
        } else {
            (
                Some("open_mods".into()),
                Some("Открыть установленные моды".into()),
                None,
            )
        };
        push_issue(CrashIssue {
            id: format!("duplicate-mod-{}", mod_id.to_ascii_lowercase()),
            severity: "critical".into(),
            title: format!("Дубликат мода «{mod_id}»"),
            summary: if jars.is_empty() {
                format!("В папке mods найдено несколько копий мода «{mod_id}».")
            } else {
                format!("Найдены копии: {}.", jars.join(", "))
            },
            detail: "Оставьте только одну (более новую) версию мода; лишний файл можно безопасно отключить.".into(),
            fix_kind,
            fix_label,
            fix_payload,
        });
    }
    if !found_dup_detail
        && (lower.contains("duplicate mods found")
            || lower.contains("found duplicate mods")
            || (lower.contains("mod loading error has occurred") && lower.contains("duplicate")))
    {
        push_issue(CrashIssue {
            id: "duplicate-mods".into(),
            severity: "critical".into(),
            title: "Две копии одного и того же мода".into(),
            summary: "В папке mods лежат две версии или два файла одного мода — игра не знает, какой выбрать.".into(),
            detail: "Откройте вкладку установленных модов или папку сборки и уберите старый дубликат.".into(),
            fix_kind: Some("open_mods".into()),
            fix_label: Some("Открыть установленные моды".into()),
            fix_payload: None,
        });
    }

    // 7. Corrupted / unreadable mod JAR
    for caps in re_corrupt_jar().captures_iter(text).take(4) {
        let jar = caps[1].trim().to_string();
        let exists = installed_jars.iter().any(|x| x.eq_ignore_ascii_case(&jar));
        let (fix_kind, fix_label, fix_payload) = if exists {
            (
                Some("disable_mod".into()),
                Some(format!("Отключить битый «{jar}»")),
                Some(jar.clone()),
            )
        } else {
            (Some("open_mods".into()), Some("Проверить моды".into()), None)
        };
        push_issue(CrashIssue {
            id: format!("corrupt-jar-{}", jar.to_ascii_lowercase()),
            severity: "critical".into(),
            title: format!("Повреждённый файл мода «{jar}»"),
            summary: "Файл недокачался или архив .jar сломан — Java не смогла его прочитать.".into(),
            detail: "Отключите файл и при необходимости скачайте мод заново через SolsticeMods.".into(),
            fix_kind,
            fix_label,
            fix_payload,
        });
    }

    // 8. Java version mismatch
    if lower.contains("unsupportedclassversionerror")
        || lower.contains("compiled by a more recent version of the java runtime")
        || re_requires_java().is_match(text)
    {
        let needed = re_class_version()
            .captures(text)
            .and_then(|c| c[1].parse::<u32>().ok())
            .map(java_for_class_version)
            .or_else(|| {
                re_requires_java()
                    .captures(text)
                    .and_then(|c| c[1].parse::<u32>().ok())
                    .map(|v| match v {
                        8 => "Java 8",
                        11 => "Java 11",
                        17 => "Java 17",
                        21 => "Java 21",
                        25 => "Java 25",
                        _ => "более свежая Java",
                    })
            })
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

    // 9. Generic incompatible / Mixin conflict (only if we didn't already pinpoint specific missing/conflicting mods)
    if !found_missing_mod
        && !needs_newer_loader
        && needs_other_mc.is_none()
        && !found_incompat
        && (lower.contains("incompatible mod set")
            || lower.contains("missing or unsupported mandatory dependencies"))
    {
        push_issue(CrashIssue {
            id: "incompatible-mods".into(),
            severity: "critical".into(),
            title: "Несовместимые моды в сборке".into(),
            summary: "Часть модов не подходит под текущую версию Minecraft или не хватает обязательной библиотеки.".into(),
            detail: "Откройте «Фрагмент лога» ниже, проверьте обновления модов («Обновить всё») или уберите недавно добавленный мод.".into(),
            fix_kind: Some("open_mods".into()),
            fix_label: Some("Проверить моды".into()),
            fix_payload: None,
        });
    } else if !found_missing_mod
        && (lower.contains("mixinapplyerror")
            || lower.contains("mixin transformation")
            || lower.contains("spongepowered.asm.mixin.transformer.throwables"))
    {
        let culprit = re_mixin_culprit()
            .captures(text)
            .and_then(|c| c.get(1).or_else(|| c.get(2)).map(|m| m.as_str().to_string()))
            .filter(|s| !is_ignored_mod_id(s));
        let summary = if let Some(ref c) = culprit {
            format!("Похоже, конфликт Mixin связан с модом «{c}» — два мода меняют одну и ту же часть игры по-разному.")
        } else {
            "Два мода попытались изменить одну и ту же часть игры по-разному и помешали друг другу.".into()
        };
        push_issue(CrashIssue {
            id: "mixin-conflict".into(),
            severity: "warning".into(),
            title: "Конфликт модов при запуске (Mixin)".into(),
            summary,
            detail: "Часто помогает обновить все моды до последних версий или временно отключить недавно добавленный мод.".into(),
            fix_kind: Some("open_mods".into()),
            fix_label: Some("Открыть моды".into()),
            fix_payload: None,
        });
    }

    // 10. GPU / OpenGL / Drivers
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
            detail: "Обновите драйвер видеокарты, временно выключите шейдеры или перезагрузите ПК.".into(),
            fix_kind: Some("open_folder".into()),
            fix_label: Some("Открыть папку сборки".into()),
            fix_payload: None,
        });
    }

    // 11. World / Chunk / NBT corruption
    if lower.contains("exception in server tick loop")
        || lower.contains("failed to load level")
        || (lower.contains("corrupted") && lower.contains("chunk"))
        || lower.contains("reportedexception: loading entity nbt")
    {
        push_issue(CrashIssue {
            id: "world-error".into(),
            severity: "warning".into(),
            title: "Ошибка при загрузке мира".into(),
            summary: "Игра споткнулась о повреждённый чанк, сущность или данные сохранения.".into(),
            detail: "Откройте «Миры и копии» и попробуйте восстановиться из последней точки сохранения.".into(),
            fix_kind: Some("open_worlds".into()),
            fix_label: Some("Открыть миры и копии".into()),
            fix_payload: None,
        });
    }

    // 11b. Java module resolution conflict (e.g. Forge 1.17+ / NeoForge base jar missing from -DignoreList or duplicate modules)
    if lower.contains("resolutionexception") && lower.contains("export package") {
        let caps = re_module_resolution().captures(text);
        let mod_a = caps.as_ref().map(|c| c[1].trim()).unwrap_or("");
        let mod_b = caps.as_ref().map(|c| c[2].trim()).unwrap_or("");
        let pkg = caps.as_ref().map(|c| c[3].trim()).unwrap_or("");
        let is_base_jar_collision = (mod_a.starts_with('_') && mod_b.eq_ignore_ascii_case("minecraft"))
            || (mod_b.starts_with('_') && mod_a.eq_ignore_ascii_case("minecraft"));
        if is_base_jar_collision {
            push_issue(CrashIssue {
                id: "forge-ignorelist-collision".into(),
                severity: "critical".into(),
                title: "Конфликт модулей Forge с client.jar".into(),
                summary: format!("Моды тут ни при чём: Java увидела базовый jar игры ({mod_a}) и модуль minecraft одновременно (пакет {pkg})."),
                detail: "В Helios это исправлено (базовый jar добавляется в -DignoreList). Обновите лаунчер до последней версии.".into(),
                fix_kind: Some("open_folder".into()),
                fix_label: Some("Открыть папку сборки".into()),
                fix_payload: None,
            });
        } else {
            push_issue(CrashIssue {
                id: "module-resolution-conflict".into(),
                severity: "critical".into(),
                title: "Конфликт модулей Java в сборке".into(),
                summary: if !mod_a.is_empty() && !mod_b.is_empty() {
                    format!("Два модуля ({mod_a} и {mod_b}) одновременно содержат пакет {pkg}.")
                } else {
                    "Два файла в сборке содержат один и тот же Java-пакет.".into()
                },
                detail: "Обычно это дубликат или несовместимый мод/библиотека — откройте установленные моды и уберите лишнюю копию.".into(),
                fix_kind: Some("open_mods".into()),
                fix_label: Some("Открыть установленные моды".into()),
                fix_payload: None,
            });
        }
    }

    // 12. Missing main class / broken classpath (only when no specific mod dependency was found)
    if !found_missing_mod
        && (lower.contains("could not find or load main class")
            || lower.contains("classnotfoundexception")
            || lower.contains("noclassdeffounderror"))
    {
        push_issue(CrashIssue {
            id: "missing-class".into(),
            severity: "critical".into(),
            title: "Не найдена библиотека или главный класс запуска".into(),
            summary: "Java не смогла найти нужный класс игры или загрузчика — обычно это повреждённая библиотека или недостающая зависимость.".into(),
            detail: "Посмотрите фрагмент лога ниже — часто там видно имя недостающей библиотеки — либо обновите Helios.".into(),
            fix_kind: Some("open_folder".into()),
            fix_label: Some("Открыть папку сборки".into()),
            fix_payload: None,
        });
    }

    // 13. Native JVM crash
    drop(push_issue);
    if lower.contains("hs_err_pid")
        || (lower.contains("exception_access_violation") && issues.is_empty())
    {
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

    // Prioritize immediately auto-fixable issues first!
    issues.sort_by_key(|i| match i.fix_kind.as_deref() {
        Some("install_mod") => 0,
        Some("disable_mod") => 1,
        Some("bump_ram") => 2,
        Some("open_settings") => 3,
        Some("open_mods") => 4,
        Some("open_worlds") => 5,
        _ => 6,
    });

    if issues.is_empty() {
        issues.push(CrashIssue {
            id: "unknown".into(),
            severity: "info".into(),
            title: "Неизвестная причина завершения".into(),
            summary: "Автоматически точную причину определить не удалось, но ниже показан самый важный фрагмент лога.".into(),
            detail: "Обычно проблема видна в строках со словами Exception или Caused by. Можно открыть папку сборки и посмотреть полный отчёт.".into(),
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

pub fn analyze_text(text: &str, source_name: &str, source_kind: &str) -> CrashAnalysis {
    analyze_text_for_instance(text, source_name, source_kind, "", &[])
}

/// Fast local scan of `mods/*.jar` to catch broken JAR archives and wrong-loader mods
/// (e.g. a Fabric mod accidentally dropped into a Forge/NeoForge instance or vice versa).
fn scan_mods_folder_issues(mods_dir: &Path, loader: &str) -> (Vec<String>, Vec<CrashIssue>) {
    let mut jars = Vec::new();
    let mut extra_issues = Vec::new();
    let loader_norm = loader.trim().to_ascii_lowercase();
    let Ok(entries) = std::fs::read_dir(mods_dir) else {
        return (jars, extra_issues);
    };

    let mut seen_fabric_ids: HashMap<String, String> = HashMap::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.to_ascii_lowercase().ends_with(".jar") {
            continue;
        }
        let Ok(safe_name) = sanitize_filename(&name) else {
            continue;
        };
        jars.push(safe_name.clone());

        if extra_issues.len() >= 8 {
            continue;
        }
        let Ok(file) = std::fs::File::open(&path) else {
            continue;
        };
        let Ok(mut zip) = ZipArchive::new(file) else {
            extra_issues.push(CrashIssue {
                id: format!("corrupt-jar-{}", safe_name.to_ascii_lowercase()),
                severity: "critical".into(),
                title: format!("Повреждённый файл «{safe_name}»"),
                summary: "Файл в папке mods не открывается как ZIP/JAR — похоже, он недокачался.".into(),
                detail: "Отключите его (файл переместится в .helios/disabled_mods) и скачайте мод заново.".into(),
                fix_kind: Some("disable_mod".into()),
                fix_label: Some(format!("Отключить «{safe_name}»")),
                fix_payload: Some(safe_name),
            });
            continue;
        };

        let has_fabric = zip.index_for_name("fabric.mod.json").is_some();
        let has_quilt = zip.index_for_name("quilt.mod.json").is_some();
        let has_forge_toml = zip.index_for_name("META-INF/mods.toml").is_some();
        let has_neoforge_toml = zip.index_for_name("META-INF/neoforge.mods.toml").is_some();
        let has_legacy_forge = zip.index_for_name("mcmod.info").is_some();

        // Catch obvious cross-loader mismatch only when JAR clearly targets the OTHER ecosystem
        let is_wrong_loader = match loader_norm.as_str() {
            "forge" => (has_fabric || has_quilt) && !(has_forge_toml || has_legacy_forge),
            "neoforge" => (has_fabric || has_quilt) && !(has_neoforge_toml || has_forge_toml),
            "fabric" | "quilt" => {
                (has_forge_toml || has_neoforge_toml || has_legacy_forge) && !(has_fabric || has_quilt)
            }
            _ => false,
        };
        if is_wrong_loader {
            let expected = loader_label(&loader_norm);
            let actual = if has_fabric || has_quilt {
                "Fabric/Quilt"
            } else {
                "Forge/NeoForge"
            };
            extra_issues.push(CrashIssue {
                id: format!("wrong-loader-{}", safe_name.to_ascii_lowercase()),
                severity: "critical".into(),
                title: format!("Мод не для {expected}: «{safe_name}»"),
                summary: format!("Этот файл сделан под {actual}, а сборка работает на {expected}."),
                detail: "Отключите неподходящий файл (переместится в .helios/disabled_mods) и поставьте версию под свой загрузчик.".into(),
                fix_kind: Some("disable_mod".into()),
                fix_label: Some(format!("Отключить «{safe_name}»")),
                fix_payload: Some(safe_name.clone()),
            });
            continue;
        }

        // Duplicate detection for Fabric/Quilt mods via fabric.mod.json id
        if matches!(loader_norm.as_str(), "fabric" | "quilt") && has_fabric {
            if let Ok(entry_json) = zip.by_name("fabric.mod.json") {
                let mut raw = String::new();
                if entry_json.take(64 * 1024).read_to_string(&mut raw).is_ok() {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                        if let Some(mod_id) = val.get("id").and_then(|v| v.as_str()) {
                            let id_key = mod_id.trim().to_ascii_lowercase();
                            if !id_key.is_empty() {
                                if let Some(first_file) = seen_fabric_ids.get(&id_key) {
                                    extra_issues.push(CrashIssue {
                                        id: format!("duplicate-mod-{id_key}"),
                                        severity: "critical".into(),
                                        title: format!("Дубликат мода «{mod_id}»"),
                                        summary: format!("В папке mods лежат две копии: {first_file} и {safe_name}."),
                                        detail: "Отключите лишнюю копию, чтобы Fabric/Quilt смог запуститься.".into(),
                                        fix_kind: Some("disable_mod".into()),
                                        fix_label: Some(format!("Отключить «{safe_name}»")),
                                        fix_payload: Some(safe_name.clone()),
                                    });
                                } else {
                                    seen_fabric_ids.insert(id_key, safe_name.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    (jars, extra_issues)
}

pub fn analyze_instance_crash(paths: &Paths, instance_id: &str, loader: &str) -> CrashAnalysis {
    let instance_dir = paths.instance_dir(instance_id);
    let crash_dir = instance_dir.join("crash-reports");
    let logs_dir = instance_dir.join("logs");
    let mods_dir = instance_dir.join("mods");

    let (installed_jars, disk_issues) = scan_mods_folder_issues(&mods_dir, loader);

    let latest_crash = newest_file(&crash_dir, "txt", Some("crash-"));
    let latest_helios = newest_file(&logs_dir, "log", Some("helios-"));
    let latest_std_path = logs_dir.join("latest.log");
    let latest_std = if latest_std_path.is_file() {
        latest_std_path
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .map(|t| (t, latest_std_path))
    } else {
        newest_file(&logs_dir, "log", None)
    };

    // Merge crash-report, helios launch log, and latest.log if fresh (within 180s)
    // so we never miss Forge/Fabric errors split across stdout vs log4j files.
    let mut combined_text = String::new();
    let mut source_parts: Vec<String> = Vec::new();
    let mut source_kind = "log";

    let mut newest_ts: Option<SystemTime> = None;
    for candidate in [&latest_crash, &latest_helios, &latest_std] {
        if let Some((t, _)) = candidate {
            newest_ts = Some(newest_ts.map_or(*t, |cur| cur.max(*t)));
        }
    }

    let within_window = |t: SystemTime| -> bool {
        let Some(ref_t) = newest_ts else { return true };
        ref_t
            .duration_since(t)
            .map(|d| d <= Duration::from_secs(180))
            .unwrap_or(true)
    };

    if let Some((ct, cp)) = latest_crash {
        if within_window(ct) {
            if let Some(txt) = read_tail_lossy(&cp, 2 * 1024 * 1024) {
                source_kind = "crash-report";
                if let Some(n) = cp.file_name().and_then(|n| n.to_str()) {
                    source_parts.push(n.to_string());
                }
                combined_text.push_str(&txt);
                combined_text.push('\n');
            }
        }
    }
    let mut seen_log_paths: HashSet<PathBuf> = HashSet::new();
    for log_opt in [latest_helios, latest_std] {
        if let Some((lt, lp)) = log_opt {
            if within_window(lt) && seen_log_paths.insert(lp.clone()) {
                if let Some(txt) = read_tail_lossy(&lp, 2 * 1024 * 1024) {
                    if let Some(n) = lp.file_name().and_then(|n| n.to_str()) {
                        source_parts.push(n.to_string());
                    }
                    combined_text.push_str(&txt);
                    combined_text.push('\n');
                }
            }
        }
    }
    // Forge/NeoForge often logs full dependency details only in logs/debug.log
    let debug_log = logs_dir.join("debug.log");
    if debug_log.is_file() {
        if let Ok(meta) = debug_log.metadata() {
            if let Ok(mt) = meta.modified() {
                if within_window(mt) {
                    if let Some(txt) = read_tail_lossy(&debug_log, 1024 * 1024) {
                        combined_text.push_str(&txt);
                    }
                }
            }
        }
    }

    if combined_text.trim().is_empty() && disk_issues.is_empty() {
        return CrashAnalysis {
            found: false,
            source_name: String::new(),
            source_kind: String::new(),
            analyzed_at: Utc::now().to_rfc3339(),
            issues: Vec::new(),
            excerpt: String::new(),
        };
    }

    let source_name = if source_parts.is_empty() {
        "mods/".to_string()
    } else {
        source_parts.join(" + ")
    };

    let mut analysis = analyze_text_for_instance(
        &combined_text,
        &source_name,
        source_kind,
        loader,
        &installed_jars,
    );

    // Prepend disk-detected broken/wrong-loader/duplicate mod issues (removing generic unknown fallback if present)
    if !disk_issues.is_empty() {
        analysis.issues.retain(|i| i.id != "unknown");
        let existing_ids: HashSet<String> = analysis.issues.iter().map(|i| i.id.clone()).collect();
        let mut merged = Vec::new();
        for di in disk_issues {
            if !existing_ids.contains(&di.id) {
                merged.push(di);
            }
        }
        merged.append(&mut analysis.issues);
        analysis.issues = merged;
        analysis.issues.sort_by_key(|i| match i.fix_kind.as_deref() {
            Some("install_mod") => 0,
            Some("disable_mod") => 1,
            Some("bump_ram") => 2,
            Some("open_settings") => 3,
            Some("open_mods") => 4,
            Some("open_worlds") => 5,
            _ => 6,
        });
    }

    analysis
}

#[cfg(test)]
mod tests {
    use super::{analyze_text, analyze_text_for_instance, normalize_mod_slug};

    #[test]
    fn diagnoses_oom_and_offers_ram_bump() {
        let log = "Error: java.lang.OutOfMemoryError: Java heap space\n\tat net.minecraft.client.Main.main";
        let res = analyze_text(log, "latest.log", "log");
        assert!(res.found);
        assert!(res
            .issues
            .iter()
            .any(|i| i.id == "oom" && i.fix_kind.as_deref() == Some("bump_ram")));
    }

    #[test]
    fn diagnoses_multiple_forge_mandatory_dependencies_missing_and_outdated() {
        let log = r#"
Missing or unsupported mandatory dependencies:
	Mod ID: 'curios', Requested by: 'irons_spellbooks', Expected range: '[1.20.1-5.2.0,)', Actual version: '[MISSING]'
	Mod ID: 'geckolib', Requested by: 'irons_spellbooks', Expected range: '[4.2,)', Actual version: '[MISSING]'
	Mod ID: 'cloth_config', Requested by: 'bettercombat', Expected range: '[11.0,)', Actual version: '10.1.0'
	Mod ID: 'forge', Requested by: 'create', Expected range: '[47.2.0,)', Actual version: '47.1.0'
"#;
        let res = analyze_text_for_instance(log, "latest.log", "log", "forge", &[]);
        let slugs: Vec<&str> = res
            .issues
            .iter()
            .filter(|i| i.fix_kind.as_deref() == Some("install_mod"))
            .filter_map(|i| i.fix_payload.as_deref())
            .collect();
        assert!(slugs.contains(&"curios"));
        assert!(slugs.contains(&"geckolib"));
        assert!(slugs.contains(&"cloth-config"));
        let cc = res
            .issues
            .iter()
            .find(|i| i.id == "missing-mod-cloth-config")
            .unwrap();
        assert!(cc.title.contains("другая версия"));
        assert!(res.issues.iter().any(|i| i.id == "loader-mismatch"));
        assert!(!res.issues.iter().any(|i| i.id == "incompatible-mods"));
    }

    #[test]
    fn diagnoses_multiple_fabric_missing_and_incompatible_mods() {
        let log = r#"
Incompatible mod set!
net.fabricmc.loader.impl.FormattedException: Mod resolution encountered an incompatible mod set!
A potential solution has been determined:
	 - Install fabric-api, any version.
Unmet dependency listing:
	 - Mod 'Sodium' (sodium) 0.5.8 requires version 0.14.0 or later of fabric-api, which is missing!
	 - Mod 'BetterCombat' (bettercombat) 1.8.0 requires any version of player-animator, which is missing!
	 - Mod 'ModernUI' (modernui) 1.0 requires version 0.16.0 or later of fabricloader, which is missing!
	 - Mod 'Indium' (indium) 1.0.21 is incompatible with version 0.5.8 or later of 'Sodium' (sodium), which is present!
"#;
        let jars = vec!["sodium-fabric-0.5.8+mc1.20.1.jar".to_string()];
        let res = analyze_text_for_instance(log, "latest.log", "log", "fabric", &jars);
        assert!(res.issues.iter().any(|i| i.fix_payload.as_deref() == Some("fabric-api")));
        assert!(res.issues.iter().any(|i| i.fix_payload.as_deref() == Some("playeranimator")));
        assert!(res.issues.iter().any(|i| i.id == "loader-mismatch"));
        let inc = res.issues.iter().find(|i| i.id.starts_with("incompat-")).unwrap();
        assert_eq!(inc.fix_kind.as_deref(), Some("disable_mod"));
        assert_eq!(inc.fix_payload.as_deref(), Some("sodium-fabric-0.5.8+mc1.20.1.jar"));
    }

    #[test]
    fn diagnoses_legacy_forge_1_12_2_missing_mods_exception() {
        let log = "net.minecraftforge.fml.common.MissingModsException: Mod twilightforest (Twilight Forest) requires [baubles@[1.5.2,), ctm]";
        let res = analyze_text_for_instance(log, "crash.txt", "crash-report", "forge", &[]);
        assert!(res.issues.iter().any(|i| i.fix_payload.as_deref() == Some("baubles")));
        assert!(res.issues.iter().any(|i| i.fix_payload.as_deref() == Some("ctm")));
    }

    #[test]
    fn diagnoses_missing_mixinbooter_with_autofix() {
        let log = "Caused by: java.lang.NoClassDefFoundError: zone/rong/mixinbooter/IEarlyMixinLoader";
        let res = analyze_text_for_instance(log, "latest.log", "log", "forge", &[]);
        assert!(res.issues.iter().any(|i| i.id == "missing-mod-mixinbooter" && i.fix_kind.as_deref() == Some("install_mod")));
        assert!(!res.issues.iter().any(|i| i.id == "missing-class"));
    }

    #[test]
    fn diagnoses_loader_aware_kotlin_class() {
        let log = "java.lang.NoClassDefFoundError: thedarkcolour/kotlinforforge/KotlinModLoadingContext";
        let res = analyze_text_for_instance(log, "latest.log", "log", "neoforge", &[]);
        assert!(res.issues.iter().any(|i| i.fix_payload.as_deref() == Some("kotlin-for-forge")));
    }

    #[test]
    fn diagnoses_duplicate_and_corrupt_jars_with_disable_fix() {
        let log = r#"
Found duplicate mods:
	Mod ID: 'sodium' from mod files: sodium-0.5.3.jar, sodium-0.5.8.jar
java.util.zip.ZipException: zip END header not found reading mods/broken_mod-1.0.jar
"#;
        let jars = vec![
            "sodium-0.5.3.jar".to_string(),
            "sodium-0.5.8.jar".to_string(),
            "broken_mod-1.0.jar".to_string(),
        ];
        let res = analyze_text_for_instance(log, "latest.log", "log", "fabric", &jars);
        assert!(res.issues.iter().any(|i| i.id == "duplicate-mod-sodium" && i.fix_kind.as_deref() == Some("disable_mod") && i.fix_payload.as_deref() == Some("sodium-0.5.8.jar")));
        assert!(res.issues.iter().any(|i| i.id == "corrupt-jar-broken_mod-1.0.jar" && i.fix_kind.as_deref() == Some("disable_mod") && i.fix_payload.as_deref() == Some("broken_mod-1.0.jar")));
    }

    #[test]
    fn diagnoses_java_class_version_mismatch() {
        let log = "java.lang.UnsupportedClassVersionError: mod/Main has been compiled by a more recent version of the Java Runtime (class file version 65.0)";
        let res = analyze_text(log, "latest.log", "log");
        let issue = res.issues.iter().find(|i| i.id == "java-mismatch").unwrap();
        assert!(issue.summary.contains("Java 21"));
    }

    #[test]
    fn diagnoses_generic_missing_mod_and_normalizes_alias() {
        let log = "Mod create requires fly_wheel 0.6.10 or above";
        let res = analyze_text(log, "crash.txt", "crash-report");
        assert!(res.issues.iter().any(|i| i.fix_kind.as_deref() == Some("install_mod") && i.fix_payload.as_deref() == Some("flywheel")));
        assert_eq!(normalize_mod_slug("yet_another_config_lib_v3"), "yacl");
        assert_eq!(normalize_mod_slug("entity_texture_features"), "entitytexturefeatures");
    }

    #[test]
    fn diagnoses_quilt_missing_dependency_and_old_fabric_format() {
        let log = "Missing dependency 'owo' for mod 'things'\nCould not find required mod: sodium requires {fabric-api @ [*]}";
        let res = analyze_text_for_instance(log, "latest.log", "log", "quilt", &[]);
        assert!(res.issues.iter().any(|i| i.fix_payload.as_deref() == Some("owo-lib")));
        assert!(res.issues.iter().any(|i| i.fix_payload.as_deref() == Some("fabric-api")));
    }

    #[test]
    fn maps_fabric_api_submodules_and_solution_install_lines() {
        let log = r#"
Incompatible mod set!
A potential solution has been determined:
	 - Install cloth-config, version 11.0.0 or later.
	 - Install fabricloader, version 0.16.0 or later.
Unmet dependency listing:
	 - Mod 'CoolMod' (coolmod) 1.0 requires version 0.90.0 or later of mod 'Fabric Networking API' (fabric-networking-api-v1), which is missing!
"#;
        let res = analyze_text_for_instance(log, "latest.log", "log", "fabric", &[]);
        assert!(res.issues.iter().any(|i| i.fix_payload.as_deref() == Some("fabric-api")));
        assert!(res.issues.iter().any(|i| i.fix_payload.as_deref() == Some("cloth-config")));
        assert!(res.issues.iter().any(|i| i.id == "loader-mismatch"));
    }

    #[test]
    fn diagnoses_forge_kotlin_language_provider_and_1_7_10_missing_mods() {
        let neoforge_log = "Mod File irons.jar needs language provider kotlinforforge:4 or above to load";
        let r1 = analyze_text_for_instance(neoforge_log, "latest.log", "log", "neoforge", &[]);
        assert!(r1.issues.iter().any(|i| i.fix_payload.as_deref() == Some("kotlin-for-forge")));

        let old_log = "cpw.mods.fml.common.MissingModsException: Missing Mods:\n\tCoFHCore : [3.1.4,)\n\tBaubles : any\n";
        let r2 = analyze_text_for_instance(old_log, "crash.txt", "crash-report", "forge", &[]);
        assert!(r2.issues.iter().any(|i| i.fix_payload.as_deref() == Some("cofh-core")));
        assert!(r2.issues.iter().any(|i| i.fix_payload.as_deref() == Some("baubles")));
    }

    #[test]
    fn scans_mods_folder_for_corrupt_wrong_loader_and_duplicate_jars() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("helios-crash-scan-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        // 1. Corrupt non-zip jar
        std::fs::write(dir.join("broken.jar"), b"not a zip").unwrap();

        // 2. Fabric mod inside a forge instance
        {
            let f = std::fs::File::create(dir.join("wrong-loader.jar")).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("fabric.mod.json", opts).unwrap();
            z.write_all(br#"{"id":"somemod","version":"1.0"}"#).unwrap();
            z.finish().unwrap();
        }

        // Check Forge scan catches broken + wrong-loader
        let (jars_f, issues_f) = super::scan_mods_folder_issues(&dir, "forge");
        assert_eq!(jars_f.len(), 2);
        assert!(issues_f.iter().any(|i| i.id == "corrupt-jar-broken.jar" && i.fix_kind.as_deref() == Some("disable_mod")));
        assert!(issues_f.iter().any(|i| i.id == "wrong-loader-wrong-loader.jar" && i.fix_kind.as_deref() == Some("disable_mod")));

        // 3. Duplicate Fabric mod
        {
            let f = std::fs::File::create(dir.join("wrong-loader-copy.jar")).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("fabric.mod.json", opts).unwrap();
            z.write_all(br#"{"id":"somemod","version":"2.0"}"#).unwrap();
            z.finish().unwrap();
        }
        let (_, issues_fab) = super::scan_mods_folder_issues(&dir, "fabric");
        assert!(issues_fab.iter().any(|i| i.id == "duplicate-mod-somemod" && i.fix_kind.as_deref() == Some("disable_mod")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn diagnoses_forge_client_jar_module_resolution_exception() {
        let log = "Exception in thread \"main\" java.lang.module.ResolutionException: Modules _1._20._1 and minecraft export package net.minecraft.server to module transition";
        let res = analyze_text_for_instance(log, "latest.log", "log", "forge", &[]);
        let issue = res.issues.iter().find(|i| i.id == "forge-ignorelist-collision").unwrap();
        assert!(issue.summary.contains("net.minecraft.server"));
        assert!(!res.issues.iter().any(|i| i.id == "unknown"));
    }
}
