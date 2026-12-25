//! Command line arguments.

use std::path::PathBuf;

use crate::geometry::Rect;
use crate::restore::{ShowState, Target};

pub const USAGE: &str = "\
tackback - tacks app windows in place

Without arguments it runs in the background and restores pinned windows.

  --list-windows          list the open windows and the monitors
  --all                   with --list-windows: include hidden windows
  --place EXE X Y WIDTH HEIGHT [normal|maximized|minimized]
                          move an app's main window once, saves nothing
  --pin EXE               save where an app's main window is now
  --restore               move every pinned window back to its saved place
  --quit                  stop the tackback that runs in the background
  --log-file PATH         write the output and the log to PATH
  --help                  show this text";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Run in the background.
    Run,
    Help,
    ListWindows {
        all: bool,
    },
    Place {
        exe_name: String,
        target: Target,
    },
    Pin {
        exe_name: String,
    },
    Restore,
    Quit,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    pub command: Command,
    pub log_file: Option<PathBuf>,
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut args = args.into_iter().peekable();
    let mut command = None;
    let mut all = false;
    let mut log_file = None;

    while let Some(arg) = args.next() {
        let next = match arg.as_str() {
            "--list-windows" => Command::ListWindows { all: false },
            "--restore" => Command::Restore,
            "--quit" => Command::Quit,
            "--pin" => Command::Pin {
                exe_name: args.next().ok_or("--pin needs an exe name")?,
            },
            "--all" => {
                all = true;
                continue;
            }
            "--place" => {
                let exe_name = args.next().ok_or("--place needs an exe name")?;
                let mut number = |name: &str| -> Result<i32, String> {
                    let value = args.next().ok_or(format!("--place needs {name}"))?;
                    value
                        .parse()
                        .map_err(|_| format!("{name} is not a number: {value}"))
                };
                let (x, y) = (number("X")?, number("Y")?);
                let (width, height) = (number("WIDTH")?, number("HEIGHT")?);
                if !(1..=65_535).contains(&width) || !(1..=65_535).contains(&height) {
                    return Err("WIDTH and HEIGHT must be between 1 and 65535".into());
                }
                if x.abs() > 65_535 || y.abs() > 65_535 {
                    return Err("X and Y must be between -65535 and 65535".into());
                }
                let state = match args.next_if(|next| !next.starts_with("--")) {
                    Some(value) => value
                        .parse()
                        .map_err(|()| format!("unknown window state: {value}"))?,
                    None => ShowState::Normal,
                };
                let frame = Rect::from_xywh(x, y, width, height);
                let target = Target { frame, state };
                Command::Place { exe_name, target }
            }
            "--log-file" => {
                log_file = Some(args.next().ok_or("--log-file needs a path")?.into());
                continue;
            }
            "--help" | "-h" => {
                return Ok(Args {
                    command: Command::Help,
                    log_file: None,
                });
            }
            other => return Err(format!("unknown argument: {other}")),
        };
        if command.replace(next).is_some() {
            return Err("give one command at a time".into());
        }
    }

    let mut command = command.unwrap_or(Command::Run);
    if let Command::ListWindows { all: shown } = &mut command {
        *shown = all;
    }
    Ok(Args { command, log_file })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_line(line: &str) -> Result<Args, String> {
        parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn list_windows() {
        let args = parse_line("--list-windows --all --log-file out.txt").unwrap();
        assert_eq!(args.command, Command::ListWindows { all: true });
        assert_eq!(args.log_file, Some("out.txt".into()));
    }

    #[test]
    fn place_accepts_negative_coordinates() {
        let args = parse_line("--place LINE.exe -1920 361 800 600 Maximized").unwrap();
        assert_eq!(
            args.command,
            Command::Place {
                exe_name: "LINE.exe".into(),
                target: Target {
                    frame: Rect::from_xywh(-1920, 361, 800, 600),
                    state: ShowState::Maximized,
                },
            }
        );
    }

    #[test]
    fn place_defaults_to_normal_before_another_flag() {
        let args = parse_line("--place a.exe 0 0 10 10 --log-file x").unwrap();
        let Command::Place { target, .. } = args.command else {
            panic!("expected --place");
        };
        assert_eq!(target.state, ShowState::Normal);
        assert!(args.log_file.is_some());
    }

    #[test]
    fn rejects_bad_input() {
        for line in [
            "--nope",
            "--place",
            "--place a.exe 0 0 10",
            "--place a.exe 0 0 0 10",
            "--place a.exe 0 zero 10 10",
            "--place a.exe 0 0 10 10 sideways",
            "--log-file",
            "--list-windows --place a.exe 0 0 10 10",
            "--pin",
            "--pin a.exe --restore",
        ] {
            assert!(parse_line(line).is_err(), "{line}");
        }
    }

    #[test]
    fn pin_and_restore() {
        let pin = Command::Pin {
            exe_name: "LINE.exe".into(),
        };
        assert_eq!(parse_line("--pin LINE.exe").unwrap().command, pin);
        assert_eq!(parse_line("--restore").unwrap().command, Command::Restore);
    }

    #[test]
    fn no_arguments_runs_in_the_background() {
        assert_eq!(parse_line("").unwrap().command, Command::Run);
        assert_eq!(parse_line("--help").unwrap().command, Command::Help);
    }
}
