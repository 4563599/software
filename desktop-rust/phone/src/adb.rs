//! Talks to the adb server directly (127.0.0.1:5037) instead of starting adb.exe for every request, which costs tens of
//! milliseconds each time. Requests are a length in four hex digits and a service name; answers start with OKAY or FAIL.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

pub struct Adb {
    pub exe: Option<PathBuf>,
    port: u16,
}

#[derive(Debug, Default)]
pub struct Output {
    pub out: Vec<u8>,
    pub err: Vec<u8>,
    pub code: u8,
}

impl Output {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).replace("\r\n", "\n")
    }

    /// What a failed command said, for the page.
    pub fn reason(&self) -> String {
        let text = [&self.err, &self.out]
            .map(|part| String::from_utf8_lossy(part).trim().to_owned())
            .into_iter()
            .find(|part| !part.is_empty());
        text.unwrap_or_else(|| format!("命令没有成功（退出码 {}）", self.code))
    }
}

pub fn other(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}

/// Quoted for the phone's shell.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn explain(message: &str) -> String {
    if message.contains("unauthorized") {
        "请在手机上点“允许 USB 调试”，再试一次".into()
    } else if message.contains("offline") {
        "手机处于离线状态，请重新插一下数据线".into()
    } else if message.contains("not found") && message.contains("device") {
        "手机已经断开，请重新连接".into()
    } else {
        message.trim().to_owned()
    }
}

/// One packet of the shell protocol: 1 output, 2 error output, 3 exit code (to the phone: 0 input, 4 end of input, 5 window size).
pub async fn packet(stream: &mut (impl AsyncReadExt + Unpin)) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0u8; 5];
    match stream.read_exact(&mut head).await {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let length = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if length > 1 << 24 {
        return Err(other("手机返回了无法识别的数据"));
    }
    let mut data = vec![0; length];
    stream.read_exact(&mut data).await?;
    Ok(Some((head[0], data)))
}

pub fn framed(id: u8, data: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(data.len() + 5);
    packet.push(id);
    packet.extend((data.len() as u32).to_le_bytes());
    packet.extend(data);
    packet
}

impl Adb {
    pub fn new(exe: Option<PathBuf>) -> Self {
        let port = std::env::var("ANDROID_ADB_SERVER_PORT")
            .ok()
            .and_then(|port| port.parse().ok())
            .unwrap_or(5037);
        Self { exe, port }
    }

    /// Runs adb.exe itself, for what only it can do: starting the server, the emulator's console.
    pub async fn program(&self, arguments: &[&str]) -> io::Result<Output> {
        let exe = self
            .exe
            .clone()
            .ok_or_else(|| other("找不到 adb，请先安装 Android SDK 的 platform-tools"))?;
        let arguments: Vec<String> = arguments.iter().map(|part| (*part).to_owned()).collect();
        let done = tokio::task::spawn_blocking(move || {
            crate::system::quiet(&exe).args(arguments).output()
        });
        let output = timeout(Duration::from_secs(30), done)
            .await
            .map_err(|_| other("adb 没有响应"))???;
        Ok(Output {
            out: output.stdout,
            err: output.stderr,
            code: output.status.code().unwrap_or(-1) as u8,
        })
    }

    async fn connect(&self) -> io::Result<TcpStream> {
        let address = (std::net::Ipv4Addr::LOCALHOST, self.port);
        let stream = match TcpStream::connect(address).await {
            Ok(stream) => stream,
            Err(_) => {
                let started = self.program(&["start-server"]).await?;
                if started.code != 0 {
                    return Err(other(format!("adb 启动失败：{}", started.reason())));
                }
                TcpStream::connect(address).await?
            }
        };
        stream.set_nodelay(true)?;
        Ok(stream)
    }

    async fn ask(stream: &mut TcpStream, service: &str) -> io::Result<()> {
        let request = format!("{:04x}{service}", service.len());
        stream.write_all(request.as_bytes()).await?;
        let mut status = [0u8; 4];
        stream.read_exact(&mut status).await?;
        if &status == b"OKAY" {
            return Ok(());
        }
        let message = Self::message(stream).await.unwrap_or_default();
        Err(other(explain(&message)))
    }

    async fn message(stream: &mut TcpStream) -> io::Result<String> {
        let mut length = [0u8; 4];
        stream.read_exact(&mut length).await?;
        let length = std::str::from_utf8(&length)
            .ok()
            .and_then(|text| usize::from_str_radix(text, 16).ok())
            .ok_or_else(|| other("adb 返回了无法识别的数据"))?;
        let mut data = vec![0; length];
        stream.read_exact(&mut data).await?;
        Ok(String::from_utf8_lossy(&data).into_owned())
    }

    /// Asks the adb server itself. Answers of a few services (kill, a new forward) carry no text.
    pub async fn host(&self, service: &str) -> io::Result<String> {
        let mut stream = self.connect().await?;
        Self::ask(&mut stream, service).await?;
        Ok(timeout(Duration::from_secs(20), Self::message(&mut stream))
            .await
            .map_err(|_| other("adb 没有响应"))?
            .unwrap_or_default())
    }

    /// Services of the adb server that answer twice: understood, then done, then perhaps a text.
    pub async fn host_twice(&self, service: &str) -> io::Result<String> {
        let mut stream = self.connect().await?;
        Self::ask(&mut stream, service).await?;
        Self::done(&mut stream).await?;
        Ok(
            timeout(Duration::from_millis(500), Self::message(&mut stream))
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default(),
        )
    }

    async fn done(stream: &mut TcpStream) -> io::Result<()> {
        let mut status = [0u8; 4];
        stream.read_exact(&mut status).await?;
        if &status == b"OKAY" {
            return Ok(());
        }
        Err(other(explain(
            &Self::message(stream).await.unwrap_or_default(),
        )))
    }

    pub async fn device_text(&self, serial: &str, service: &str) -> io::Result<String> {
        Self::message(&mut self.open(serial, service).await?).await
    }

    pub async fn device_done(&self, serial: &str, service: &str) -> io::Result<()> {
        Self::done(&mut self.open(serial, service).await?).await
    }

    /// The list of devices now and after every change.
    pub async fn track(&self) -> io::Result<TcpStream> {
        let mut stream = self.connect().await?;
        Self::ask(&mut stream, "host:track-devices-l").await?;
        Ok(stream)
    }

    pub async fn tracked(stream: &mut TcpStream) -> io::Result<String> {
        Self::message(stream).await
    }

    /// A service on one device: "exec:…", "sync:", "localabstract:…".
    pub async fn open(&self, serial: &str, service: &str) -> io::Result<TcpStream> {
        let work = async {
            let mut stream = self.connect().await?;
            Self::ask(&mut stream, &format!("host:transport:{serial}")).await?;
            Self::ask(&mut stream, service).await?;
            Ok(stream)
        };
        timeout(Duration::from_secs(15), work)
            .await
            .map_err(|_| other("手机没有响应"))?
    }

    pub async fn shell(&self, serial: &str, command: &str) -> io::Result<Output> {
        self.shell_for(serial, command, 30).await
    }

    pub async fn shell_for(&self, serial: &str, command: &str, seconds: u64) -> io::Result<Output> {
        let work = async {
            let mut stream = self
                .open(serial, &format!("shell,v2,raw:{command}"))
                .await?;
            // Nothing is typed into it; commands that would read input end instead of waiting.
            stream.write_all(&framed(4, &[])).await?;
            let mut output = Output::default();
            while let Some((id, data)) = packet(&mut stream).await? {
                match id {
                    1 => output.out.extend(data),
                    2 => output.err.extend(data),
                    3 => {
                        output.code = data.first().copied().unwrap_or(1);
                        break;
                    }
                    _ => {}
                }
            }
            Ok(output)
        };
        timeout(Duration::from_secs(seconds), work)
            .await
            .map_err(|_| other("手机太久没有响应，已停止等待"))?
    }

    /// The output of a command that must succeed.
    pub async fn text(&self, serial: &str, command: &str) -> io::Result<String> {
        let output = self.shell(serial, command).await?;
        if output.code != 0 {
            return Err(other(output.reason()));
        }
        Ok(output.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_with_quotes_stay_one_word() {
        assert_eq!(quote("/sdcard/it's me"), r"'/sdcard/it'\''s me'");
    }

    #[test]
    fn failures_are_explained() {
        assert!(explain("device 'x' not found").contains("断开"));
        assert!(explain("device unauthorized.\nThis adb").contains("允许"));
        assert_eq!(explain("cannot bind\n"), "cannot bind");
    }

    #[tokio::test]
    async fn shell_packets_are_read_whole() {
        let bytes = [framed(1, b"ab"), framed(3, &[7])].concat();
        let mut input = bytes.as_slice();
        assert_eq!(packet(&mut input).await.unwrap(), Some((1, b"ab".to_vec())));
        assert_eq!(packet(&mut input).await.unwrap(), Some((3, vec![7])));
        assert_eq!(packet(&mut input).await.unwrap(), None);
    }
}
