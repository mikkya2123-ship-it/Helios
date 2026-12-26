use crate::core::error::{AppError, AppResult};
use crate::core::paths::{atomic_write_bytes, Paths};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PopularServer {
    pub name: String,
    pub address: String,
    pub mode: String,
    pub category: String,
    pub versions: String,
    pub region: String,
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServersDatEntry {
    pub name: String,
    pub ip: String,
    pub icon: Option<String>,
    pub accept_textures: Option<i8>,
    pub hidden: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServersDatSyncOutcome {
    pub added: usize,
    pub total: usize,
    pub path: String,
}

/// Curated list of public `online-mode=false` servers verified alive via SLP ping on 2026-12-26.
pub fn popular_servers() -> Vec<PopularServer> {
    let raw: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
        ("HolyWorld", "mc.holyworld.ru", "Анархия / Лайт", "anarchy", "1.16.5 – 1.21+", "RU/СНГ", "Крупная анархия с регулярными вайпами"),
        ("ReallyWorld", "mc.reallyworld.ru", "Гриф / Анархия", "grief", "1.16.5 – 1.21+", "RU/СНГ", "Популярный гриф и выживание"),
        ("FunTime", "mc.funtime.su", "Анархия", "anarchy", "1.16.5 – 1.21+", "RU/СНГ", "Классическая хардкорная анархия"),
        ("SpookyTime", "mc.spookytime.net", "Анархия", "anarchy", "1.16.5 – 1.21+", "RU/СНГ", "Динамичная анархия с высоким онлайном"),
        ("MineLegacy", "mc.minelegacy.net", "Мини-игры / BedWars", "minigames", "1.8 – 1.21+", "RU/СНГ", "BedWars, SkyWars и мини-игры"),
        ("MineBlaze", "mc.mineblaze.net", "Выживание / BedWars", "minigames", "1.8 – 1.20.x", "RU/СНГ", "Крупная сеть с мини-играми и выживанием"),
        ("FunnyMC", "mc.funnymc.ru", "Выживание / BedWars", "minigames", "1.8 – 1.21+", "RU/СНГ", "Мини-игры, выживание и кланы"),
        ("DexLand", "mc.dexland.org", "Выживание / Гриф", "grief", "1.8 – 1.20.x", "RU/СНГ", "Выживание, гриф и BedWars"),
        ("Mineberry", "mc.mineberry.org", "BedWars / SkyWars", "minigames", "1.8 – 1.20.x", "EU/Global", "Популярные мини-игры и дуэли"),
        ("SkyBars", "mc.skybars.ru", "SkyBlock / Выживание", "skyblock", "1.12 – 1.21+", "RU/СНГ", "SkyBlock и спокойное выживание"),
        ("MasedWorld", "mc.masedworld.net", "Мини-игры / BedWars", "minigames", "1.8 – 1.20.x", "RU/СНГ", "Мини-игры, выживание и SkyWars"),
        ("PikaNetwork", "play.pika-network.net", "BedWars / SkyWars", "minigames", "1.8 – 1.21+", "EU/Global", "Крупный зарубежный non-premium сервер"),
        ("FrozenCraft", "mc.frozencraft.ru", "Выживание / Гриф", "survival", "1.12 – 1.21+", "RU/СНГ", "Выживание, кланы и гриф"),
        ("VimeMC", "mc.vimemc.net", "Мини-игры / BedWars", "minigames", "1.8 – 1.21+", "RU/СНГ", "BedWars, выживание и дуэли"),
        ("RaidMine", "play.raidmine.com", "Анархия / Гриф", "anarchy", "1.16 – 1.21+", "RU/СНГ", "Анархия и гриф-режимы"),
        ("JartexNetwork", "play.jartexnetwork.com", "BedWars / SkyBlock", "minigames", "1.8 – 1.21+", "EU/Global", "BedWars, SkyBlock и тюрьма"),
        ("AresMine", "mc.aresmine.ru", "Анархия / Гриф", "anarchy", "1.16.5 – 1.21+", "RU/СНГ", "Гриферское выживание и анархия"),
        ("CheatMine", "mc.cheatmine.net", "Выживание / Мини-игры", "survival", "1.8 – 1.20.x", "RU/СНГ", "Выживание и мини-игры"),
        ("HylexMC", "mc.hylexmc.net", "BedWars / Дуэли", "minigames", "1.8 – 1.21+", "EU/Global", "BedWars, SkyWars и дуэли"),
        ("ExtremeCraft", "play.extremecraft.net", "SkyBlock / Выживание", "skyblock", "1.12 – 1.21+", "EU/Global", "SkyBlock, Survival и Prison"),
        ("BlocksMC", "play.blocksmc.com", "BedWars / SkyWars", "minigames", "1.8 – 1.21+", "EU/Global", "BedWars, SkyWars и EggWars"),
        ("Gamster", "play.gamster.org", "BedWars / Practice", "pvp", "1.8 – 1.21+", "EU/Global", "BedWars, Practice PvP и дуэли"),
        ("BravoHvH", "mc.bravohvh.ru", "HvH / PvP", "pvp", "1.16.5 – 1.21+", "RU/СНГ", "PvP-арена без ограничений"),
        ("Twerion", "mc.twerion.net", "BedWars / Мини-игры", "minigames", "1.8 – 1.21+", "EU/Global", "Европейские мини-игры"),
        ("MineLand", "mc.mineland.net", "Мини-игры / Творчество", "minigames", "1.8 – 1.21+", "RU/СНГ", "Творческие режимы и мини-игры"),
        ("FakeTime", "mc.faketime.su", "Анархия", "anarchy", "1.16+", "RU/СНГ", "Анархия в стиле FunTime"),
        ("Saturn-X", "mc.saturn-x.ru", "Анархия / Гриф", "grief", "1.16.5 – 1.21+", "RU/СНГ", "Гриф и анархия"),
        ("Teslacraft", "mc.teslacraft.org", "Мини-игры / BedWars", "minigames", "1.12.2 – 1.21+", "RU/СНГ", "Классические мини-игры (PvP 1.8)"),
        ("ProstoCraft", "mc.prostocraft.ru", "Выживание", "survival", "1.16.5 – 1.21+", "RU/СНГ", "Классическое выживание"),
    ];
    raw.iter()
        .map(|(name, addr, mode, cat, ver, reg, note)| PopularServer {
            name: (*name).into(),
            address: (*addr).into(),
            mode: (*mode).into(),
            category: (*cat).into(),
            versions: (*ver).into(),
            region: (*reg).into(),
            note: (*note).into(),
        })
        .collect()
}

// --------------------- Minimal safe uncompressed NBT codec for servers.dat ---------------------

const TAG_END: u8 = 0;
const TAG_BYTE: u8 = 1;
const TAG_SHORT: u8 = 2;
const TAG_INT: u8 = 3;
const TAG_LONG: u8 = 4;
const TAG_FLOAT: u8 = 5;
const TAG_DOUBLE: u8 = 6;
const TAG_BYTE_ARRAY: u8 = 7;
const TAG_STRING: u8 = 8;
const TAG_LIST: u8 = 9;
const TAG_COMPOUND: u8 = 10;
const TAG_INT_ARRAY: u8 = 11;
const TAG_LONG_ARRAY: u8 = 12;

fn r_u8(buf: &[u8], pos: &mut usize) -> Option<u8> {
    let &b = buf.get(*pos)?;
    *pos += 1;
    Some(b)
}

fn r_u16(buf: &[u8], pos: &mut usize) -> Option<u16> {
    let end = pos.checked_add(2)?;
    let s = buf.get(*pos..end)?;
    *pos = end;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

fn r_i32(buf: &[u8], pos: &mut usize) -> Option<i32> {
    let end = pos.checked_add(4)?;
    let s = buf.get(*pos..end)?;
    *pos = end;
    Some(i32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn r_str(buf: &[u8], pos: &mut usize) -> Option<String> {
    let len = r_u16(buf, pos)? as usize;
    let end = pos.checked_add(len)?;
    let s = buf.get(*pos..end)?;
    *pos = end;
    Some(String::from_utf8_lossy(s).into_owned())
}

fn skip_nbt_payload(buf: &[u8], pos: &mut usize, tag_type: u8, depth: usize) -> Option<()> {
    if depth > 16 {
        return None;
    }
    match tag_type {
        TAG_END => Some(()),
        TAG_BYTE => {
            *pos = pos.checked_add(1)?;
            buf.get(..*pos).map(|_| ())
        }
        TAG_SHORT => {
            *pos = pos.checked_add(2)?;
            buf.get(..*pos).map(|_| ())
        }
        TAG_INT | TAG_FLOAT => {
            *pos = pos.checked_add(4)?;
            buf.get(..*pos).map(|_| ())
        }
        TAG_LONG | TAG_DOUBLE => {
            *pos = pos.checked_add(8)?;
            buf.get(..*pos).map(|_| ())
        }
        TAG_BYTE_ARRAY => {
            let n = usize::try_from(r_i32(buf, pos)?).ok()?;
            *pos = pos.checked_add(n)?;
            buf.get(..*pos).map(|_| ())
        }
        TAG_STRING => r_str(buf, pos).map(|_| ()),
        TAG_LIST => {
            let elem = r_u8(buf, pos)?;
            let n = usize::try_from(r_i32(buf, pos)?).ok()?;
            if n > 10_000 {
                return None;
            }
            for _ in 0..n {
                skip_nbt_payload(buf, pos, elem, depth + 1)?;
            }
            Some(())
        }
        TAG_COMPOUND => loop {
            let t = r_u8(buf, pos)?;
            if t == TAG_END {
                return Some(());
            }
            r_str(buf, pos)?;
            skip_nbt_payload(buf, pos, t, depth + 1)?;
        },
        TAG_INT_ARRAY => {
            let n = usize::try_from(r_i32(buf, pos)?).ok()?;
            *pos = pos.checked_add(n.checked_mul(4)?)?;
            buf.get(..*pos).map(|_| ())
        }
        TAG_LONG_ARRAY => {
            let n = usize::try_from(r_i32(buf, pos)?).ok()?;
            *pos = pos.checked_add(n.checked_mul(8)?)?;
            buf.get(..*pos).map(|_| ())
        }
        _ => None,
    }
}

pub fn decode_servers_dat(bytes: &[u8]) -> Vec<ServersDatEntry> {
    if bytes.len() > 4 * 1024 * 1024 {
        return Vec::new();
    }
    let mut pos = 0usize;
    let Some(TAG_COMPOUND) = r_u8(bytes, &mut pos) else {
        return Vec::new();
    };
    if r_str(bytes, &mut pos).is_none() {
        return Vec::new();
    }
    let mut entries = Vec::new();
    while let Some(t) = r_u8(bytes, &mut pos) {
        if t == TAG_END {
            break;
        }
        let Some(field_name) = r_str(bytes, &mut pos) else {
            break;
        };
        if t == TAG_LIST && field_name == "servers" {
            let Some(elem_type) = r_u8(bytes, &mut pos) else {
                break;
            };
            let Some(count_i32) = r_i32(bytes, &mut pos) else {
                break;
            };
            let Ok(count) = usize::try_from(count_i32) else {
                break;
            };
            if elem_type != TAG_COMPOUND || count > 5_000 {
                break;
            }
            for _ in 0..count {
                let mut e = ServersDatEntry::default();
                let mut ok = true;
                while let Some(ct) = r_u8(bytes, &mut pos) {
                    if ct == TAG_END {
                        break;
                    }
                    let Some(cname) = r_str(bytes, &mut pos) else {
                        ok = false;
                        break;
                    };
                    match (ct, cname.as_str()) {
                        (TAG_STRING, "name") => e.name = r_str(bytes, &mut pos).unwrap_or_default(),
                        (TAG_STRING, "ip") => e.ip = r_str(bytes, &mut pos).unwrap_or_default(),
                        (TAG_STRING, "icon") => e.icon = r_str(bytes, &mut pos),
                        (TAG_BYTE, "acceptTextures") => {
                            e.accept_textures = r_u8(bytes, &mut pos).map(|b| b as i8);
                        }
                        (TAG_BYTE, "hidden") => {
                            e.hidden = r_u8(bytes, &mut pos).unwrap_or(0) != 0;
                        }
                        _ => {
                            if skip_nbt_payload(bytes, &mut pos, ct, 2).is_none() {
                                ok = false;
                                break;
                            }
                        }
                    }
                }
                if ok && !e.ip.trim().is_empty() {
                    entries.push(e);
                }
            }
        } else if skip_nbt_payload(bytes, &mut pos, t, 1).is_none() {
            break;
        }
    }
    entries
}

fn w_str(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(&bytes[..len]);
}

pub fn encode_servers_dat(entries: &[ServersDatEntry]) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 + entries.len() * 64);
    // Root compound with empty name
    out.push(TAG_COMPOUND);
    w_str(&mut out, "");
    // List "servers" of compounds
    out.push(TAG_LIST);
    w_str(&mut out, "servers");
    out.push(TAG_COMPOUND);
    let count = entries.len().min(5_000) as i32;
    out.extend_from_slice(&count.to_be_bytes());

    for e in entries.iter().take(5_000) {
        out.push(TAG_STRING);
        w_str(&mut out, "name");
        w_str(&mut out, &e.name);

        out.push(TAG_STRING);
        w_str(&mut out, "ip");
        w_str(&mut out, &e.ip);

        if let Some(ref icon) = e.icon {
            out.push(TAG_STRING);
            w_str(&mut out, "icon");
            w_str(&mut out, icon);
        }
        if let Some(acc) = e.accept_textures {
            out.push(TAG_BYTE);
            w_str(&mut out, "acceptTextures");
            out.push(acc as u8);
        }
        out.push(TAG_BYTE);
        w_str(&mut out, "hidden");
        out.push(if e.hidden { 1 } else { 0 });

        out.push(TAG_END);
    }

    out.push(TAG_END);
    out
}

pub fn read_servers_dat_file(path: &Path) -> Vec<ServersDatEntry> {
    match std::fs::read(path) {
        Ok(bytes) => decode_servers_dat(&bytes),
        Err(_) => Vec::new(),
    }
}

/// Merges `to_add` into `<instance_dir>/servers.dat`, preserving existing user entries (icons, order, flags).
pub fn merge_into_dir(
    inst_dir: &Path,
    to_add: &[(String, String)],
) -> AppResult<ServersDatSyncOutcome> {
    std::fs::create_dir_all(inst_dir)?;
    let dat_path = inst_dir.join("servers.dat");

    let mut entries = read_servers_dat_file(&dat_path);
    let mut seen: HashSet<String> = entries
        .iter()
        .map(|e| e.ip.trim().to_ascii_lowercase())
        .collect();

    let mut added = 0usize;
    for (name, ip) in to_add {
        let clean_ip = ip.trim();
        if clean_ip.is_empty() {
            continue;
        }
        let key = clean_ip.to_ascii_lowercase();
        if seen.insert(key) {
            let clean_name = if name.trim().is_empty() {
                clean_ip.to_string()
            } else {
                name.trim().chars().take(64).collect()
            };
            entries.push(ServersDatEntry {
                name: clean_name,
                ip: clean_ip.to_string(),
                icon: None,
                accept_textures: None,
                hidden: false,
            });
            added += 1;
        }
    }

    if added > 0 || !dat_path.is_file() {
        let encoded = encode_servers_dat(&entries);
        atomic_write_bytes(&dat_path, &encoded)
            .map_err(|e| AppError::msg(format!("Не удалось записать servers.dat: {e}")))?;
    }

    Ok(ServersDatSyncOutcome {
        added,
        total: entries.len(),
        path: dat_path.to_string_lossy().into_owned(),
    })
}

/// Merges `to_add` into `<instance>/servers.dat`, preserving existing user entries (icons, order, flags).
pub fn merge_into_instance(
    paths: &Paths,
    instance_id: &str,
    to_add: &[(String, String)],
) -> AppResult<ServersDatSyncOutcome> {
    merge_into_dir(&paths.instance_dir(instance_id), to_add)
}

const POPULAR_SEED_MARKER: &str = "popular_servers_seeded";

/// Seeds popular `online-mode=false` servers into `<instance_dir>/servers.dat` once per instance,
/// so Minecraft's Play Multiplayer screen is immediately populated while respecting future user deletions.
pub fn seed_popular_into_dir(inst_dir: &Path) -> AppResult<ServersDatSyncOutcome> {
    let marker_path = inst_dir.join(".helios").join(POPULAR_SEED_MARKER);
    let dat_path = inst_dir.join("servers.dat");
    if marker_path.is_file() {
        let existing = read_servers_dat_file(&dat_path);
        return Ok(ServersDatSyncOutcome {
            added: 0,
            total: existing.len(),
            path: dat_path.to_string_lossy().into_owned(),
        });
    }
    let pairs: Vec<(String, String)> = popular_servers()
        .into_iter()
        .map(|s| (s.name, s.address))
        .collect();
    let outcome = merge_into_dir(inst_dir, &pairs)?;
    let _ = atomic_write_bytes(&marker_path, b"1");
    Ok(outcome)
}

pub fn seed_popular_if_needed(paths: &Paths, instance_id: &str) -> AppResult<ServersDatSyncOutcome> {
    seed_popular_into_dir(&paths.instance_dir(instance_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_servers_dat_preserving_icons_and_flags() {
        let orig = vec![
            ServersDatEntry {
                name: "NegativePidernos".into(),
                ip: "NegativePidernos.aternos.me:27552".into(),
                icon: Some("AAAA".into()),
                accept_textures: Some(1),
                hidden: false,
            },
            ServersDatEntry {
                name: "ReallyWorld".into(),
                ip: "mc.reallyworld.ru".into(),
                icon: None,
                accept_textures: None,
                hidden: true,
            },
        ];
        let encoded = encode_servers_dat(&orig);
        let decoded = decode_servers_dat(&encoded);
        assert_eq!(decoded, orig);
        // Corrupt bytes must safely yield empty list without panic.
        assert!(decode_servers_dat(&[0x0A, 0x00]).is_empty());
        assert!(decode_servers_dat(&[]).is_empty());
    }

    #[test]
    fn popular_catalog_has_unique_valid_addresses() {
        let list = popular_servers();
        assert!(list.len() >= 25);
        let mut seen = HashSet::new();
        for s in list {
            assert!(!s.name.is_empty());
            assert!(s.address.contains('.'));
            assert!(seen.insert(s.address.to_ascii_lowercase()));
        }
    }

    #[test]
    fn seeds_popular_once_and_respects_user_deletions() {
        let dir = std::env::temp_dir().join(format!("helios-servers-dat-test-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&dir);
        let dat = dir.join("servers.dat");
        // Seed an existing hidden Direct Connect entry with an icon.
        let initial = vec![ServersDatEntry {
            name: "Minecraft Server".into(),
            ip: "NegativePidernos.aternos.me:27552".into(),
            icon: Some("ICONDATA".into()),
            accept_textures: None,
            hidden: true,
        }];
        std::fs::write(&dat, encode_servers_dat(&initial)).unwrap();

        let first = seed_popular_into_dir(&dir).unwrap();
        let expected_pop = popular_servers().len();
        assert_eq!(first.added, expected_pop);
        assert_eq!(first.total, expected_pop + 1);

        let after_first = read_servers_dat_file(&dat);
        assert_eq!(after_first[0].icon.as_deref(), Some("ICONDATA"));
        assert!(after_first[0].hidden);
        assert!(after_first[1..].iter().all(|e| !e.hidden));

        // Simulate user deleting one popular server inside Minecraft.
        let trimmed: Vec<ServersDatEntry> = after_first
            .into_iter()
            .filter(|e| e.ip != "mc.holyworld.ru")
            .collect();
        std::fs::write(&dat, encode_servers_dat(&trimmed)).unwrap();

        let second = seed_popular_into_dir(&dir).unwrap();
        assert_eq!(second.added, 0);
        let after_second = read_servers_dat_file(&dat);
        assert!(!after_second.iter().any(|e| e.ip == "mc.holyworld.ru"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
