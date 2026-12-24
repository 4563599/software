//! The phone's screen as video, made by Android's own `screenrecord`, and touches and keys through `input`.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};

use crate::adb::{framed, other, packet, quote, Adb};

/// A record on its way to the page: its kind, its length and its bytes.
pub const NOTE: u8 = 0;
pub const KEY: u8 = 1;
pub const DELTA: u8 = 2;

pub fn record(kind: u8, data: &[u8]) -> Vec<u8> {
    framed(kind, data)
}

/// Cuts the H.264 stream into pictures. The stream marks only where a picture starts, so the end of the last one is
/// known when the next arrives or, on a still screen, when nothing more comes for a moment.
#[derive(Default)]
pub struct Pictures {
    waiting: Vec<u8>,
    /// What decoders need before a key picture: the last parameter sets.
    config: Vec<u8>,
    picture: Vec<u8>,
    key: bool,
    /// The last picture was taken for complete by the clock.
    early: bool,
}

fn start_code(data: &[u8], from: usize) -> Option<usize> {
    data.get(from..)?
        .windows(3)
        .position(|bytes| bytes == [0, 0, 1])
        .map(|at| at + from)
}

impl Pictures {
    /// The pictures completed by these bytes, or None when the last one had been cut too early.
    pub fn push(&mut self, data: &[u8]) -> Option<Vec<(bool, Vec<u8>)>> {
        if self.early && !data.is_empty() {
            if !(data.starts_with(&[0, 0, 0, 1]) || data.starts_with(&[0, 0, 1])) {
                return None;
            }
            self.early = false;
        }
        self.waiting.extend(data);
        let mut done = Vec::new();
        // A unit runs to the next start code.
        while let Some(start) = start_code(&self.waiting, 0) {
            let Some(next) = start_code(&self.waiting, start + 3) else {
                break;
            };
            let unit: Vec<u8> = self.waiting[start + 3..next].to_vec();
            self.waiting.drain(..next);
            self.unit(&unit, &mut done);
        }
        Some(done)
    }

    /// Nothing more came for a moment: what is there is whole. That can be two pictures, the end of the first is only
    /// known by the start of the second.
    pub fn settle(&mut self) -> Vec<(bool, Vec<u8>)> {
        let mut done = Vec::new();
        if let Some(start) = start_code(&self.waiting, 0) {
            let unit = self.waiting.split_off(start + 3);
            self.waiting.clear();
            self.unit(&unit, &mut done);
            self.early = true;
        }
        self.finish(&mut done);
        done
    }

    pub fn pending(&self) -> bool {
        !self.waiting.is_empty() || !self.picture.is_empty()
    }

    fn finish(&mut self, done: &mut Vec<(bool, Vec<u8>)>) {
        if !self.picture.is_empty() {
            let picture = std::mem::take(&mut self.picture);
            done.push((self.key, picture));
        }
    }

    fn unit(&mut self, unit: &[u8], done: &mut Vec<(bool, Vec<u8>)>) {
        // The zero of a following four-byte start code belongs to that.
        let mut end = unit.len();
        while end > 0 && unit[end - 1] == 0 {
            end -= 1;
        }
        let unit = &unit[..end];
        let Some(kind) = unit.first().map(|byte| byte & 31) else {
            return;
        };
        let put = |target: &mut Vec<u8>| {
            target.extend([0, 0, 0, 1]);
            target.extend(unit);
        };
        match kind {
            7 => {
                self.finish(done);
                self.config.clear();
                put(&mut self.config);
            }
            8 => {
                self.finish(done);
                put(&mut self.config);
            }
            1 | 5 => {
                // A slice whose first block is number 0 starts a picture.
                if unit.get(1).is_some_and(|byte| byte & 0x80 != 0) {
                    self.finish(done);
                }
                if self.picture.is_empty() {
                    self.key = kind == 5;
                    if self.key {
                        self.picture.extend(&self.config);
                    }
                }
                put(&mut self.picture);
            }
            _ => {}
        }
    }

    /// The name of the codec for the decoder: profile, limits and level from the parameter set.
    pub fn codec(&self) -> Option<String> {
        let bytes = self.config.get(5..8)?;
        Some(format!(
            "avc1.{:02X}{:02X}{:02X}",
            bytes[0], bytes[1], bytes[2]
        ))
    }
}

/// Size of the display as it is turned now.
pub fn display_size(text: &str) -> Option<(u32, u32)> {
    let size = text.split("cur=").nth(1)?.split_whitespace().next()?;
    let (width, height) = size.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

/// The video's size: the longer side at most `limit`, both sides multiples of 16, which every encoder takes.
pub fn video_size((width, height): (u32, u32), limit: u32) -> (u32, u32) {
    let scale = (f64::from(limit) / f64::from(width.max(height).max(1))).min(1.0);
    let side = |length: u32| (((f64::from(length) * scale) / 16.0).round() as u32 * 16).max(16);
    (side(width), side(height))
}

async fn size(adb: &Adb, serial: &str) -> io::Result<(u32, u32)> {
    let text = adb
        .shell(
            serial,
            "dumpsys window displays 2>/dev/null | grep -m 1 'cur='",
        )
        .await?
        .text();
    display_size(&text).ok_or_else(|| other("读不到手机屏幕的尺寸"))
}

/// Sends the screen until the page goes away. The recording is started again when it reaches its time limit, when the
/// phone is turned, and when a picture arrived in pieces.
pub async fn mirror(
    adb: Arc<Adb>,
    serial: String,
    limit: u32,
    out: mpsc::Sender<Vec<u8>>,
) -> io::Result<()> {
    let mut pause = Duration::from_millis(12);
    let mut failures = 0;
    loop {
        let display = size(&adb, &serial).await?;
        let video = video_size(display, limit);
        let command = format!(
            "shell,v2,raw:exec screenrecord --output-format=h264 --size {}x{} --bit-rate 6000000 --time-limit 180 -",
            video.0, video.1
        );
        let mut stream = adb.open(&serial, &command).await?;
        let (sender, mut packets) = mpsc::channel(64);
        // Reading in a task of its own: a packet read by half would be lost when the wait below is given up.
        let reader = tokio::spawn(async move {
            while let Ok(Some(packet)) = packet(&mut stream).await {
                if sender.send(packet).await.is_err() {
                    break;
                }
            }
        });
        let (turned, mut turn) = mpsc::channel(1);
        let watcher = tokio::spawn({
            let (adb, serial) = (adb.clone(), serial.clone());
            async move {
                loop {
                    sleep(Duration::from_millis(1200)).await;
                    match size(&adb, &serial).await {
                        Ok(now) if now != display => break,
                        Err(_) => break,
                        _ => {}
                    }
                }
                let _ = turned.send(()).await;
            }
        });
        let mut pictures = Pictures::default();
        let mut codec = None;
        let mut said = Vec::new();
        let mut shown = 0u32;
        let ended = loop {
            let next = tokio::select! {
                _ = out.closed() => { reader.abort(); watcher.abort(); return Ok(()); }
                _ = turn.recv() => break true,
                next = async {
                    if pictures.pending() { timeout(pause, packets.recv()).await.ok() } else { Some(packets.recv().await) }
                } => next,
            };
            let ready = match next {
                None => pictures.settle(),
                Some(None) => break false,
                Some(Some((1, data))) => match pictures.push(&data) {
                    Some(ready) => ready,
                    None => {
                        pause = (pause * 2).min(Duration::from_millis(120));
                        break true;
                    }
                },
                Some(Some((2, text))) => {
                    said.extend(text);
                    continue;
                }
                Some(Some(_)) => break false,
            };
            for (key, picture) in ready {
                if key && codec.is_none() {
                    codec = pictures.codec();
                    let note = json!({"codec":codec,"display":[display.0,display.1],"video":[video.0,video.1]});
                    if out
                        .send(record(NOTE, note.to_string().as_bytes()))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                if codec.is_some() {
                    shown += 1;
                    let _ = out
                        .send(record(if key { KEY } else { DELTA }, &picture))
                        .await;
                }
            }
        };
        reader.abort();
        watcher.abort();
        failures = if shown > 0 || ended { 0 } else { failures + 1 };
        if failures >= 3 {
            let said = String::from_utf8_lossy(&said).trim().to_owned();
            return Err(other(if said.is_empty() {
                "手机没有传来画面。屏幕关着时请先点“电源”亮屏；内容受保护的页面（如银行 App）系统不允许投屏".into()
            } else {
                said
            }));
        }
        if failures > 0 {
            sleep(Duration::from_millis(400)).await;
        }
    }
}

// ---- Touches and keys

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Down(i32, i32),
    Move(i32, i32),
    Up(i32, i32),
    /// A press and the first small move.
    Pull([i32; 4]),
    Swipe([i32; 5]),
    Key(u32),
    Text(String),
    Run(&'static str),
}

impl Act {
    pub fn parse(value: &Value) -> Option<Self> {
        let whole = |at: usize| value[at].as_f64().map(|number| number.round() as i32);
        Some(match value[0].as_str()? {
            "down" => Act::Down(whole(1)?, whole(2)?),
            "move" => Act::Move(whole(1)?, whole(2)?),
            "up" => Act::Up(whole(1)?, whole(2)?),
            "pull" => Act::Pull([whole(1)?, whole(2)?, whole(3)?, whole(4)?]),
            "swipe" => Act::Swipe([
                whole(1)?,
                whole(2)?,
                whole(3)?,
                whole(4)?,
                whole(5)?.clamp(10, 3000),
            ]),
            "key" => Act::Key(value[1].as_u64()? as u32),
            "text" => Act::Text(value[1].as_str()?.to_owned()),
            "notifications" => Act::Run("cmd statusbar expand-notifications"),
            _ => return None,
        })
    }

    fn command(&self) -> String {
        match self {
            Act::Down(x, y) => format!("cmd input motionevent DOWN {x} {y}"),
            Act::Move(x, y) => format!("cmd input motionevent MOVE {x} {y}"),
            Act::Up(x, y) => format!("cmd input motionevent UP {x} {y}"),
            Act::Pull([a, b, c, d]) => {
                format!("cmd input motionevent DOWN {a} {b}; cmd input motionevent MOVE {c} {d}")
            }
            Act::Swipe([a, b, c, d, time]) => format!("cmd input swipe {a} {b} {c} {d} {time}"),
            Act::Key(code) => format!("cmd input keyevent {code}"),
            // `input` reads %s as a space.
            Act::Text(text) => format!("cmd input text {}", quote(&text.replace(' ', "%s"))),
            Act::Run(command) => (*command).to_owned(),
        }
    }
}

/// `input text` only knows what a US keyboard can type.
pub fn typable(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|byte| (b' '..=b'~').contains(&byte))
        && !text.contains("%s")
}

/// Of moves waiting in a row only the last matters.
pub fn merge(acts: Vec<Act>) -> Vec<Act> {
    let mut kept: Vec<Act> = Vec::new();
    for act in acts {
        if matches!((&act, kept.last()), (Act::Move(..), Some(Act::Move(..)))) {
            kept.pop();
        }
        kept.push(act);
    }
    kept
}

pub fn input_reason(text: &str) -> String {
    if text.contains("INJECT_EVENTS") || text.contains("SecurityException") {
        "手机不允许电脑操作。小米手机请到“开发者选项”打开“USB 调试（安全设置）”，其他手机请允许“通过 USB 调试模拟点按”".into()
    } else {
        text.lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("手机没有接受这次操作")
            .trim()
            .to_owned()
    }
}

/// Carries out acts one after another in one shell on the phone, until none came for a while.
pub async fn act(
    adb: Arc<Adb>,
    serial: String,
    mut acts: mpsc::UnboundedReceiver<Act>,
    failed: impl Fn(String),
) {
    let mut stream = match adb.open(&serial, "shell,v2,raw:sh 2>&1").await {
        Ok(stream) => stream,
        Err(error) => return failed(error.to_string()),
    };
    while let Ok(Some(first)) = timeout(Duration::from_secs(120), acts.recv()).await {
        let mut batch = vec![first];
        while let Ok(next) = acts.try_recv() {
            batch.push(next);
        }
        for act in merge(batch) {
            let line = format!("{}; echo '~done~'\n", act.command());
            if stream.write_all(&framed(0, line.as_bytes())).await.is_err() {
                return failed("手机已经断开，请重新连接".into());
            }
            let mut said = Vec::new();
            let done = timeout(Duration::from_secs(10), async {
                while let Ok(Some((_, data))) = packet(&mut stream).await {
                    said.extend(data);
                    if said.ends_with(b"~done~\n") {
                        return true;
                    }
                }
                false
            })
            .await;
            if done != Ok(true) {
                return failed("手机没有响应这次操作".into());
            }
            let text = String::from_utf8_lossy(&said[..said.len() - 7]).into_owned();
            if !text.trim().is_empty() {
                failed(input_reason(&text));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPS: &[u8] = &[0, 0, 0, 1, 0x67, 0x42, 0x80, 0x1f, 9];
    const PPS: &[u8] = &[0, 0, 0, 1, 0x68, 1, 2];
    const FIRST: &[u8] = &[0, 0, 0, 1, 0x65, 0x88, 5, 5];
    const NEXT: &[u8] = &[0, 0, 0, 1, 0x41, 0x9a, 6];

    #[test]
    fn pictures_are_cut_at_the_next_one_or_after_a_pause() {
        let mut pictures = Pictures::default();
        let all = [SPS, PPS, FIRST, NEXT].concat();
        let mut done = Vec::new();
        for part in all.chunks(3) {
            done.extend(pictures.push(part).unwrap());
        }
        assert_eq!(done, vec![]);
        assert_eq!(pictures.codec().as_deref(), Some("avc1.42801F"));
        assert!(pictures.pending());
        assert_eq!(
            pictures.settle(),
            vec![(true, [SPS, PPS, FIRST].concat()), (false, NEXT.to_vec())]
        );
        assert!(!pictures.pending());
        // A later key picture gets the parameter sets again.
        pictures.push(FIRST).unwrap();
        assert_eq!(pictures.settle(), vec![(true, [SPS, PPS, FIRST].concat())]);
        // One that another follows is ready without a pause.
        let ready = pictures.push(&[NEXT, FIRST, NEXT].concat()).unwrap();
        assert_eq!(ready, vec![(false, NEXT.to_vec())]);
    }

    #[test]
    fn pictures_in_several_slices_stay_together() {
        let mut pictures = Pictures::default();
        let second = [0, 0, 1, 0x41, 0x1a, 7];
        pictures.push(&[NEXT, &second].concat()).unwrap();
        let (_, picture) = pictures.settle().remove(0);
        assert_eq!(picture, [NEXT, &[0, 0, 0, 1, 0x41, 0x1a, 7]].concat());
    }

    #[test]
    fn a_picture_cut_too_early_is_noticed() {
        let mut pictures = Pictures::default();
        pictures.push(NEXT).unwrap();
        pictures.settle();
        assert!(pictures.push(&[1, 2, 3]).is_none());
    }

    #[test]
    fn sizes() {
        assert_eq!(
            display_size("  init=1080x2340 440dpi cur=2340x1080 app=1"),
            Some((2340, 1080))
        );
        assert_eq!(display_size("nothing"), None);
        assert_eq!(video_size((1080, 2340), 1280), (592, 1280));
        assert_eq!(video_size((480, 800), 1280), (480, 800));
    }

    #[test]
    fn acts_become_commands() {
        let act = |value| Act::parse(&value).unwrap();
        assert_eq!(
            act(json!(["down", 10.4, 20.6])).command(),
            "cmd input motionevent DOWN 10 21"
        );
        assert_eq!(
            act(json!(["text", "a b'; reboot"])).command(),
            r"cmd input text 'a%sb'\'';%sreboot'"
        );
        assert_eq!(
            act(json!(["pull", 1, 2, 3, 4])).command(),
            "cmd input motionevent DOWN 1 2; cmd input motionevent MOVE 3 4"
        );
        assert_eq!(Act::parse(&json!(["reboot"])), None);
        assert_eq!(
            merge(vec![
                Act::Down(0, 0),
                Act::Move(1, 1),
                Act::Move(2, 2),
                Act::Up(2, 2),
                Act::Move(3, 3)
            ]),
            vec![
                Act::Down(0, 0),
                Act::Move(2, 2),
                Act::Up(2, 2),
                Act::Move(3, 3)
            ]
        );
        assert!(typable("abc 1~") && !typable("中文") && !typable("") && !typable("a\nb"));
        assert!(
            input_reason("java.lang.SecurityException: x INJECT_EVENTS y").contains("安全设置")
        );
    }
}
