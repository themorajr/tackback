//! Command line arguments.

use std::path::PathBuf;

use crate::geometry::Rect;
use crate::restore::{ShowState, Target};

pub const USAGE: &str = "\
tackback - tacks app windows in place

  --list-windows          list the open windows and the monitors
  --all                   with --list-windows: include hidden windows
  --place EXE X Y WIDTH HEIGHT [normal|maximized|minimized]
                          move an app's main window once, saves nothing
  --log-file PATH         write the output and the log to PATH
  --help                  show this text";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    ListWindows { all: bool },
    Place { exe_name: String, target: Target },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    pub command: Command,
    pub log_file: Option<PathBuf>,
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut args = args.into_iter().peekable();
    let mut list = false;
    let mut all = false;
    let mut place = None;
    let mut log_file = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--list-windows" => list = true,
            "--all" => all = true,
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
                place = Some((exe_name, Target { frame, state }));
            }
            "--log-file" => {
                log_file = Some(args.next().ok_or("--log-file needs a path")?.into());
            }
            "--help" | "-h" => {
                return Ok(Args {
                    command: Command::Help,
                    log_file: None,
                });
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    let command = match (list, place) {
        (true, Some(_)) => return Err("use either --list-windows or --place".into()),
        (true, None) => Command::ListWindows { all },
        (false, Some((exe_name, target))) => Command::Place { exe_name, target },
        (false, None) => Command::Help,
    };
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
        ] {
            assert!(parse_line(line).is_err(), "{line}");
        }
    }

    #[test]
    fn no_arguments_shows_help() {
        assert_eq!(parse_line("").unwrap().command, Command::Help);
    }
}
