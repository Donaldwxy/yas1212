use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde::Deserialize;

// 内置默认角色名：外部 character_names.json 在此基础上增量添加/覆盖别名
const BUILTIN_NAMES: &[&str] = &[
        "迪卢克",
        "可莉",
        "胡桃",
        "宵宫",
        "安柏",
        "班尼特",
        "香菱",
        "辛焱",
        "烟绯",
        "托马",
        "莫娜",
        "达达利亚",
        "珊瑚宫心海",
        "神里绫人",
        "夜兰",
        "妮露",
        "芭芭拉",
        "行秋",
        "坎蒂丝",
        "琴",
        "温迪",
        "魈",
        "旅行者",
        "枫原万叶",
        "流浪者",
        "砂糖",
        "早柚",
        "鹿野院平藏",
        "珐露珊",
        "刻晴",
        "雷电将军",
        "八重神子",
        "赛诺",
        "北斗",
        "丽莎",
        "雷泽",
        "菲谢尔",
        "九条裟罗",
        "久岐忍",
        "多莉",
        "七七",
        "甘雨",
        "神里绫华",
        "优菈",
        "埃洛伊",
        "申鹤",
        "凯亚",
        "重云",
        "迪奥娜",
        "罗莎莉亚",
        "莱依拉",
        "钟离",
        "阿贝多",
        "荒泷一斗",
        "诺艾尔",
        "凝光",
        "云堇",
        "五郎",
        "提纳里",
        "纳西妲",
        "柯莱",
        "白术",
        "卡维",
        "瑶瑶",
        "艾尔海森",
        "迪希雅",
        "米卡",
        "琳妮特",
        "林尼",
        "菲米尼",
        "芙宁娜",
        "那维莱特",
        "娜维娅",
        "绮良良",
        "莱欧斯利",
        "夏洛蒂",
        "夏沃蕾",
        "嘉明",
        "闲云",
        "千织",
        "阿蕾奇诺",
        "赛索斯",
        "克洛琳德",
        "希格雯",
        "艾梅莉埃",
        "卡齐娜",
        "玛拉妮",
        "基尼奇",
        "希诺宁",
        "恰斯卡",
        "玛薇卡",
        "茜特菈莉",
        "梦见月瑞希",
        "瓦雷莎",
        "丝柯克",
        "伊涅芙",
        "奇偶",
        "菈乌玛",
        "菲林斯",
        "奈芙尔",
        "杜林",
        "哥伦比娅",
        "欧洛伦",
        "蓝砚",
        "伊安珊",
        "伊法",
        "塔利雅",
        "爱诺",
        "雅珂达",
        "叶洛亚",
        "兹白",
        "法尔伽",
        "莉奈娅",
        "布伦妮",
        "尼可",
        "洛恩",
        "桑多涅",
];

const BUILTIN_ALIASES: &[(&str, &str)] = &[
    ("柯菜", "柯莱"),
];

#[derive(Deserialize, Default)]
struct CharacterNamesFile {
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    aliases: HashMap<String, String>,
}

struct CharacterData {
    names: HashSet<String>,
    aliases: HashMap<String, String>,
}

static CHARACTER_DATA: OnceLock<CharacterData> = OnceLock::new();

fn builtin_data() -> CharacterData {
    CharacterData {
        names: BUILTIN_NAMES.iter().map(|s| s.to_string()).collect(),
        aliases: BUILTIN_ALIASES
            .iter()
            .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
            .collect(),
    }
}

fn load_character_data() -> CharacterData {
    let mut data = builtin_data();
    let json_str = std::fs::read_to_string("character_names.json")
        .unwrap_or_else(|_| include_str!("character_names.json").to_string());

    match serde_json::from_str::<CharacterNamesFile>(&json_str) {
        Ok(file) => {
            for name in file.names {
                if !name.trim().is_empty() {
                    data.names.insert(name.trim().to_string());
                }
            }
            for (wrong, right) in file.aliases {
                if !wrong.trim().is_empty() && !right.trim().is_empty() {
                    data.aliases.insert(wrong.trim().to_string(), right.trim().to_string());
                }
            }
        }
        Err(e) => {
            eprintln!("警告: character_names.json 解析失败({})，使用内置角色名", e);
        }
    }
    data
}

fn get_data() -> &'static CharacterData {
    CHARACTER_DATA.get_or_init(load_character_data)
}

/// OCR 识别出的装备者名 -> 规范化角色名；不是已知角色返回 None
pub fn normalize_character(name: &str) -> Option<String> {
    let name = name.trim();
    let data = get_data();
    let normalized = data
        .aliases
        .get(name)
        .cloned()
        .unwrap_or_else(|| name.to_string());
    if data.names.contains(&normalized) {
        Some(normalized)
    } else {
        None
    }
}

pub fn is_known_character(name: &str) -> bool {
    get_data().names.contains(name.trim())
}
