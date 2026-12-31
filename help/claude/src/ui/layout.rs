use super::*;

#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Area(pub i32, pub i32, pub i32, pub i32);
impl Area {
    pub fn rect(self) -> RECT {
        let Self(x, y, w, h) = self;
        RECT {
            left: px(x),
            top: px(y),
            right: px(x + w),
            bottom: px(y + h),
        }
    }
    pub fn end(self) -> i32 {
        self.1 + self.3
    }
    pub fn right(self) -> i32 {
        self.0 + self.2
    }
    pub fn inset(self, n: i32) -> Self {
        Self(self.0 + n, self.1 + n, self.2 - 2 * n, self.3 - 2 * n)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub w: i32,
    pub h: i32,
    pub side: i32,
    pub margin: i32,
    pub x: i32,
    pub width: i32,
    pub tight: bool,
    pub status: Area,
    pub proxy: Area,
    pub accounts: Area,
    pub checks: Area,
    pub tools: Area,
    pub recent: Area,
}
pub(super) struct Control {
    pub id: usize,
    pub area: Area,
    pub caption: String,
    pub enabled: bool,
}

impl Layout {
    pub fn new(w: i32, h: i32) -> Self {
        let tight = h < 744;
        let side = if w >= 1040 {
            224
        } else if w >= 914 {
            186
        } else {
            76
        };
        let margin = if w >= 1000 && !tight { 28 } else { 16 };
        let x = side + margin;
        let width = w - x - margin;
        let gap = if tight { 12 } else { 16 };
        let left = (width - gap) * 60 / 100;
        let right = width - gap - left;
        let top = if tight { 79 } else { 112 };
        let status = Area(x, top, left, if tight { 76 } else { 102 });
        let proxy = Area(x + left + gap, top, right, status.3);
        let accounts = Area(
            x,
            status.end() + if tight { 38 } else { 52 },
            width,
            if tight { 84 } else { 122 },
        );
        let y = accounts.end() + if tight { 14 } else { 22 };
        let checks = Area(x, y, left, h - margin - y);
        let tools = Area(proxy.0, y, right, if tight { 123 } else { 154 });
        let recent = Area(
            proxy.0,
            tools.end() + gap,
            right,
            checks.end() - tools.end() - gap,
        );
        Self {
            w,
            h,
            side,
            margin,
            x,
            width,
            tight,
            status,
            proxy,
            accounts,
            checks,
            tools,
            recent,
        }
    }

    pub fn header_y(self) -> i32 {
        (self.status.1 - 38) / 2
    }
    pub fn option_box(self) -> Area {
        Area(
            self.x,
            self.status.1,
            self.width,
            (self.h - self.margin - self.status.1).min(586),
        )
    }
    pub fn tool_box(self) -> Area {
        Area(
            self.x,
            self.status.1 + 164,
            self.width,
            (self.h - self.margin - self.status.1 - 164).min(510),
        )
    }
    pub fn page_size(self) -> usize {
        ((self.recent.3 - 46) / 24).clamp(1, NAMES.len() as i32) as usize
    }
    pub fn results(self, anchor: usize) -> std::ops::Range<usize> {
        let size = self.page_size();
        let start = (anchor / size) * size;
        start..(start + size).min(NAMES.len())
    }
    pub fn controls(self, s: &Screen) -> Vec<Control> {
        let mut items = Vec::new();
        let mut add = |id, area, caption: &str, enabled| {
            items.push(Control {
                id,
                area,
                caption: caption.to_string(),
                enabled,
            });
        };
        let busy = s.busy();
        let pad = if self.side < 100 { 12 } else { 16 };
        for (i, (id, caption)) in [
            (HOME, "账号与环境"),
            (TOOLS, "维护工具"),
            (SETTINGS, "检查设置"),
        ]
        .into_iter()
        .enumerate()
        {
            add(
                id,
                Area(pad, 98 + i as i32 * 52, self.side - pad * 2, 44),
                caption,
                !busy,
            );
        }
        let end = self.w - self.margin;
        let y = self.header_y();
        let view = s.view();
        let recovery = view.is_some_and(|v| v.recovery);
        match s.page {
            Page::Home => {
                add(
                    FIX,
                    Area(end - if recovery { 378 } else { 368 }, y, 112, 38),
                    "一键修复",
                    !busy && !recovery,
                );
                add(
                    REFRESH,
                    Area(end - if recovery { 256 } else { 246 }, y, 112, 38),
                    "刷新状态",
                    !busy,
                );
                if recovery {
                    add(
                        RECOVER,
                        Area(end - 134, y, 134, 38),
                        "恢复上次切换",
                        !busy && s.problem.is_none(),
                    );
                } else {
                    add(
                        START,
                        Area(end - 124, y, 124, 38),
                        if s.switching() {
                            "切换中"
                        } else if s.repairing() {
                            "修复中"
                        } else if busy {
                            "检测中"
                        } else if s.report.finished.is_some() {
                            "重新检测"
                        } else {
                            "开始检测"
                        },
                        !busy,
                    );
                }
                let gap = if self.width > 730 { 12 } else { 8 };
                let stride = self.width + gap;
                let can_switch = s.accounts_ready();
                for slot in Slot::all() {
                    let i = slot as i32;
                    let active = view.is_some_and(|v| v.current == Some(slot));
                    let a = Area(
                        self.x + i * stride / 4,
                        self.accounts.1,
                        (i + 1) * stride / 4 - i * stride / 4 - gap,
                        self.accounts.3,
                    );
                    let name = if active {
                        "打开当前账号"
                    } else {
                        "切换并打开账号"
                    };
                    add(
                        SLOT + slot as usize,
                        a,
                        &format!("{name} {}", slot.label()),
                        can_switch,
                    );
                }
                let a = self.checks;
                let start = a.1 + if self.tight { 36 } else { 45 };
                let rows = a.end() - start - 10;
                let col = a.2 / 2;
                for (i, name) in NAMES.iter().enumerate() {
                    let n = i as i32 % 9;
                    let row = Area(
                        a.0 + 10 + (i / 9) as i32 * col,
                        start + n * rows / 9,
                        col - 20,
                        (n + 1) * rows / 9 - n * rows / 9,
                    );
                    add(
                        FIRST + i,
                        row,
                        &format!("{name} · {}", paint::status(s.report.rows[i].status).0),
                        !busy || !s.switching(),
                    );
                }
                let a = self.recent;
                let browse = !s.switching();
                if let Some(i) = s.selected {
                    add(BACK, Area(a.0 + 8, a.1 + 6, 28, 28), "返回检测明细", browse);
                    add(
                        DETAIL_TEXT,
                        Area(a.0 + 14, a.1 + 49, a.2 - 26, a.3 - 59),
                        &s.result_text(i).replace("\r\n", "\n").replace('\n', "\r\n"),
                        true,
                    );
                } else if s.show_results() {
                    let range = self.results(s.result_anchor);
                    if self.page_size() < NAMES.len() {
                        add(
                            PREVIOUS,
                            Area(a.right() - 68, a.1 + 6, 28, 28),
                            "上一页",
                            browse && range.start > 0,
                        );
                        add(
                            NEXT,
                            Area(a.right() - 38, a.1 + 6, 28, 28),
                            "下一页",
                            browse && range.end < NAMES.len(),
                        );
                    }
                    let height = ((a.3 - 46) / self.page_size() as i32).min(36);
                    for (n, i) in range.enumerate() {
                        let label = paint::status(s.report.rows[i].status).0;
                        add(
                            RESULT + i,
                            Area(a.0 + 8, a.1 + 40 + n as i32 * height, a.2 - 16, height),
                            &format!("{} · {label} · {}", NAMES[i], s.result_text(i)),
                            browse,
                        );
                    }
                }
                let a = self.tools;
                let row = if self.tight { 34 } else { 42 };
                for (i, (id, txt)) in [(CHECK, "本机检查"), (HISTORY, "原版记录")]
                    .into_iter()
                    .enumerate()
                {
                    add(
                        id,
                        Area(
                            a.0 + 14,
                            a.end() - 12 - (2 - i as i32) * (row + 4),
                            a.2 - 28,
                            row,
                        ),
                        txt,
                        !busy,
                    );
                }
            }
            Page::Tools => {
                add(REFRESH, Area(end - 112, y, 112, 38), "刷新状态", !busy);
                for (i, (id, name)) in [
                    (CHECK, "本机检查"),
                    (HISTORY, "原版记录"),
                    (CLIENT, "代理客户端"),
                    (DEVICE, "设备体检"),
                    (CLI, "CLI 体检"),
                    (EXPORT, "导出诊断"),
                    (PROXY, "代理诊断"),
                    (REGION, "识别地区"),
                    (WATCH, "网络守护"),
                    (BACKUP, "备份设置"),
                    (RESTORE, "还原设置"),
                    (UPDATE, "检查更新"),
                ]
                .into_iter()
                .enumerate()
                {
                    let span = (self.width + 10) / 3;
                    add(
                        id,
                        Area(
                            self.x + i as i32 % 3 * span,
                            self.status.1 + i as i32 / 3 * 40,
                            span - 10,
                            34,
                        ),
                        name,
                        !busy,
                    );
                }
                if recovery {
                    add(
                        RECOVER,
                        Area(end - 262, y, 140, 38),
                        "恢复上次切换",
                        s.problem.is_none(),
                    );
                }
            }
            Page::Settings => {
                add(CANCEL, Area(end - 214, y, 84, 38), "取消", !busy);
                add(SAVE, Area(end - 120, y, 120, 38), "保存设置", !busy);
                let a = self.option_box();
                let stride = (a.2 - 24) / 2;
                let h = (a.3 - 240) / 5;
                for (pos, &i) in OPTIONAL.iter().enumerate() {
                    add(
                        FIRST + i,
                        Area(
                            a.0 + 16 + pos as i32 % 2 * stride,
                            a.1 + 50 + pos as i32 / 2 * h,
                            stride - 8,
                            h - 6,
                        ),
                        NAMES[i],
                        true,
                    );
                }
                add(
                    DOWNGRADE,
                    Area(a.0 + 16, a.end() - 172, stride - 8, 56),
                    "非关键项失败降为警告",
                    true,
                );
                add(
                    LOGGING,
                    Area(a.0 + 16 + stride, a.end() - 172, stride - 8, 56),
                    "记录最近检测状态",
                    true,
                );
                add(
                    DEFAULTS,
                    Area(a.right() - 125, a.1 + 8, 110, 32),
                    "恢复默认",
                    true,
                );
                let y = a.end() - 54;
                add(
                    IP_EDIT,
                    Area(a.0 + 25, y + 8, a.2 - 371, 22),
                    "允许的公网 IP",
                    !busy,
                );
                add(
                    IP_READ,
                    Area(a.right() - 327, y, 102, 36),
                    "读取代理",
                    !busy,
                );
                add(
                    IP_BIND,
                    Area(a.right() - 217, y, 104, 36),
                    if s.binding.is_some() {
                        "确认修改"
                    } else {
                        "确认绑定"
                    },
                    !busy,
                );
                add(
                    IP_CLEAR,
                    Area(a.right() - 105, y, 89, 36),
                    "解除绑定",
                    !busy && s.binding.is_some(),
                );
            }
        }
        items
    }
}
