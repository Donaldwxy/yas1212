#![feature(coroutines, coroutine_trait)]
//! 原神圣遗物批量标记工具 —— 完全复用 yas 的遍历骨架
//!
//! 直接驱动 yas 原版的 GenshinRepositoryScanController::get_generator()：
//!   - 行列 move_to / 点击 / wait_until_switched / 翻页 / 尾行 / 右键中断 全是原版逻辑
//!   - 每个 yield 对应一个格子（与 artifact_scanner 的 OCR 流程完全同一个生成器）
//!   - 唯一差别：yield 后不截图不做 OCR，只在命中 target 格子时切去点五角星，再还原鼠标
//!
//! 用法：
//!   yas_marker.exe "1,1 2,3 7,5"
//!   yas_marker.exe --file targets.txt --star-relative --star-x 1464 --star-y 368
//!   yas_marker.exe --check --star-relative --star-x 1464 --star-y 368

use anyhow::{anyhow, Result};
use clap::Parser;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::ops::{Coroutine, CoroutineState};
use std::pin::Pin;
use std::rc::Rc;

use yas::capture::{Capturer, GenericCapturer};
use yas::game_info::GameInfoBuilder;
use yas::positioning::Rect;
use yas::system_control::SystemControl;
use yas::utils;
use yas::window_info::{
    load_window_info_repo, FromWindowInfoRepository, WindowInfoRepository,
};
use yas_genshin::scanner_controller::repository_layout::{
    GenshinRepositoryScanController, GenshinRepositoryScanControllerWindowInfo,
    GenshinRepositoryScannerLogicConfig, ReturnResult,
};

// 取当前鼠标屏幕坐标：点五角星前记下格子落点，点完还原，
// 保证 generator 翻页时鼠标仍在列表区（否则滚轮会滚到详情面板上）。
#[cfg(windows)]
#[repr(C)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetCursorPos(lp_point: *mut WinPoint) -> i32;
}

fn get_mouse_pos() -> (i32, i32) {
    #[cfg(windows)]
    {
        let mut p = WinPoint { x: 0, y: 0 };
        unsafe {
            GetCursorPos(&mut p);
        }
        (p.x, p.y)
    }
    #[cfg(not(windows))]
    {
        (0, 0)
    }
}

#[derive(Parser, Debug)]
#[command(name = "yas_marker", version, about = "原神圣遗物批量标记工具（复用 yas 遍历骨架）")]
struct Args {
    /// 行列列表，格式 "行,列 行,列 ..."；行=全局行号(从1开始)，列=列号(从1开始)
    #[arg(default_value = "")]
    targets: String,

    /// 从文件读取行列（内容形如 "行,列" 或 "行 列"，每行一个；# 开头为注释）
    #[arg(long)]
    file: Option<String>,

    /// 五角星 X 坐标
    #[arg(long, default_value_t = 1464)]
    star_x: i32,

    /// 五角星 Y 坐标
    #[arg(long, default_value_t = 368)]
    star_y: i32,

    /// 五角星坐标相对游戏客户区（默认按屏幕绝对坐标）
    #[arg(long, default_value_t = false)]
    star_relative: bool,

    /// 命中 target 时，点五角星前的额外等待毫秒数（0 表示不额外等待）
    #[arg(long, default_value_t = 0)]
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
    // 与 0712 原版 ArtifactScannerApplication::run() 完全一致的顺序：
    // 先 GameInfoBuilder::build()（内部 ShowWindow + SetForegroundWindow 切到原神前台），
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
    // max_row = -1 → as usize 是极大值，原版 generator 不会因最大行数提前 break
    let mut controller =
        GenshinRepositoryScanController::new(&repo, config, game_info.clone(), true)?;

    let mut sys = SystemControl::new();

    let origin = game_info.window.to_rect_f64().origin();
    let (star_x, star_y) = if args.star_relative {
        (origin.x as i32 + args.star_x, origin.y as i32 + args.star_y)
    } else {
        (args.star_x, args.star_y)
    };
    println!("五角星屏幕坐标: ({}, {})", star_x, star_y);

    // ================= 校验模式 =================
    if args.check {
        println!("\n===== 校验模式：不会执行任何标记 =====");
        println!("请在原神圣遗物背包界面、列表已滚到最顶部。");
        println!("3 秒后点开第 1 行第 1 列，让详情面板与五角星出现……");
        utils::sleep(3000);

        controller.move_to(0, 0);
        sys.mouse_click()?;
        utils::sleep(1200);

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
                if r > 200 && g > 140 && g < 240 && b < 110 {
                    sx += (region.left + xx) as f64;
                    sy += (region.top + yy) as f64;
                    n += 1;
                }
            }
        }

        if n == 0 {
            println!("【结果】在设定坐标周围 ±70px 内未找到黄色五角星。");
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

        sys.mouse_move_to(star_x, star_y)?;
        println!("鼠标已停在设定坐标上 8 秒，请肉眼确认是否压在五角星上（不会点击）……");
        utils::sleep(8000);
        println!("校验结束。");
        return Ok(());
    }
    // ================= 校验模式结束 =================

    // ---- 汇总要标记的行列（全局 0 基） ----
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

    let targets: HashSet<(usize, usize)> = parse_pairs(&text).into_iter().collect();
    if targets.is_empty() {
        return Err(anyhow!(
            "没有有效的标记目标。请传入行列，如 \"1,1 2,3 7,5\"，或用 --file 指定文件。"
        ));
    }
    for &(gr, gc) in &targets {
        if gc >= cols {
            println!("警告：列 {} 超过每页列数 {}，该目标不会命中", gc + 1, cols);
        }
    }

    // 让原版 generator 遍历到"最深的 target 行"即可（不必扫完整背包）。
    // 行数从 0 基全局行算：item_count = (max_row + 1) * cols。
    let max_row = targets.iter().map(|(r, _)| *r).max().unwrap_or(0);
    let item_count = (max_row + 1) * cols;

    println!(
        "每页 {} 行 x {} 列；目标 {} 个；generator 将遍历 {} 个格子（到第 {} 行）",
        per_page, cols, targets.len(), item_count, max_row + 1
    );
    println!("开始标记（完全复用 yas 遍历骨架；扫描中按鼠标右键可中断）……");

    // ---- 直接驱动 yas 原版 generator，与 artifact_scanner::send() 完全同一套 ----
    let mut generator =
        GenshinRepositoryScanController::get_generator(Rc::new(RefCell::new(controller)), item_count);

    let mut artifact_index: usize = 0; // 当前 yield 对应的全局格子序号（0 基，行优先）
    let mut done = 0usize;

    loop {
        match Pin::new(&mut generator).resume(()) {
            CoroutineState::Yielded(_) => {
                // 此刻：原版已 move_to(row,col) + click + wait_until_switched，
                // 详情面板已刷新、鼠标停在格子落点上。
                let gr = artifact_index / cols;
                let gc = artifact_index % cols;

                if targets.contains(&(gr, gc)) {
                    // 记下格子落点（generator 翻页时鼠标必须在列表区）
                    let (cell_x, cell_y) = get_mouse_pos();

                    if args.panel_wait > 0 {
                        utils::sleep(args.panel_wait);
                    }
                    sys.mouse_move_to(star_x, star_y)?;
                    sys.mouse_click()?;
                    utils::sleep(args.click_interval);

                    // 还原鼠标到格子落点 —— 这就是"标记完回到原来的位置"，
                    // 也让 generator 后续的 scroll_rows 作用在列表上。
                    sys.mouse_move_to(cell_x, cell_y)?;

                    done += 1;
                    println!("已标记 {}/{}：全局行 {} 列 {}", done, targets.len(), gr + 1, gc + 1);
                }

                artifact_index += 1;
            }
            CoroutineState::Complete(result) => {
                match result {
                    Ok(ReturnResult::Finished) => println!("遍历完成。"),
                    Ok(ReturnResult::Interrupted) => println!("用户中断。"),
                    Err(e) => println!("遍历出错: {}", e),
                }
                break;
            }
        }
    }

    println!("完成，共命中并标记 {} 个（目标 {} 个）。", done, targets.len());
    if done < targets.len() {
        // 列出未命中的目标，方便排查
        println!("注意：有 {} 个目标未被命中（可能列号越界或生成器提前结束）。", targets.len() - done);
    }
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
