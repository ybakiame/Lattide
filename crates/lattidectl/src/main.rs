use lattide_control::{self as control, Command, DisplayAction, DisplayId, Layout, Outcome};
use serde_json::{Value, json};
use std::process::ExitCode;

const USAGE: &str = "lattidectl <command>
  status | watch [--once]
  build [--source local.ID] <running|success|failed|warning> [ttl-seconds]
  build [--source local.ID] clear
  widget publish local.ID <value> [--detail TEXT] [--percent 0..100]
      [--status running|success|failed|warning] [--ttl 1..3600]
  widget clear local.ID
  focus-display <prev|next|ID> | move-display <prev|next|ID>
  workspace <1..9> | width | toggle-effects
  launcher | overview | center | settings | shortcuts
  quit
  Append --result to a desktop command for a JSON receipt.";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match execute(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn execute(args: &[&str]) -> Result<(), String> {
    match args {
        [] | ["--help" | "-h"] => println!("{USAGE}"),
        ["--version" | "-V"] => println!("lattidectl {}", env!("CARGO_PKG_VERSION")),
        ["widget", args @ ..] => return control::widget::publish(args),
        ["build", args @ ..] => return control::build::publish(args),
        ["quit"] => return control::quit(),
        ["status"] => {
            let s = control::snapshot().ok_or("Lattide 未运行")?;
            println!(
                "{}",
                json!({"workspace":s.current+1, "build":s.build.status.key(),
                "build_host": {
                    "source":s.build_source.map(|s|s.name()),
                    "protocol":(s.build.version != 0).then_some(s.build.version),
                    "updated_unix":(s.build.updated != 0).then_some(s.build.updated),
                    "retries":s.build.retries
                },
                "widget_hosts": s.widget_hosts.iter().map(|(source,info)|json!({
                    "source":source.name(),
                    "status":info.status.key(),
                    "protocol":(info.version!=0).then_some(info.version),
                    "updated_unix":(info.updated!=0).then_some(info.updated),
                    "retries":info.retries
                })).collect::<Vec<_>>(),
                "paused":s.paused, "warning":s.warning,
                "effects":s.effects.map(|e|json!({"enabled":e.enabled, "active":e.active, "inactive":e.inactive}))})
            );
        }
        ["watch", "--once"] => println!(
            "{}",
            event(&control::layout().ok_or("无法读取 Lattide 布局")?)
        ),
        #[cfg(windows)]
        ["watch"] => {
            use std::io::Write;
            return control::watch(|s| {
                let mut out = std::io::stdout().lock();
                writeln!(out, "{}", event(&s))
                    .and_then(|_| out.flush())
                    .is_ok()
            });
        }
        #[cfg(not(windows))]
        ["watch"] => return Err("Window management requires Windows.".into()),
        _ => {
            let plain = args.strip_suffix(&["--result"]);
            let outcome = control::send(command(plain.unwrap_or(args)).ok_or(USAGE)?)?.wait()?;
            if plain.is_some() {
                let status = match outcome {
                    Outcome::Applied => "applied",
                    Outcome::Accepted => "accepted",
                    Outcome::Unchanged => "unchanged",
                    Outcome::Rejected => "rejected",
                };
                println!("{}", json!({"result":status}));
            }
            if outcome == Outcome::Rejected {
                return Err("管理器拒绝了操作，请检查当前窗口和工作区".into());
            }
        }
    }
    Ok(())
}

fn command(args: &[&str]) -> Option<Command> {
    Some(match args {
        ["workspace", n] => match n.as_bytes() {
            [v @ b'1'..=b'9'] => Command::Workspace(v - b'1'),
            _ => return None,
        },
        ["focus-display", "prev"] => Command::Display(DisplayAction::FocusPrevious),
        ["focus-display", "next"] => Command::Display(DisplayAction::FocusNext),
        ["move-display", "prev"] => Command::Display(DisplayAction::MovePrevious),
        ["move-display", "next"] => Command::Display(DisplayAction::MoveNext),
        ["focus-display", id] => Command::Display(DisplayAction::Focus(DisplayId::parse(id)?)),
        ["move-display", id] => Command::Display(DisplayAction::Move(DisplayId::parse(id)?)),
        ["launcher"] => Command::Launcher,
        ["center"] => Command::Center,
        ["settings"] => Command::Settings,
        ["shortcuts"] => Command::Shortcuts,
        ["toggle-effects"] => Command::ToggleEffects,
        ["width"] => Command::Width,
        ["overview"] => Command::Overview,
        _ => return None,
    })
}

fn event(s: &Layout) -> Value {
    let windows = s
        .windows
        .iter()
        .map(|r| {
            json!({
                "id":r.id, "workspace":r.workspace+1, "column":r.column+1, "row":r.row+1,
                "selected":r.selected, "rows":r.rows,
                "active":r.active, "floating":r.floating, "tabbed":r.tabbed,
                "minimized":r.minimized, "expanded":r.expanded, "width":r.width
            })
        })
        .collect::<Vec<_>>();
    json!({"event":"layout","version":1,"workspace":s.current+1,"windows":windows,"paused":s.paused,"warning":s.warning})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_arguments() {
        assert_eq!(
            command(&["focus-display", "prev"]),
            Some(Command::Display(DisplayAction::FocusPrevious))
        );
        assert_eq!(
            command(&["move-display", "next"]),
            Some(Command::Display(DisplayAction::MoveNext))
        );
        let id = DisplayId::new(0x89ab_cdef_0123_4567).unwrap();
        assert_eq!(
            command(&["focus-display", "89abcdef01234567"]),
            Some(Command::Display(DisplayAction::Focus(id)))
        );
        assert_eq!(
            command(&["move-display", "89ABCDEF01234567"]),
            Some(Command::Display(DisplayAction::Move(id)))
        );
        for bad in [
            "0",
            "0000000000000000",
            "123456789abcdefg",
            "+123456789abcdef",
            "00000000000000001",
        ] {
            assert_eq!(command(&["focus-display", bad]), None);
            assert_eq!(command(&["move-display", bad]), None);
        }
        assert_eq!(command(&["move-display"]), None);
        for n in 1..=9 {
            assert_eq!(
                command(&["workspace", &n.to_string()]),
                Some(Command::Workspace(n - 1))
            );
        }
        for n in ["0", "10", "-1", "+2", "01", ""] {
            assert_eq!(command(&["workspace", n]), None);
        }
        assert!(execute(&["quit", "now"]).is_err());
        assert!(execute(&["watch", "oops"]).is_err());
    }
    #[test]
    fn layout_metadata_is_one_based_and_title_free() {
        let s = Layout {
            current: 2,
            windows: vec![control::Entry {
                workspace: 2,
                selected: true,
                rows: 2,
                ..Default::default()
            }],
            ..Default::default()
        };
        let event = event(&s);
        assert_eq!(event["workspace"], 3);
        let row = &event["windows"][0];
        assert_eq!(row["column"], 1);
        assert_eq!(row["workspace"], 3);
        assert_eq!(row["row"], 1);
        assert_eq!(row["rows"], 2);
        assert_eq!(row["selected"], true);
        assert!(row.get("title").is_none());
    }
}
