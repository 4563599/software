use super::*;
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::{
    Storage::FileSystem::FileTimeToLocalFileTime, System::Time::FileTimeToSystemTime,
};

const BASE: u32 = 0x0b1120;
const SIDE: u32 = 0x0f172a;
const CARD: u32 = 0x131e31;
const LINE: u32 = 0x2a3952;
const WHITE: u32 = 0xf4f7fb;
const MUTED: u32 = 0x9aa9bf;
const SOFT: u32 = 0x8093ae;
const BLUE: u32 = 0x60a5fa;
const SKY: u32 = 0x93c5fd;
const PRIMARY: u32 = 0x2563eb;
const AMBER: u32 = 0xfbbf24;
const GOOD: u32 = 0x53d5bc;
const BAD: u32 = 0xfb8996;
const HOVER_BG: u32 = 0x1d2c46;
const BADGE: u32 = 0x21324e;
const FACE: &str = "Microsoft YaHei UI";

fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}

pub(super) fn buffer(dest: HDC, rc: RECT, draw: impl FnOnce(HDC)) {
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    if w < 1 || h < 1 {
        return;
    }
    unsafe {
        let dc = CreateCompatibleDC(dest);
        let bitmap = CreateCompatibleBitmap(dest, w, h);
        if dc.is_null() || bitmap.is_null() {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !dc.is_null() {
                DeleteDC(dc);
            }
            draw(dest);
            return;
        }
        let old = SelectObject(dc, bitmap);
        draw(dc);
        BitBlt(dest, 0, 0, w, h, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
}

fn create_font(family: &str, size: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -px(size),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            wide(family).as_ptr(),
        )
    }
}

pub(super) fn detail_font() -> HFONT {
    create_font(FACE, 14, 400)
}

pub(super) fn detail_colors(dc: HDC) -> HBRUSH {
    unsafe {
        SetTextColor(dc, rgb(WHITE));
        SetBkColor(dc, rgb(CARD));
        SetDCBrushColor(dc, rgb(CARD));
        GetStockObject(DC_BRUSH)
    }
}

struct Canvas(HDC);
impl Canvas {
    fn box_at(&self, a: Area, fill: u32, border: u32, radius: i32) {
        let rc = a.rect();
        unsafe {
            let dc = self.0;
            let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
            let pen = SelectObject(dc, GetStockObject(DC_PEN));
            SetDCBrushColor(dc, rgb(fill));
            SetDCPenColor(dc, rgb(border));
            if radius == 0 {
                Rectangle(dc, rc.left, rc.top, rc.right, rc.bottom);
            } else {
                let d = px(radius * 2);
                RoundRect(dc, rc.left, rc.top, rc.right, rc.bottom, d, d);
            }
            SelectObject(dc, brush);
            SelectObject(dc, pen);
        }
    }
    fn bg(&self, a: Area, color: u32) {
        self.box_at(a, color, color, 0);
    }
    fn card(&self, a: Area) {
        self.box_at(a, CARD, LINE, 8);
    }
    fn tile(&self, a: Area, fill: u32) {
        self.box_at(a, fill, fill, 7);
    }
    fn typeface(&self, a: Area, v: &str, style: (&str, i32, i32), ink: u32, flags: u32) {
        let (family, size, weight) = style;
        if v.is_empty() || a.2 <= 0 || a.3 <= 0 {
            return;
        }
        unsafe {
            let dc = self.0;
            let font = create_font(family, size, weight);
            let prior = SelectObject(dc, font);
            SetTextColor(dc, rgb(ink));
            SetBkMode(dc, TRANSPARENT as i32);
            DrawTextW(
                dc,
                wide(v).as_ptr(),
                -1,
                &mut a.rect(),
                flags | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(dc, prior);
            DeleteObject(font);
        }
    }
    fn text(&self, a: Area, v: &str, size: i32, ink: u32, bold: bool, align: u32) {
        let family = if v.is_ascii() { "Segoe UI" } else { FACE };
        self.typeface(
            a,
            v,
            (family, size, if bold { 650 } else { 400 }),
            ink,
            align | DT_SINGLELINE | DT_VCENTER,
        );
    }
    fn icon(&self, a: Area, code: &str, size: i32, ink: u32) {
        self.typeface(
            a,
            code,
            ("Segoe MDL2 Assets", size, 400),
            ink,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    }
    fn dot(&self, x: i32, y: i32, c: u32) {
        self.box_at(Area(x, y - 3, 7, 7), c, c, 4);
    }
}

pub(super) fn status(s: Status) -> (&'static str, u32) {
    match s {
        Status::Waiting => ("待检查", SOFT),
        Status::Pass => ("通过", GOOD),
        Status::Warn => ("警告", AMBER),
        Status::Fail => ("失败", BAD),
        Status::Skip => ("跳过", MUTED),
    }
}

pub(super) fn date(time: SystemTime) -> Option<String> {
    let ticks = u64::try_from(time.duration_since(UNIX_EPOCH).ok()?.as_nanos() / 100)
        .ok()?
        .checked_add(116444736000000000)?;
    let utc = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut local = FILETIME::default();
    let mut dt = SYSTEMTIME::default();
    unsafe {
        if FileTimeToLocalFileTime(&utc, &mut local) == 0
            || FileTimeToSystemTime(&local, &mut dt) == 0
        {
            return None;
        }
    }
    Some(format!(
        "{}-{:02}-{:02}  {:02}:{:02}",
        dt.wYear, dt.wMonth, dt.wDay, dt.wHour, dt.wMinute
    ))
}

pub(super) fn background(dc: HDC, l: Layout, s: &Screen) {
    let p = Canvas(dc);
    p.bg(Area(0, 0, l.w + 1, l.h + 1), BASE);
    p.bg(Area(0, 0, l.side - 1, l.h + 1), SIDE);
    p.bg(Area(l.side - 1, 0, 1, l.h), 0x22304a);
    let compact = l.side < 100;
    let bx = if compact { 17 } else { 20 };
    let logo = Area(bx, 26, 42, 42);
    if unsafe {
        DrawIconEx(
            dc,
            px(logo.0),
            px(logo.1),
            app_icon(),
            px(logo.2),
            px(logo.3),
            0,
            null_mut(),
            DI_NORMAL,
        )
    } == 0
    {
        p.tile(logo, 0xa84434);
        p.text(logo, "C", 18, WHITE, true, DT_CENTER);
    }
    use crate::audit::guard::Link;
    let guard = match s.guard.link {
        Link::Starting | Link::Unverified => Status::Waiting,
        Link::Online => Status::Pass,
        _ => Status::Fail,
    };
    let label = if s.guard.failed != 0 {
        "未全部结束"
    } else {
        s.guard.link.label()
    };
    let tone = status(guard).1;
    if !compact {
        p.text(
            Area(73, 24, l.side - 78, 24),
            "claude 助手",
            if l.side > 200 { 16 } else { 14 },
            WHITE,
            true,
            DT_LEFT,
        );
        p.text(
            Area(73, 48, l.side - 78, 19),
            if l.side > 200 {
                "Windows · 账号安全中心"
            } else {
                "Windows · Rust"
            },
            11,
            MUTED,
            false,
            DT_LEFT,
        );
        let card = Area(14, l.h - 114, l.side - 28, 92);
        p.box_at(card, 0x122438, 0x24415e, 8);
        p.icon(Area(26, card.1 + 13, 20, 22), "\u{ea18}", 16, SKY);
        p.text(
            Area(51, card.1 + 13, l.side - 68, 22),
            "网络守护",
            13,
            WHITE,
            true,
            DT_LEFT,
        );
        p.text(
            Area(28, card.1 + 38, l.side - 53, 19),
            if s.guard.bound.is_some() {
                "每 3 秒 · 出口 IP"
            } else {
                "每 3 秒 · 断线关闭"
            },
            12,
            MUTED,
            false,
            DT_LEFT,
        );
        p.dot(
            29,
            card.1 + 70,
            if guard == Status::Waiting {
                AMBER
            } else {
                tone
            },
        );
        p.text(
            Area(43, card.1 + 59, l.side - 64, 22),
            label,
            12,
            if guard == Status::Waiting {
                AMBER
            } else {
                tone
            },
            false,
            DT_LEFT,
        );
    } else {
        p.icon(Area(12, l.h - 70, 52, 44), "\u{ea18}", 22, tone);
    }
    let (kicker, title, subtitle) = match s.page {
        Page::Home => ("ACCOUNT & ENVIRONMENT", "账号与环境", "当前账号"),
        Page::Tools => ("MAINTENANCE", "维护工具", "本机诊断与历史记录"),
        Page::Settings => ("CHECK SETTINGS", "检查设置", "10 项可选检测"),
    };
    let x = l.x;
    let y = if l.tight { 12 } else { 22 };
    p.text(Area(x, y, 265, 16), kicker, 11, BLUE, true, DT_LEFT);
    p.text(
        Area(x, y + 17, 190, if l.tight { 34 } else { 39 }),
        title,
        if l.tight { 22 } else { 26 },
        WHITE,
        true,
        DT_LEFT,
    );
    let (x2, y2) = if l.tight {
        (x + 136, y + 26)
    } else {
        (x, y + 58)
    };
    p.text(Area(x2, y2, 175, 19), subtitle, 12, MUTED, false, DT_LEFT);
    if s.page == Page::Home {
        let current = s.view().and_then(|v| v.current).map_or("?", Slot::label);
        p.text(Area(x2 + 57, y2, 40, 19), current, 15, SKY, true, DT_LEFT);
        dashboard(&p, l, s);
    } else if s.page == Page::Settings {
        let a = l.option_box();
        p.card(a);
        p.text(
            Area(a.0 + 18, a.1 + 8, a.2 - 160, 32),
            "可选检测项",
            16,
            WHITE,
            true,
            DT_LEFT,
        );
        for offset in [182, 102] {
            p.bg(Area(a.0 + 16, a.end() - offset, a.2 - 32, 1), LINE);
        }
        p.text(
            Area(a.0 + 16, a.end() - 94, 116, 30),
            "出口 IP 守护",
            15,
            WHITE,
            true,
            DT_LEFT,
        );
        let bound = s
            .binding
            .map_or_else(|| "未绑定".to_string(), |ip| format!("已绑定 {ip}"));
        let measured = if s.binding.is_some() && s.binding == s.guard.bound {
            match s.guard.observed {
                Some(ip) => format!("实测 {ip}"),
                None if s.guard.ip_delegated => "另一实例核对中".into(),
                None => "实测未确认".into(),
            }
        } else {
            String::new()
        };
        p.text(
            Area(a.0 + 134, a.end() - 94, a.2 - 150, 30),
            &format!("{bound}    {measured}    {}", s.ip_hint),
            12,
            if s.guard.link == Link::IpMismatch {
                BAD
            } else {
                SKY
            },
            false,
            DT_LEFT,
        );
        p.box_at(
            Area(a.0 + 16, a.end() - 54, a.2 - 353, 36),
            CARD,
            0x496789,
            5,
        );
        if a.end() + 44 < l.h {
            p.text(
                Area(a.0, a.end() + 10, a.2, 28),
                "8 项关键检查始终启用",
                13,
                MUTED,
                false,
                DT_LEFT,
            );
        }
    } else {
        let a = l.tool_box();
        p.card(a);
        let title = match s.tool {
            CHECK => "本机检查",
            HISTORY => "原版记录",
            EXPORT => "导出诊断",
            DEVICE => "设备体检",
            CLI => "CLI 体检",
            CLIENT => "代理客户端",
            PROXY => "代理诊断",
            REGION => "识别地区",
            WATCH => "网络守护",
            BACKUP | RESTORE => "加密设置快照",
            UPDATE => "原版更新",
            _ => "当前环境",
        };
        p.text(
            Area(a.0 + 20, a.1 + 12, a.2 - 40, 27),
            title,
            16,
            WHITE,
            true,
            DT_LEFT,
        );
        p.bg(Area(a.0 + 20, a.1 + 50, a.2 - 40, 1), LINE);
        if s.output.is_empty() {
            let current = s
                .view()
                .and_then(|v| v.current)
                .map_or("未读取", Slot::label);
            let time = s
                .report
                .finished
                .and_then(date)
                .unwrap_or_else(|| "尚未检测".to_string());
            let summary = s.report.summary();
            let rows = [
                ("当前账号", current),
                ("代理客户端", &s.proxy),
                ("检测目标", &s.target_info),
                ("环境检查", &summary),
                ("检查时间", &time),
                ("网络守护", label),
            ];
            let step = (a.3 - 68) / rows.len() as i32;
            for (i, (key, value)) in rows.into_iter().enumerate() {
                let y = a.1 + 54 + i as i32 * step;
                p.text(Area(a.0 + 20, y, 160, step), key, 14, MUTED, false, DT_LEFT);
                p.text(
                    Area(a.0 + 186, y, a.2 - 210, step),
                    value,
                    14,
                    WHITE,
                    true,
                    DT_RIGHT,
                );
                if i + 1 < rows.len() {
                    p.bg(Area(a.0 + 20, y + step - 1, a.2 - 40, 1), 0x223049);
                }
            }
        } else {
            let body = if s.tool == CHECK {
                s.output
                    .split_once("\n\n")
                    .map_or(s.output.as_str(), |v| v.1)
            } else {
                &s.output
            };
            p.typeface(
                Area(a.0 + 20, a.1 + 69, a.2 - 40, a.3 - 82),
                body,
                (FACE, 14, 400),
                0xd0dcee,
                DT_WORDBREAK,
            );
        }
    }
}

fn dashboard(p: &Canvas, l: Layout, s: &Screen) {
    let a = l.status;
    p.card(a);
    let r = &s.report;
    let (state, c, fill, icon) = if s.switching() && s.repairing() {
        ("启动中", SKY, 0x1d3559, "\u{e895}")
    } else if s.repairing() {
        ("修复中", SKY, 0x1d3559, "\u{e90f}")
    } else if s.busy() {
        ("检测中", SKY, 0x1d3559, "\u{e895}")
    } else if r.finished.is_none() {
        ("等待检查", AMBER, 0x403424, "\u{e823}")
    } else if !r.ready() {
        ("未通过", BAD, 0x432334, "\u{e7ba}")
    } else if !s.accounts_ready() {
        ("暂不可用", AMBER, 0x403424, "\u{e72e}")
    } else if r.count(Status::Warn) > 0 {
        ("有警告", AMBER, 0x403424, "\u{e7ba}")
    } else {
        ("已通过", GOOD, 0x153b41, "\u{e73e}")
    };
    let pad = if l.tight { 14 } else { 18 };
    let mark = Area(a.0 + pad, a.1 + (a.3 - 44) / 2, 44, 44);
    p.tile(mark, fill);
    p.icon(mark, icon, 22, c);
    let tag = Area(a.right() - pad - 75, a.1 + a.3 / 2 - 14, 75, 28);
    p.box_at(tag, fill, fill, 14);
    p.text(tag, state, 12, c, true, DT_CENTER);
    let x = mark.right() + 13;
    let available = tag.0 - x - 6;
    p.text(
        Area(x, a.1 + a.3 / 2 - 25, available, 26),
        "环境安全状态",
        16,
        WHITE,
        true,
        DT_LEFT,
    );
    let caption = if s.busy() {
        r.summary()
    } else if r.finished.is_some() {
        format!(
            "通过 {}   警告 {}   失败 {}",
            r.count(Status::Pass),
            r.count(Status::Warn),
            r.count(Status::Fail)
        )
    } else {
        "18 项检查 · 8 项关键检查".to_owned()
    };
    p.text(
        Area(x, a.1 + a.3 / 2 + 4, available, 22),
        &caption,
        12,
        MUTED,
        false,
        DT_LEFT,
    );
    let a = l.proxy;
    p.card(a);
    let py = a.1 + a.3 / 2;
    p.text(
        Area(a.0 + pad, py - 29, a.2 - 2 * pad, 20),
        "代理客户端",
        12,
        MUTED,
        true,
        DT_LEFT,
    );
    p.icon(Area(a.0 + pad, py - 3, 20, 30), "\u{e774}", 17, BLUE);
    p.text(
        Area(a.0 + pad + 27, py - 3, a.2 - 2 * pad - 27, 30),
        &s.proxy,
        16,
        WHITE,
        true,
        DT_LEFT,
    );
    if a.2 > 284 {
        p.text(
            Area(a.right() - pad - 101, py - 3, 101, 30),
            &s.target_info,
            12,
            MUTED,
            false,
            DT_RIGHT,
        );
    }
    let sec = l.accounts.1 - if l.tight { 33 } else { 41 };
    p.text(
        Area(l.x, sec, 200, 26),
        "账号快照",
        16,
        WHITE,
        true,
        DT_LEFT,
    );
    let kind = match &s.state {
        Some((store, _)) if store.live.ends_with("Claude") => "Windows 传统版",
        Some(_) => "Windows 商店版",
        None => "Windows 桌面版",
    };
    let alert = s.show_results().then(|| s.alert()).flatten();
    p.text(
        Area(l.x + 108, sec, l.width - 108, 26),
        alert
            .as_deref()
            .unwrap_or(&format!("{kind}   /   本地资料")),
        12,
        if alert.is_some() { AMBER } else { MUTED },
        false,
        DT_RIGHT,
    );

    let a = l.checks;
    p.card(a);
    let y = a.1 + if l.tight { 6 } else { 12 };
    p.text(
        Area(a.0 + 16, y, 140, 25),
        "环境检查",
        16,
        WHITE,
        true,
        DT_LEFT,
    );
    p.text(
        Area(a.right() - 160, y, 144, 25),
        "全部 18 项",
        12,
        MUTED,
        false,
        DT_RIGHT,
    );
    p.bg(
        Area(
            a.0 + a.2 / 2,
            a.1 + if l.tight { 41 } else { 50 },
            1,
            a.3 - if l.tight { 58 } else { 67 },
        ),
        0x233149,
    );
    let a = l.tools;
    p.card(a);
    p.text(
        Area(a.0 + 16, a.1 + if l.tight { 8 } else { 13 }, a.2 - 32, 24),
        "维护工具",
        15,
        WHITE,
        true,
        DT_LEFT,
    );
    results(p, l, s);
}

fn results(p: &Canvas, l: Layout, s: &Screen) {
    let a = l.recent;
    p.card(a);
    let header = |x, w| Area(a.0 + x, a.1 + 2, w, 36);
    p.bg(Area(a.0 + 14, a.1 + 38, a.2 - 28, 1), LINE);
    if let Some(i) = s.selected {
        let (label, tone) = status(s.report.rows[i].status);
        let kind = if OPTIONAL.contains(&i) {
            "可选"
        } else {
            "关键"
        };
        p.text(header(41, a.2 - 139), NAMES[i], 15, WHITE, true, DT_LEFT);
        p.text(header(a.2 - 96, 32), kind, 12, MUTED, false, DT_RIGHT);
        p.text(header(a.2 - 60, 46), label, 13, tone, true, DT_RIGHT);
        return;
    }
    p.text(header(14, 68), "检测明细", 15, WHITE, true, DT_LEFT);
    if !s.show_results() {
        p.text(header(a.2 - 94, 80), "尚未检测", 12, SOFT, false, DT_RIGHT);
        p.typeface(
            Area(a.0 + 14, a.1 + 49, a.2 - 28, a.3 - 59),
            &s.recent(),
            (FACE, 13, 400),
            if s.problem.is_some() { AMBER } else { SKY },
            DT_WORDBREAK,
        );
        return;
    }
    let size = l.page_size();
    let pages = NAMES.len().div_ceil(size);
    let end = if pages > 1 {
        let page = s.result_anchor / size + 1;
        p.text(
            header(a.2 - 110, 37),
            &format!("{page} / {pages}"),
            12,
            MUTED,
            false,
            DT_CENTER,
        );
        a.2 - 115
    } else {
        a.2 - 14
    };
    if let Some(stamp) = s.report.finished.and_then(date) {
        let stamp = if end >= 204 {
            &stamp
        } else {
            stamp.split_whitespace().last().unwrap_or_default()
        };
        p.text(header(86, end - 86), stamp, 12, SOFT, false, DT_LEFT);
    }
}

pub(super) fn button(dc: HDC, l: Layout, s: &Screen, id: usize, rc: RECT, state: u32, hot: bool) {
    let p = Canvas(dc);
    let a = Area(0, 0, logical(rc.right), logical(rc.bottom));
    let disabled = state & ODS_DISABLED != 0;
    let hover = hot && !disabled;
    let focus = state & ODS_FOCUS != 0;
    let pressed = state & ODS_SELECTED != 0;
    let highlight = if pressed { 0x183a70 } else { HOVER_BG };
    let a_color = if disabled {
        SOFT
    } else if hover {
        WHITE
    } else {
        SKY
    };
    let edge = if hover { BLUE } else { LINE };
    let is_result = (RESULT..RESULT + NAMES.len()).contains(&id);
    let inside = matches!(id, IP_READ | IP_BIND | IP_CLEAR | IP_EDIT)
        || s.page == Page::Home
            && (is_result || matches!(id, CHECK | HISTORY | PREVIOUS | NEXT | BACK | DETAIL_TEXT))
        || (id >= FIRST || matches!(id, DEFAULTS | DOWNGRADE));
    let bg = if matches!(id, HOME | TOOLS | SETTINGS) {
        SIDE
    } else if inside {
        CARD
    } else {
        BASE
    };
    p.bg(Area(0, 0, a.2 + 2, a.3 + 2), bg);
    match id {
        HOME | TOOLS | SETTINGS => {
            let active = s.nav() == id;
            let (glyph, label) = match id {
                HOME => ("\u{e716}", "账号与环境"),
                TOOLS => ("\u{e90f}", "维护工具"),
                _ => ("\u{e713}", "检查设置"),
            };
            if active || hover {
                p.tile(a, if active { HOVER_BG } else { 0x162238 });
            }
            if active {
                p.box_at(Area(0, 8, 3, a.3 - 16), BLUE, BLUE, 2);
            }
            let compact = l.side < 100;
            let ink = if active || hover { WHITE } else { MUTED };
            if compact {
                p.icon(
                    Area(0, 3, a.2, 20),
                    glyph,
                    16,
                    if active { BLUE } else { MUTED },
                );
                p.text(
                    Area(0, 23, a.2, 18),
                    match id {
                        HOME => "账号",
                        TOOLS => "工具",
                        _ => "设置",
                    },
                    11,
                    ink,
                    active,
                    DT_CENTER,
                );
            } else {
                p.icon(
                    Area(14, 0, 20, a.3),
                    glyph,
                    18,
                    if active { BLUE } else { MUTED },
                );
                p.text(Area(46, 0, a.2 - 52, a.3), label, 14, ink, active, DT_LEFT);
            }
        }
        n if (SLOT..SLOT + 4).contains(&n) => {
            let slot = Slot::all()[id - SLOT];
            let view = s.view();
            let selected = view.is_some_and(|v| v.current == Some(slot));
            let color = if disabled {
                CARD
            } else if selected {
                0x142b4c
            } else if hover {
                highlight
            } else {
                CARD
            };
            p.box_at(
                a,
                color,
                if selected && !disabled {
                    0x418dff
                } else {
                    edge
                },
                8,
            );
            let pad = if l.tight { 11 } else { 15 };
            let d = if l.tight { 27 } else { 33 };
            let mark = Area(pad, pad, d, d);
            p.tile(
                mark,
                if selected && !disabled {
                    PRIMARY
                } else {
                    BADGE
                },
            );
            p.text(
                mark,
                slot.label(),
                16,
                if disabled {
                    MUTED
                } else if selected {
                    WHITE
                } else {
                    0xc8d7ee
                },
                true,
                DT_CENTER,
            );
            if disabled {
                p.icon(Area(a.2 - pad - 20, pad, 20, d), "\u{e72e}", 14, SOFT);
            } else if selected && l.tight && a.2 < 174 {
                p.icon(Area(a.2 - pad - 20, pad, 20, d), "\u{e73e}", 15, SKY);
            } else if selected {
                let tag = Area(a.2 - pad - 48, pad + (d - 21) / 2, 48, 21);
                p.box_at(tag, 0x203f68, 0x203f68, 10);
                p.text(tag, "当前", 11, SKY, true, DT_CENTER);
            } else if !disabled {
                p.icon(
                    Area(a.2 - pad - 20, pad, 20, d),
                    "\u{e76c}",
                    12,
                    if hover { BLUE } else { SOFT },
                );
            }
            let x = if l.tight { mark.right() + 7 } else { pad };
            let y = if l.tight { pad + 2 } else { 59 };
            p.text(
                Area(x, y, 76, 23),
                &format!("账号 {}", slot.label()),
                15,
                if !disabled {
                    WHITE
                } else if selected {
                    SKY
                } else {
                    MUTED
                },
                true,
                DT_LEFT,
            );
            let modified = view.and_then(|v| v.modified[id - SLOT]).and_then(date);
            let detail = match (view, modified) {
                (None, _) => "未读取".to_string(),
                (Some(_), Some(ts)) => ts,
                (Some(_), None) => "未初始化".into(),
            };
            p.text(
                Area(pad, a.3 - if l.tight { 34 } else { 38 }, a.2 - 2 * pad, 21),
                &detail,
                12,
                if selected { SKY } else { MUTED },
                false,
                DT_LEFT,
            );
        }
        IP_EDIT => {
            p.text(a, &s.ip_seed, 14, WHITE, false, DT_LEFT);
        }
        PREVIOUS | NEXT | BACK => {
            let glyph = match id {
                BACK => "\u{e72b}",
                PREVIOUS => "\u{e76b}",
                _ => "\u{e76c}",
            };
            if hover {
                p.tile(a, highlight);
            }
            p.icon(
                a,
                glyph,
                if id == BACK { 16 } else { 12 },
                if disabled { 0x52637e } else { a_color },
            );
        }
        #[cfg(test)]
        DETAIL_TEXT => {
            // Offscreen fixtures have no native, selectable EDIT child.
            if let Some(i) = s.selected {
                p.typeface(a, s.result_text(i), (FACE, 14, 400), WHITE, DT_WORDBREAK);
            }
        }
        _ if is_result => {
            let i = id - RESULT;
            let row = &s.report.rows[i];
            let (label, tint) = status(row.status);
            if hover {
                p.tile(a, highlight);
            }
            let ink = match row.status {
                Status::Fail | Status::Warn => tint,
                Status::Waiting | Status::Skip => MUTED,
                Status::Pass => WHITE,
            };
            p.text(Area(6, 0, 69, a.3), NAMES[i], 12, MUTED, false, DT_LEFT);
            let width = if row.status == Status::Waiting {
                40
            } else {
                28
            };
            p.text(
                Area(79, 0, a.2 - 91 - width, a.3),
                s.result_text(i).lines().next().unwrap_or_default(),
                12,
                ink,
                false,
                DT_LEFT,
            );
            p.text(
                Area(a.2 - width - 6, 0, width, a.3),
                label,
                12,
                tint,
                false,
                DT_RIGHT,
            );
        }
        n if n >= FIRST && s.page == Page::Home => {
            let i = n - FIRST;
            let row = &s.report.rows[i];
            let (label, tint) = status(row.status);
            if s.selected == Some(i) {
                p.tile(a, 0x183a70);
            } else if hover {
                p.tile(a, highlight);
            } else if i % 9 != 8 {
                p.bg(Area(5, a.3 - 1, a.2 - 10, 1), 0x223049);
            }
            p.dot(6, a.3 / 2, tint);
            p.text(
                Area(21, 0, a.2 - 71, a.3),
                NAMES[i],
                13,
                if hover { WHITE } else { 0xd3deee },
                false,
                DT_LEFT,
            );
            p.text(Area(a.2 - 49, 0, 43, a.3), label, 12, tint, false, DT_RIGHT);
        }
        n if n >= FIRST || matches!(n, DOWNGRADE | LOGGING) => {
            let enabled = s.enabled(id);
            p.tile(a, if hover { highlight } else { 0x16243b });
            let label = if id == LOGGING {
                "记录最近检测状态"
            } else if id == DOWNGRADE {
                "非关键项失败降为警告"
            } else {
                NAMES[id - FIRST]
            };
            p.text(Area(15, 0, a.2 - 90, a.3), label, 14, WHITE, false, DT_LEFT);
            let sw = Area(a.2 - 57, a.3 / 2 - 11, 41, 22);
            let fill = if enabled { PRIMARY } else { 0x41516b };
            p.box_at(sw, fill, fill, 11);
            let knob = Area(sw.0 + if enabled { 22 } else { 3 }, sw.1 + 3, 16, 16);
            p.box_at(knob, WHITE, WHITE, 8);
        }
        CHECK | HISTORY | EXPORT | CLIENT | DEVICE | CLI | PROXY | REGION | WATCH | BACKUP
        | RESTORE | UPDATE => {
            let (glyph, label) = match id {
                CHECK => ("\u{e7f4}", "本机检查"),
                EXPORT => ("\u{e74e}", "导出诊断"),
                CLIENT => ("\u{e774}", "代理客户端"),
                DEVICE => ("\u{e7f8}", "设备体检"),
                CLI => ("\u{e756}", "CLI 体检"),
                PROXY => ("\u{e9d9}", "代理诊断"),
                REGION => ("\u{e707}", "识别地区"),
                WATCH => ("\u{ea18}", "网络守护"),
                BACKUP => ("\u{e72e}", "备份设置"),
                RESTORE => ("\u{e777}", "还原设置"),
                UPDATE => ("\u{e895}", "检查更新"),
                _ => ("\u{e81c}", "原版记录"),
            };
            let active = s.page == Page::Tools && s.tool == id;
            p.box_at(
                a,
                if hover || active { highlight } else { 0x19273e },
                if active { BLUE } else { edge },
                7,
            );
            p.icon(Area(12, 0, 21, a.3), glyph, 16, a_color);
            p.text(
                Area(43, 0, a.2 - 75, a.3),
                label,
                14,
                if disabled { SOFT } else { WHITE },
                false,
                DT_LEFT,
            );
            p.icon(Area(a.2 - 29, 0, 20, a.3), "\u{e76c}", 11, MUTED);
        }
        _ => {
            let (glyph, label) = match id {
                FIX => ("\u{e90f}", "一键修复"),
                START if s.switching() => ("\u{e895}", "切换中"),
                START if s.repairing() => ("\u{e895}", "修复中"),
                START if s.busy() => ("\u{e895}", "检测中"),
                START if s.report.finished.is_some() => ("\u{e72c}", "重新检测"),
                START => ("\u{ea18}", "开始检测"),
                REFRESH => ("\u{e72c}", "刷新状态"),
                RECOVER => ("\u{e7a7}", "恢复上次切换"),
                SAVE => ("\u{e74e}", "保存设置"),
                DEFAULTS => ("", "恢复默认"),
                IP_BIND if s.binding.is_some() => ("", "确认修改"),
                IP_BIND => ("", "确认绑定"),
                IP_CLEAR => ("", "解除绑定"),
                IP_READ => ("\u{e72c}", "读取代理"),
                CANCEL => ("", "取消"),
                _ => ("", ""),
            };
            let accent = matches!(id, START | SAVE | IP_BIND);
            let fill = if pressed {
                0x183563
            } else if accent && !disabled {
                if hover { 0x3676f3 } else { PRIMARY }
            } else if hover {
                highlight
            } else {
                0x162238
            };
            p.box_at(
                a,
                fill,
                if accent && !disabled { 0x3b82f6 } else { edge },
                8,
            );
            let tint = if disabled { SOFT } else { WHITE };
            if glyph.is_empty() {
                p.text(a, label, 13, tint, true, DT_CENTER);
            } else {
                let off = (a.2 - label.chars().count() as i32 * 14 - 23) / 2;
                p.icon(Area(off, 0, 16, a.3), glyph, 15, tint);
                p.text(
                    Area(off + 23, 0, a.2 - off - 24, a.3),
                    label,
                    14,
                    tint,
                    true,
                    DT_LEFT,
                );
            }
        }
    }
    if focus {
        let focus = a.inset(4).rect();
        unsafe {
            DrawFocusRect(dc, &focus);
        }
    }
}
