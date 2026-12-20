mod apk;
mod dumps;
mod gradle;
mod runner;
mod screen;

use serde::Deserialize;
use serde_json::{json, Value};
use std::env;
use std::io::{self, Write};
use std::path::PathBuf;

fn sdk_roots() -> impl Iterator<Item = PathBuf> {
    let paths = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .into_iter()
        .filter_map(env::var_os)
        .filter(|root| !root.is_empty())
        .map(PathBuf::from);
    paths.chain(
        env::var_os("LOCALAPPDATA").map(|root| PathBuf::from(root).join("Android").join("Sdk")),
    )
}

fn find_adb() -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let directories = env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .chain(sdk_roots().map(|root| root.join("platform-tools")));
    directories
        .map(|dir| dir.join("adb.exe"))
        .find(|path| path.is_file())
}

fn find_aapt(adb: PathBuf) -> Option<PathBuf> {
    let parent = adb
        .parent()
        .and_then(|folder| folder.parent())
        .map(PathBuf::from);
    for root in parent.into_iter().chain(sdk_roots()) {
        let candidates = std::fs::read_dir(root.join("build-tools"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|folder| {
                let tool = folder.path().join("aapt.exe");
                if !tool.is_file() {
                    return None;
                }
                let version = folder
                    .file_name()
                    .to_string_lossy()
                    .split('-')
                    .next()
                    .unwrap_or_default()
                    .split('.')
                    .map(str::parse::<u32>)
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap_or_default();
                Some((version, tool))
            });
        if let Some((_, tool)) = candidates.max() {
            return Some(tool);
        }
    }
    None
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
enum Request {
    FindAdb,
    FindAapt {
        adb: PathBuf,
    },
    Run(runner::Program),
    Devices {
        text: String,
    },
    Activity {
        text: String,
    },
    Focus {
        text: String,
    },
    Tasks {
        text: String,
    },
    SecureWindows {
        text: String,
    },
    FileListing {
        text: String,
        directory: String,
        recursive: bool,
    },
    Badging {
        text: String,
    },
    TestOnly {
        text: String,
    },
    Installed {
        text: String,
    },
    InstallArguments {
        flags: String,
        apk: String,
    },
    InstallWarnings {
        flags: String,
        apk: Value,
        installed: Value,
    },
    Outcome {
        text: String,
        exit: i32,
        uninstall: bool,
    },
    Gradle(gradle::Snapshot),
    Launcher {
        home: String,
        version: String,
    },
    Hashes {
        width: usize,
        height: usize,
        stride: usize,
    },
    Bottom {
        frames: Vec<Vec<i64>>,
    },
    Offset {
        previous: Vec<i64>,
        next: Vec<i64>,
        bottom: usize,
        minimum: usize,
    },
    Join {
        previous: Vec<i64>,
        next: Vec<i64>,
        bottom: usize,
        offset: usize,
        run: usize,
    },
    Layout {
        height: usize,
        offsets: Vec<usize>,
        joins: Vec<usize>,
    },
}

fn dispatch() -> Result<(), Box<dyn std::error::Error>> {
    let mut header = String::new();
    io::stdin().read_line(&mut header)?;
    let request: Request = serde_json::from_str(header.trim_start_matches('\u{feff}'))?;
    let result = match request {
        Request::FindAdb => json!(find_adb()),
        Request::FindAapt { adb } => json!(find_aapt(adb)),
        Request::Run(program) => {
            // adb stdout can hold binary PNG or ZIP data. Return metadata over stderr.
            let metadata = program.execute()?;
            serde_json::to_writer(io::stderr().lock(), &metadata)?;
            return Ok(());
        }
        Request::Devices { text } => dumps::devices(&text),
        Request::Activity { text } => dumps::activity(&text, false),
        Request::Focus { text } => dumps::activity(&text, true),
        Request::Tasks { text } => dumps::tasks(&text),
        Request::SecureWindows { text } => dumps::secure_windows(&text),
        Request::FileListing {
            text,
            directory,
            recursive,
        } => dumps::file_listing(&text, &directory, recursive),
        Request::Badging { text } => apk::badging(&text),
        Request::TestOnly { text } => json!(apk::test_only(&text)),
        Request::Installed { text } => apk::installed(&text),
        Request::InstallArguments { flags, apk } => apk::arguments(&flags, &apk),
        Request::InstallWarnings {
            flags,
            apk,
            installed,
        } => apk::warnings(&flags, &apk, &installed),
        Request::Outcome {
            text,
            exit,
            uninstall,
        } => apk::outcome(&text, exit, uninstall),
        Request::Gradle(snapshot) => gradle::select(snapshot),
        Request::Launcher { home, version } => json!(gradle::launcher(&home, &version)),
        Request::Hashes {
            width,
            height,
            stride,
        } => json!(screen::row_hashes(
            io::stdin().lock(),
            width,
            height,
            stride
        )?),
        Request::Bottom { frames } => json!(screen::fixed_bottom(&frames)?),
        Request::Offset {
            previous,
            next,
            bottom,
            minimum,
        } => {
            let previous = previous
                .get(..bottom)
                .ok_or("Previous screenshot has changed size")?;
            let next = next
                .get(..bottom)
                .ok_or("Next screenshot has changed size")?;
            json!(screen::offset(previous, next, minimum))
        }
        Request::Join {
            previous,
            next,
            bottom,
            offset,
            run,
        } => {
            let previous = previous
                .get(..bottom)
                .ok_or("Previous screenshot has changed size")?;
            let next = next
                .get(..bottom)
                .ok_or("Next screenshot has changed size")?;
            json!(screen::join_row(previous, next, offset, run))
        }
        Request::Layout {
            height,
            offsets,
            joins,
        } => screen::layout(height, &offsets, &joins)?,
    };
    // Enclose values so Windows PowerShell also receives null, empty arrays and scalar strings correctly.
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut stdout, &json!({"value":result}))?;
    stdout.flush()?;
    Ok(())
}

fn main() {
    if let Err(error) = dispatch() {
        eprintln!("desktop-android: {error}");
        std::process::exit(1);
    }
}
