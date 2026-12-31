use super::*;
use crate::audit::Report;
use std::{fs, io::Write};

#[test]
fn windows_loads_brand_icon() {
    assert!(!app_icon().is_null());
}

#[test]
fn hidden_window_has_four_accounts_and_all_checks_on_home() {
    let hwnd = window().unwrap();
    let visible = |id| unsafe {
        GetWindowLongW(GetDlgItem(hwnd, id as i32), GWL_STYLE) as u32 & WS_VISIBLE != 0
    };
    assert!(visible(SLOT) && visible(START) && visible(SETTINGS));
    let account_enabled = |i| unsafe {
        GetWindowLongW(GetDlgItem(hwnd, (SLOT + i) as i32), GWL_STYLE) as u32 & WS_DISABLED == 0
    };
    assert!(!(0..4).any(account_enabled));
    assert!(visible(FIX));
    assert!((FIRST..FIRST + 18).all(visible));
    assert!(!visible(RESULT));
    SCREEN.with_borrow_mut(|s| {
        s.report.rows[6].status = Status::Pass;
        s.report.rows[6].detail = "6 张网卡全部关闭".into();
        s.report.rows[12].detail = "较长的检测结果，需在小窗口中可滚动查看。".repeat(50);
        s.report.finished = Some(std::time::SystemTime::now());
    });
    redraw(hwnd);
    let size = SIZE.get().page_size();
    assert!(visible(RESULT));
    panel::action(hwnd, NEXT).unwrap();
    redraw(hwnd);
    assert!(visible(RESULT + size));
    panel::action(hwnd, RESULT + size).unwrap();
    redraw(hwnd);
    assert!(visible(BACK) && visible(DETAIL_TEXT) && !visible(RESULT + size));
    panel::action(hwnd, FIRST + 12).unwrap();
    redraw(hwnd);
    let edit = unsafe { GetDlgItem(hwnd, DETAIL_TEXT as i32) };
    assert!(unsafe { GetWindowTextLengthW(edit) } > 800);
    assert_ne!(unsafe { GetWindowLongW(edit, GWL_STYLE) } & ES_READONLY, 0);
    panel::action(hwnd, FIRST + 6).unwrap();
    redraw(hwnd);
    let mut value = [0; 80];
    let n = unsafe { GetWindowTextW(edit, value.as_mut_ptr(), value.len() as i32) };
    assert_eq!(
        String::from_utf16_lossy(&value[..n as usize]),
        "6 张网卡全部关闭"
    );
    panel::action(hwnd, BACK).unwrap();
    redraw(hwnd);
    assert!(visible(RESULT + 6) && !visible(DETAIL_TEXT));
    panel::action(hwnd, PREVIOUS).unwrap();
    SCREEN.with_borrow_mut(Screen::reset_report);
    assert!(SCREEN.with_borrow(|s| !s.show_results() && s.result_anchor == 0));
    let folder = tempfile::tempdir().unwrap();
    let store = Store::new(folder.path().join("Claude"));
    fs::create_dir(&store.live).unwrap();
    let view = store.inspect().unwrap();
    SCREEN.with_borrow_mut(|s| {
        s.state = Some((store, view));
        s.client_ready = true;
        s.guard.link = crate::audit::guard::Link::Online;
        for r in &mut s.report.rows {
            r.status = Status::Pass;
        }
    });
    redraw(hwnd);
    assert!(!(0..4).any(account_enabled));
    SCREEN.with_borrow_mut(|s| {
        s.report.finished = Some(std::time::SystemTime::now());
        s.report.rows[6].status = Status::Fail;
    });
    redraw(hwnd);
    assert!(!(0..4).any(account_enabled));
    SCREEN.with_borrow_mut(|s| {
        s.report.rows[6].status = Status::Pass;
        s.report.rows[8].status = Status::Warn;
        s.report.rows[12].status = Status::Skip;
    });
    redraw(hwnd);
    assert!((0..4).all(account_enabled));
    SCREEN.with_borrow_mut(|s| s.client_ready = false);
    redraw(hwnd);
    assert!(!(0..4).any(account_enabled));
    SCREEN.with_borrow_mut(|s| s.reset_report());
    panel::action(hwnd, TOOLS).unwrap();
    redraw(hwnd);
    assert!(visible(HISTORY) && visible(CHECK));
    panel::action(hwnd, WATCH).unwrap();
    assert!(SCREEN.with_borrow(|s| s.output.contains("强制结束")));
    panel::action(hwnd, WATCH).unwrap();
    assert!(SCREEN.with_borrow(|s| s.output.contains("强制结束")));
    assert!(
        [UPDATE, BACKUP, RESTORE, PROXY, REGION, WATCH]
            .into_iter()
            .all(visible)
    );
    assert!([CLI, DEVICE, EXPORT, CLIENT].into_iter().all(visible));
    assert!(!visible(SLOT));
    SCREEN.with_borrow_mut(|s| s.page = Page::Settings);
    redraw(hwnd);
    assert_eq!((FIRST..FIRST + 18).filter(|&id| visible(id)).count(), 10);
    assert!(visible(LOGGING));
    assert!(visible(IP_READ) && visible(IP_EDIT) && visible(IP_BIND) && visible(IP_CLEAR));
    let edit = unsafe { GetDlgItem(hwnd, IP_EDIT as i32) };
    assert_eq!(unsafe { GetWindowLongW(edit, GWL_STYLE) } & ES_READONLY, 0);
    unsafe {
        SetWindowTextW(edit, wide("192.0.2.1").as_ptr());
    }
    redraw(hwnd);
    let mut value = [0; 80];
    let n = unsafe { GetWindowTextW(edit, value.as_mut_ptr(), value.len() as i32) };
    assert_eq!(String::from_utf16_lossy(&value[..n as usize]), "192.0.2.1");
    panel::action(hwnd, LOGGING).unwrap();
    assert!(SCREEN.with_borrow(|s| s.enabled(LOGGING)));
    assert!(OPTIONAL.iter().all(|i| visible(FIRST + i)));
    panel::action(hwnd, FIRST + 3).unwrap();
    assert!(!SCREEN.with_borrow(|s| s.enabled(FIRST + 3)));
    panel::action(hwnd, DEFAULTS).unwrap();
    assert!(SCREEN.with_borrow(|s| s.enabled(FIRST + 3)));
    panel::action(hwnd, CANCEL).unwrap();
    redraw(hwnd);
    assert!(visible(START) && !visible(SAVE));
    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
    unsafe {
        DestroyWindow(hwnd);
    }
    SCREEN.replace(Screen::default());
}

#[test]
fn bounds_are_stable_across_sizes_and_display_scales() {
    let mut state = Screen::default();
    for (w, h) in [
        MIN,
        (840, 660),
        (914, 744),
        (980, 710),
        IDEAL,
        (1280, 960),
        (1920, 1040),
    ] {
        for dpi in [96, 120, 144, 168, 192] {
            DPI.set(dpi);
            let layout = Layout::new(w, h);
            state.report.finished = Some(std::time::SystemTime::now());
            let mut seen = Vec::new();
            for i in (0..NAMES.len()).step_by(layout.page_size()) {
                seen.extend(layout.results(i));
            }
            assert_eq!(seen, (0..NAMES.len()).collect::<Vec<_>>());
            for (page, selected) in [
                (Page::Home, None),
                (Page::Home, Some(11)),
                (Page::Tools, None),
                (Page::Settings, None),
            ] {
                state.page = page;
                state.selected = selected;
                let all = layout.controls(&state);
                for (i, item) in all.iter().enumerate() {
                    let r = item.area.rect();
                    assert!(r.left >= 0 && r.top >= 0 && r.right <= px(w) && r.bottom <= px(h));
                    assert!(r.right > r.left && r.bottom - r.top >= px(20));
                    for other in &all[..i] {
                        let b = other.area.rect();
                        assert!(
                            r.left >= b.right
                                || r.right <= b.left
                                || r.bottom <= b.top
                                || r.top >= b.bottom,
                            "{} vs {}",
                            item.caption,
                            other.caption
                        );
                    }
                }
            }
        }
    }
    DPI.set(96);
}

fn render(s: &Screen, l: Layout, name: &str) {
    let w = px(l.w);
    let h = px(l.h);
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let mut memory = null_mut();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut memory, null_mut(), 0);
        assert!(!memory.is_null());
        let old = SelectObject(dc, bitmap);
        paint::background(dc, l, s);
        for item in l.controls(s) {
            let saved = SaveDC(dc);
            let r = item.area.rect();
            SetViewportOrgEx(dc, r.left, r.top, null_mut());
            let rc = RECT {
                left: 0,
                top: 0,
                right: r.right - r.left,
                bottom: r.bottom - r.top,
            };
            IntersectClipRect(dc, 0, 0, rc.right, rc.bottom);
            paint::button(
                dc,
                l,
                s,
                item.id,
                rc,
                if item.enabled { 0 } else { ODS_DISABLED },
                false,
            );
            RestoreDC(dc, saved);
        }
        GdiFlush();
        assert_ne!(GetPixel(dc, 0, 0), GetPixel(dc, w - 1, h - 1));
        assert_ne!(GetPixel(dc, px(26), px(42)), GetPixel(dc, 0, 0));
        if std::env::var_os("CLAUDE_HELP_RENDER_FIXTURES").is_some() {
            let bytes = std::slice::from_raw_parts(memory.cast::<u8>(), (w * h * 4) as usize);
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join(format!("{name}.bmp"));
            let mut out = fs::File::create(path).unwrap();
            out.write_all(b"BM").unwrap();
            for v in [
                bytes.len() as u32 + 54,
                0,
                54,
                40,
                w as u32,
                h as u32,
                0x00200001,
                0,
                bytes.len() as u32,
                0,
                0,
                0,
                0,
            ] {
                out.write_all(&v.to_le_bytes()).unwrap();
            }
            out.write_all(bytes).unwrap();
        }
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
}

#[test]
fn preview_offscreen_with_synthetic_profile() {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let store = Store::new(dir.path().join("Claude"));
    fs::create_dir(&store.live).unwrap();
    fs::write(store.live.join("example"), b"test").unwrap();
    let mut s = Screen::default();
    let mut v = store.inspect().unwrap();
    v.modified[0] = Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1798615500));
    s.state = Some((store, v));
    s.proxy = "Clash Verge".into();
    s.client_ready = true;
    s.guard.link = crate::audit::guard::Link::Online;
    s.target_info = "US   /   en-US".into();
    let l = Layout::new(IDEAL.0, IDEAL.1);
    render(&s, l, "home");
    s.report = Report::default();
    let details = [
        "clash-verge 运行中",
        "检测到在线虚拟网卡",
        "192.0.2.1 / US",
        "与上次一致",
        "Pacific Standard Time",
        "en-US",
        "6 张网卡全部关闭",
        "命中 198.18 假 IP 段",
        "STUN 无响应，未确认 UDP 出口",
        "计划任务运行中",
        "前 16 条含 13 个域名与 3 个端口",
        "zh-CN，期望 en 语系",
        "网络类型未确认 · 示例网络",
        "官网 200 / API 401 · 仅测试连接",
        "未配置信誉数据源",
        "未配置信誉数据源",
        "未配置信誉数据源",
        "未配置信誉数据源",
    ];
    for (i, r) in s.report.rows.iter_mut().enumerate() {
        r.detail = details[i].into();
        r.status = match i {
            8 | 11 | 12 | 14..=17 => Status::Warn,
            _ => Status::Pass,
        };
    }
    s.report.finished = Some(std::time::SystemTime::now());
    render(&s, l, "details");
    s.report.rows[6].status = Status::Fail;
    s.report.rows[6].detail = "6 张网卡中 1 张仍开启".into();
    render(&s, l, "accounts-locked");
    s.report.rows[6].status = Status::Pass;
    s.report.rows[6].detail = details[6].into();
    render(&s, Layout::new(MIN.0, MIN.1), "compact");
    s.result_anchor = 8;
    render(&s, l, "details-more");
    s.selected = Some(8);
    render(&s, l, "selected");
    render(&s, Layout::new(MIN.0, MIN.1), "selected-small");
    s.selected = None;
    s.page = Page::Settings;
    s.ip_seed = "192.0.2.1".into();
    s.ip_hint = "Clash Verge 全局 TUN · 末端节点候选，尚未确认".into();
    render(&s, l, "settings");
    s.binding = Some("192.0.2.1".parse().unwrap());
    s.guard.bound = s.binding;
    s.guard.observed = s.binding;
    s.ip_hint = "已保存 · 每 3 秒检查".into();
    render(&s, Layout::new(MIN.0, MIN.1), "settings-ip-small");
    s.page = Page::Tools;
    render(&s, l, "tools");
    render(&s, Layout::new(MIN.0, MIN.1), "tools-small");
    s.tool = WATCH;
    s.guard.link = crate::audit::guard::Link::NoTun;
    s.guard.observed = None;
    s.output = panel::details(&s.guard);
    render(&s, Layout::new(MIN.0, MIN.1), "guard-small");
}
