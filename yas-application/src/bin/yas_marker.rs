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

use yas::capture::{Capturer, GenericCapturer};
use yas::game_info::GameInfoBuilder;
use yas::positioning::{Pos, Rect};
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

    /// 校验模式：点开第一件圣遗物，扫描五角星黄色像素并报告位置，不执行任何标记
    #[arg(long, default_value_t = false)]
    check: bool,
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
    // 与 0712 原版 ArtifactScannerApplication::run() 完全一致的用法：
    // 先 GameInfoBuilder::build()（其内部 ShowWindow + SetForegroundWindow 切到原神前台），
    // 再检查管理员权限。不额外添加任何置前逻辑。
    let game_info = GameInfoBuilder::new()
        .add_local_window_name("原神")
        .add_local_window_name("Genshin Impact")
        .add_cloud_window_name("云·原神")
        .build()?;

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
    if targets.is_empty() && !args.check {
        return Err(anyhow!(
            "没有有效的标记目标。请传入行列，如 \"1,1 2,3 7,5\"，或用 --file 指定文件。"
        ));
    }

    // game_info 已在函数开头构建（含切前台），此处直接复用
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

    println!("五角星屏幕坐标: ({}, {})", star_x, star_y);

    // ================= 校验模式 =================
    // 点开第一件圣遗物让详情面板/五角星出现，扫描黄色像素求质心，报告与设定坐标的偏差。
    if args.check {
        println!("\n===== 校验模式：不会执行任何标记 =====");
        println!("请在原神圣遗物背包界面、列表已滚到最顶部。");
        println!("3 秒后点开第 1 行第 1 列，让详情面板与五角星出现……");
        utils::sleep(3000);

        controller.move_to(0, 0);
        sys.mouse_click()?;
        utils::sleep(1200);

        // 以设定坐标为中心取 140x140 区域，扫描黄色像素求质心
        let half = 70i32;
        let region = Rect {
            left: star_x - half,
            top: star_y - half,
            width: half * 2,
            height: half * 2,
        };
        let capturer = GenericCapturer::new()?;
        let img = capturer.capture_rect(region)?;
        let mut sx = 0f64;
        let mut sy = 0f64;
        let mut n = 0u32;
        for yy in 0..region.height {
            for xx in 0..region.width {
                let p = img.get_pixel(xx as u32, yy as u32);
                let (r, g, b) = (p.0[0] as i32, p.0[1] as i32, p.0[2] as i32);
                // 黄色五角星：高红、中高绿、低蓝
                if r > 200 && g > 140 && g < 240 && b < 110 {
                    sx += (region.left + xx) as f64;
                    sy += (region.top + yy) as f64;
                    n += 1;
                }
            }
        }

        if n == 0 {
            println!("【结果】在设定坐标周围 ±40px 内未找到黄色五角星。");
            println!("可能原因：五角星未出现 / 坐标不对 / 窗口位置变了。");
        } else {
            let cx = sx / n as f64;
            let cy = sy / n as f64;
            let dx = cx - star_x as f64;
            let dy = cy - star_y as f64;
            println!("【结果】找到黄色像素 {} 个，质心=({:.1}, {:.1})", n, cx, cy);
            println!("设定坐标=({}, {})，偏差=({:+.1}, {:+.1})", star_x, star_y, dx, dy);
            if dx.abs() <= 6.0 && dy.abs() <= 6.0 {
                println!("=> 判定：坐标命中五角星中心，可以标记。");
            } else {
                println!("=> 判定：有偏差，建议把五角星坐标改为 ({:.0}, {:.0})。", cx, cy);
            }
        }

        // 鼠标停在设定坐标，供肉眼复核
        sys.mouse_move_to(star_x, star_y)?;
        println!("鼠标已停在设定坐标上 8 秒，请肉眼确认是否压在五角星上（不会点击）……");
        utils::sleep(8000);
        println!("校验结束。");
        return Ok(());
    }
    // ================= 校验模式结束 =================

    println!("每页 {} 行 x {} 列；待标记 {} 个", per_page, cols, targets.len());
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
