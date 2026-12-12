//! 原神圣遗物批量标记工具 —— 完全复用 yas 的遍历逻辑
//!
//! 与 yas_artifact 共用同一套：
//!   - GameInfoBuilder：查找窗口 + ShowWindow + SetForegroundWindow（自动切到原神前台）+ DPI 感知
//!   - GenshinRepositoryScanController：move_to / scroll_rows / wait_until_switched
//!   - window_info 布局（各分辨率的网格坐标）
//!
//! 标记动作：按全局行列定位 → 点开圣遗物 → 等详情面板刷新 → 点击固定位置的五角星
//!
//! 用法：
//!   yas_marker.exe "1,1 2,3 7,5"
//!   yas_marker.exe --file targets.txt --star-x 1464 --star-y 413
//!   yas_marker.exe "1,1 2,3" --star-relative --star-x 1464 --star-y 369

use anyhow::{anyhow, Result};
use clap::Parser;
use std::fs;

use yas::game_info::GameInfoBuilder;
use yas::system_control::SystemControl;
use yas::utils;
use yas::window_info::{
    load_window_info_repo, FromWindowInfoRepository, WindowInfoRepository,
};
use yas_genshin::scanner_controller::repository_layout::{
    GenshinRepositoryScanController, GenshinRepositoryScanControllerWindowInfo,
    GenshinRepositoryScannerLogicConfig, ScrollResult,
};

#[derive(Parser, Debug)]
#[command(name = "yas_marker", version, about = "原神圣遗物批量标记工具（复用 yas 遍历逻辑）")]
struct Args {
    /// 行列列表，格式 "行,列 行,列 ..."；行=全局行号(从1开始，可超过每页行数)，列=列号(从1开始)
    #[arg(default_value = "")]
    targets: String,

    /// 从文件读取行列（内容形如 "行,列" 或 "行 列"，每行一个；# 开头为注释）
    #[arg(long)]
    file: Option<String>,

    /// 五角星 X 坐标
    #[arg(long, default_value_t = 1464)]
    star_x: i32,

    /// 五角星 Y 坐标
    #[arg(long, default_value_t = 413)]
    star_y: i32,

    /// 五角星坐标相对游戏客户区（默认按屏幕绝对坐标）
    #[arg(long, default_value_t = false)]
    star_relative: bool,

    /// 点开圣遗物后额外等待详情面板出现的毫秒数
    #[arg(long, default_value_t = 350)]
    panel_wait: u32,

    /// 每次点击五角星后的间隔毫秒数
    #[arg(long, default_value_t = 120)]
    click_interval: u32,
}

fn get_window_info_repository() -> WindowInfoRepository {
    // 路径相对本文件 yas-application/src/bin/，上溯到 workspace 根的 yas-genshin/window_info
    load_window_info_repo!(
        "../../../yas-genshin/window_info/windows1366x768.json",
        "../../../yas-genshin/window_info/windows1024x768.json",
        "../../../yas-genshin/window_info/windows1600x900.json",
        "../../../yas-genshin/window_info/windows1280x960.json",
        "../../../yas-genshin/window_info/windows1440x900.json",
        "../../../yas-genshin/window_info/windows2100x900.json",
        "../../../yas-genshin/window_info/windows2560x1440.json",
        "../../../yas-genshin/window_info/windows3440x1440.json",
    )
}

/// 去掉以 # 开头的整行注释
fn strip_comments(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 把任意分隔符的数字串按 (行,列) 两两分组；行列均从 1 开始，内部转 0 基
fn parse_pairs(text: &str) -> Vec<(usize, usize)> {
    let nums: Vec<usize> = strip_comments(text)
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<usize>().ok())
        .collect();

    let mut out = Vec::new();
    for chunk in nums.chunks(2) {
        if chunk.len() == 2 && chunk[0] >= 1 && chunk[1] >= 1 {
            out.push((chunk[0] - 1, chunk[1] - 1));
        }
    }
    out
}

fn run(args: &Args) -> Result<()> {
    #[cfg(windows)]
    if !yas::utils::is_admin() {
        return Err(anyhow!("请以管理员身份运行：右键 BAT → 以管理员身份运行"));
    }

    // ---- 汇总要标记的行列 ----
    let mut text = args.targets.clone();
    if let Some(path) = &args.file {
        text.push('\n');
        text.push_str(&fs::read_to_string(path)?);
    }
    if args.targets.trim().is_empty() && args.file.is_none() {
        let default = std::env::current_dir()?.join("targets.txt");
        if default.exists() {
            text = fs::read_to_string(&default)?;
        }
    }

    let mut targets = parse_pairs(&text);
    targets.sort(); // 行优先排序，翻页只向下单向进行
    targets.dedup();
    if targets.is_empty() {
        return Err(anyhow!(
            "没有有效的标记目标。请传入行列，如 \"1,1 2,3 7,5\"，或用 --file 指定文件。"
        ));
    }

    // ---- 关键：GameInfoBuilder 内部会 ShowWindow + SetForegroundWindow，把原神切到前台 ----
    let game_info = GameInfoBuilder::new()
        .add_local_window_name("原神")
        .add_local_window_name("Genshin Impact")
        .add_cloud_window_name("云·原神")
        .build()?;

    println!("窗口: {:?}  分辨率: {:?}", game_info.window, game_info.resolution_family);

    let repo = get_window_info_repository();
    let window_info = GenshinRepositoryScanControllerWindowInfo::from_window_info_repository(
        game_info.window.to_rect_usize().size(),
        game_info.ui,
        game_info.platform,
        &repo,
    )?;
    let per_page = window_info.genshin_repository_item_row as usize;
    let cols = window_info.genshin_repository_item_col as usize;

    let config = GenshinRepositoryScannerLogicConfig::default();
    let mut controller =
        GenshinRepositoryScanController::new(&repo, config, game_info.clone(), true)?;

    // 独立的 SystemControl 用于点击（controller 的 system_control 是私有字段）
    let mut sys = SystemControl::new();

    // 五角星屏幕坐标
    let origin = game_info.window.to_rect_f64().origin();
    let (star_x, star_y) = if args.star_relative {
        (origin.x as i32 + args.star_x, origin.y as i32 + args.star_y)
    } else {
        (args.star_x, args.star_y)
    };

    println!("每页 {} 行 x {} 列；待标记 {} 个", per_page, cols, targets.len());
    println!("五角星屏幕坐标: ({}, {})", star_x, star_y);
    println!("开始标记（扫描中按鼠标右键可中断）……");

    // ---- 与 yas 一致：先点 (0,0) 进入圣遗物视图并采样 flag 初始色 ----
    controller.move_to(0, 0);
    sys.mouse_click()?;
    utils::sleep(1000);
    controller.sample_initial_color()?;

    let mut top_row = 0usize; // 屏幕第 0 行对应的全局行号（0 基）
    let mut done = 0usize;

    let total = targets.len();
    for &(gr, gc) in &targets {
        if utils::is_rmb_down() {
            println!("检测到右键，中断。");
            break;
        }
        if gc >= cols {
            println!("警告：列 {} 超过每页列数 {}，跳过", gc + 1, cols);
            continue;
        }

        let mut screen_row = gr as isize - top_row as isize;
        // 与 yas 一致：单次最多滚一页，循环直到目标行进入可视区
        let mut scroll_failed = false;
        while screen_row >= per_page as isize {
            let last_visible = per_page as isize - 1;
            let need = (per_page as isize).min(screen_row - last_visible);
            match controller.scroll_rows(need as i32) {
                ScrollResult::TimeLimitExceeded | ScrollResult::Failed => {
                    println!("翻页失败，中断。");
                    scroll_failed = true;
                    break;
                }
                ScrollResult::Interrupt => {
                    println!("翻页被中断。");
                    scroll_failed = true;
                    break;
                }
                _ => {}
            }
            top_row += need as usize;
            screen_row = gr as isize - top_row as isize;
        }
        if scroll_failed {
            break;
        }
        if screen_row < 0 {
            println!("警告：全局行 {} 已滚过，跳过", gr + 1);
            continue;
        }

        // 点开圣遗物 → 等详情面板刷新 → 点五角星
        controller.move_to(screen_row as usize, gc);
        sys.mouse_click()?;
        let _ = controller.wait_until_switched(); // 用 yas 的池颜色变化判定面板切换
        utils::sleep(args.panel_wait);
        sys.mouse_move_to(star_x, star_y)?;
        sys.mouse_click()?;
        utils::sleep(args.click_interval);

        done += 1;
        println!("已标记 {}/{}：全局行 {} 列 {}", done, total, gr + 1, gc + 1);
    }

    println!("完成，共标记 {} 个。", done);
    Ok(())
}

fn main() {
    let args = Args::parse();
    if let Err(e) = run(&args) {
        eprintln!("错误: {}", e);
        utils::press_any_key_to_continue();
        std::process::exit(1);
    }
}
