//! Measurements of the running program and a report of them, for users who help to improve it.
//!
//! The log is kept in memory only and holds times, sizes and counts, never names or content of
//! files. The report is a text in a tab: its user reads it and decides whether to pass it on.

use std::collections::VecDeque;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// From this duration on something is noted one by one: a user may feel it.
const SLOW: Duration = Duration::from_millis(50);
/// How many slow things are remembered, the latest ones.
const SLOW_LIMIT: usize = 40;

/// What is measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Work {
    Key,
    Click,
    Wheel,
    Pointer,
    /// Any other message of the system.
    Other,
    /// Looking at files and writing copies between the events.
    Background,
    /// Laying out and drawing a frame.
    Draw,
    /// Handing a frame to the system.
    Show,
    /// From a key, click or wheel to the end of the frame that shows its effect.
    Response,
}

/// All of `Work` in the order of the report, with their names there.
const WORK: [(Work, &str); 9] = [
    (Work::Key, "handle a key"),
    (Work::Click, "handle a click"),
    (Work::Wheel, "handle the wheel"),
    (Work::Pointer, "handle a pointer move"),
    (Work::Other, "handle another event"),
    (Work::Background, "background work"),
    (Work::Draw, "draw a frame"),
    (Work::Show, "hand a frame to the system"),
    (Work::Response, "input until shown"),
];

/// Count, sum and maximum of durations.
#[derive(Debug, Clone, Copy, Default)]
struct Sum {
    count: u32,
    total: Duration,
    longest: Duration,
}

/// What was measured since the start.
#[derive(Debug)]
pub struct Log {
    started: Instant,
    /// Steps of the start and when they were done.
    steps: Vec<(&'static str, Duration)>,
    sums: [Sum; WORK.len()],
    /// When, what and how long.
    slow: VecDeque<(Duration, Work, Duration)>,
    /// The input that is being handled, and the earliest one whose effect is not shown yet.
    input: Option<Instant>,
    waiting: Option<Instant>,
}

impl Log {
    /// `started` is the start of the program.
    pub fn new(started: Instant) -> Log {
        Log {
            started,
            steps: Vec::new(),
            sums: [Sum::default(); WORK.len()],
            slow: VecDeque::new(),
            input: None,
            waiting: None,
        }
    }

    /// Notes that a step of the start is done; only the first time counts.
    pub fn step(&mut self, name: &'static str) {
        if self.steps.iter().all(|(known, _)| *known != name) {
            self.steps.push((name, self.started.elapsed()));
        }
    }

    /// Notes how long something took.
    pub fn add(&mut self, work: Work, took: Duration) {
        let sum = &mut self.sums[work as usize];
        sum.count += 1;
        sum.total += took;
        sum.longest = sum.longest.max(took);
        if took >= SLOW {
            if self.slow.len() == SLOW_LIMIT {
                self.slow.pop_front();
            }
            let at = self.started.elapsed().saturating_sub(took);
            self.slow.push_back((at, work, took));
        }
    }

    /// An event is about to be handled.
    pub fn begin(&mut self, work: Work) -> Instant {
        let now = Instant::now();
        let is_input = matches!(work, Work::Key | Work::Click | Work::Wheel);
        self.input = is_input.then_some(now);
        now
    }

    /// The event that began at `begun` was handled.
    pub fn end(&mut self, work: Work, begun: Instant) {
        self.input = None;
        self.add(work, begun.elapsed());
    }

    /// A new frame was asked for.
    pub fn wants_frame(&mut self) {
        self.waiting = self.waiting.or(self.input);
    }

    /// A frame has reached the system.
    pub fn shown(&mut self) {
        self.step("first frame");
        if let Some(since) = self.waiting.take() {
            self.add(Work::Response, since.elapsed());
        }
    }

    /// The measurements as Markdown.
    fn tables(&self) -> String {
        let mut out = "## Start\n\n| Done after | |\n| ---: | --- |\n".to_owned();
        for (name, at) in &self.steps {
            let _ = writeln!(out, "| {} | {name} |", millis(*at));
        }
        out.push_str(
            "\n## Times\n\n| | Count | Average | Longest |\n| --- | ---: | ---: | ---: |\n",
        );
        for (work, name) in WORK {
            let sum = self.sums[work as usize];
            if sum.count > 0 {
                let average = millis(sum.total / sum.count);
                let longest = millis(sum.longest);
                let _ = writeln!(out, "| {name} | {} | {average} | {longest} |", sum.count);
            }
        }
        let _ = write!(out, "\n## Slow moments ({} or longer)\n\n", millis(SLOW));
        if self.slow.is_empty() {
            out.push_str("None.\n");
        } else {
            out.push_str("| Seconds after the start | | Took |\n| ---: | --- | ---: |\n");
        }
        for (at, work, took) in &self.slow {
            let name = WORK[*work as usize].1;
            let _ = writeln!(
                out,
                "| {:.1} | {name} | {} |",
                at.as_secs_f32(),
                millis(*took)
            );
        }
        out
    }
}

/// A duration in milliseconds.
fn millis(time: Duration) -> String {
    format!("{:.1} ms", time.as_secs_f64() * 1000.0)
}

/// The report: facts about system and window as `(name, value)`, then the measurements.
pub fn text(facts: &[(&str, String)], log: &Log, crash: Option<&Path>) -> String {
    let mut out =
        "# FerruMD debug report\n\nNothing was sent anywhere. This text holds times, sizes \
                   and facts about the computer, but no names or content of files.\n\n\
                   What did you notice? (Please write it here.)\n\n\n\
                   ## System\n\n| | |\n| --- | --- |\n"
            .to_owned();
    let version = env!("CARGO_PKG_VERSION");
    let own = [
        ("FerruMD", version.to_owned()),
        ("System", system()),
        ("Processor", processor()),
        (
            "Memory in use",
            memory().unwrap_or_else(|| "unknown".into()),
        ),
    ];
    for (name, value) in own.iter().chain(facts) {
        let _ = writeln!(
            out,
            "| {name} | {} |",
            value.replace(['|', '\n', '\r'], " ")
        );
    }
    if let Some(crash) = crash.and_then(last_crash) {
        let _ = write!(out, "\n## Last crash\n\n{crash}\n");
    }
    out.push('\n');
    out.push_str(&log.tables());
    out
}

/// The first line a program prints, without opening a console window under Windows.
fn ask(program: &str, arguments: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(arguments);
    #[cfg(windows)]
    {
        /// `CREATE_NO_WINDOW` of the Windows API.
        const NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW);
    }
    let output = command.output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().map(str::trim).find(|line| !line.is_empty());
    line.map(str::to_owned)
}

/// Name and version of the operating system.
fn system() -> String {
    let found = if cfg!(target_os = "macos") {
        ask("sw_vers", &["-productVersion"]).map(|version| format!("macOS {version}"))
    } else if cfg!(windows) {
        ask("cmd", &["/C", "ver"])
    } else {
        fs::read_to_string("/etc/os-release").ok().and_then(|text| {
            let name = text.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="))?;
            Some(name.trim_matches('"').to_owned())
        })
    };
    found.unwrap_or_else(|| std::env::consts::OS.to_owned())
}

/// What the processor is, what the program was built for, and the number of threads.
fn processor() -> String {
    let name = if cfg!(target_os = "macos") {
        ask("sysctl", &["-n", "machdep.cpu.brand_string"])
    } else if cfg!(windows) {
        std::env::var("PROCESSOR_IDENTIFIER").ok()
    } else {
        fs::read_to_string("/proc/cpuinfo").ok().and_then(|text| {
            let line = text.lines().find(|line| line.starts_with("model name"))?;
            Some(line.split_once(':')?.1.trim().to_owned())
        })
    };
    let threads = std::thread::available_parallelism().map_or(0, usize::from);
    let name = name.unwrap_or_else(|| "unknown".into());
    format!(
        "{name}, {threads} threads, program for {}",
        std::env::consts::ARCH
    )
}

/// The memory the program uses, where the system tells it easily.
pub fn memory() -> Option<String> {
    if cfg!(target_os = "macos") {
        let id = std::process::id().to_string();
        return ask("ps", &["-o", "rss=", "-p", &id]).map(|size| format!("{size} kB (RSS)"));
    }
    let text = fs::read_to_string("/proc/self/smaps_rollup").ok()?;
    let size = text.lines().find_map(|line| line.strip_prefix("Pss:"))?;
    Some(format!("{} (PSS)", size.trim()))
}

/// Notes where the program crashes, for the next report. The message is left out, because it may
/// quote the text of the user.
pub fn note_crashes(file: PathBuf) {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(at) = info.location() {
            let version = env!("CARGO_PKG_VERSION");
            // The start of a path may name a user of the computer the program was built on.
            let parts: Vec<&str> = at.file().rsplitn(5, ['/', '\\']).take(4).collect();
            let place = parts.into_iter().rev().collect::<Vec<_>>().join("/");
            let note = format!("Version {version}, {place}:{}", at.line());
            let _ = fs::write(&file, note);
        }
        usual(info);
    }));
}

/// The note of the last crash and how long ago it was.
fn last_crash(file: &Path) -> Option<String> {
    let note = fs::read_to_string(file).ok()?;
    let age = fs::metadata(file).ok()?.modified().ok()?.elapsed().ok()?;
    Some(format!("{note}, {} hours ago", age.as_secs() / 3600))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_has_the_measurements() {
        for (index, (work, _)) in WORK.iter().enumerate() {
            assert_eq!(*work as usize, index);
        }
        let mut log = Log::new(Instant::now());
        log.step("window open");
        log.step("window open");
        let begun = log.begin(Work::Key);
        log.wants_frame();
        log.end(Work::Key, begun);
        log.shown();
        // A frame nobody asked for by hand has no response time.
        log.shown();
        for _ in 0..2 * SLOW_LIMIT {
            log.add(Work::Draw, Duration::from_millis(80));
        }
        assert_eq!((log.steps.len(), log.slow.len()), (2, SLOW_LIMIT));
        let text = text(&[("Window", "800 x 600".into())], &log, None);
        assert!(text.contains("| Window | 800 x 600 |"));
        assert!(text.contains("| draw a frame | 80 | 80.0 ms | 80.0 ms |"));
        assert!(text.contains("| input until shown | 1 |"));
        assert!(!text.contains("handle a click"));
    }
}
