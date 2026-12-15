//! The shell's command-line arguments (listed in the crate docs); the others go to the game.

use bevy::prelude::*;

use crate::automation::Automation;

/// What the command line asked the shell for.
#[derive(Default)]
pub struct ShellArgs {
    /// `--perf`.
    pub perf: bool,
    /// `--windowed <w>x<h>`.
    pub size: Option<(u32, u32)>,
    /// `--window-at <x>,<y>`: the window's top left corner on the screen, in pixels (a hub that
    /// puts an editor beside another program's window).
    pub position: Option<(i32, i32)>,
    /// `--native`: the native Vulkan renderer instead of Bevy's, where the device has Vulkan.
    pub native: bool,
    /// `--no-vsync`: frames as fast as they go (also where no environment variable can be set,
    /// as on Android).
    pub no_vsync: bool,
    /// `--background`: the window is off the screen and takes no focus, for unattended runs
    /// (scripted input, `--screenshot`, `--exit-after`) while somebody works at the machine.
    pub background: bool,
    /// `--mute`: every sound at volume 0, for unattended runs that must not be heard.
    pub mute: bool,
    /// Not a flag: an app that edits nothing but shows files as they change (a scene viewer) sets
    /// it. The asset server then loads a changed file again; it needs Bevy's `file_watcher`
    /// feature, which such an app enables. Off, nothing is watched even if another package of
    /// the same build enabled that feature.
    pub watch_assets: bool,
    /// Not a flag: the assets folder, set by an app that opens a project's (an editor); `None`:
    /// next to the executable, else the app's development folder.
    pub asset_dir: Option<String>,
    pub(crate) automation: Automation,
}

impl ShellArgs {
    /// Takes the shell's arguments (with their values) out of `args`; the rest is returned in
    /// order, for the game to parse.
    pub fn parse(args: impl IntoIterator<Item = String>) -> (Self, Vec<String>) {
        let mut shell = Self::default();
        let mut rest = Vec::new();
        let mut args = args.into_iter();
        while let Some(flag) = args.next() {
            let mut value = || args.next().unwrap_or_else(|| panic!("{flag} needs a value"));
            match flag.as_str() {
                "--perf" => shell.perf = true,
                "--native" => shell.native = true,
                "--no-vsync" => shell.no_vsync = true,
                "--background" => shell.background = true,
                "--mute" => shell.mute = true,
                "--windowed" => {
                    let text = value();
                    let (w, h) = text.split_once('x').expect("--windowed expects WxH");
                    shell.size = Some((w.parse().expect("width"), h.parse().expect("height")));
                }
                "--window-at" => {
                    let text = value();
                    let (x, y) = text.split_once(',').expect("--window-at expects x,y");
                    shell.position = Some((x.trim().parse().expect("x"), y.trim().parse().expect("y")));
                }
                "--screenshot" => {
                    let text = value();
                    let (at, file) = text.split_once(':').expect("--screenshot expects seconds:file");
                    shell.automation.screenshots.push((at.parse().expect("seconds"), file.to_owned()));
                }
                "--exit-after" => shell.automation.exit_after = Some(value().parse().expect("seconds")),
                "--tap" | "--drag" => {
                    let text = value();
                    let mut parts = text.split(':');
                    let at: f32 = parts.next().and_then(|t| t.parse().ok()).expect("gesture time");
                    let mut point = || {
                        parts.next().and_then(|p| p.split_once(',')).map(|(x, y)| {
                            Vec2::new(x.parse().expect("pixel x"), y.parse().expect("pixel y"))
                        })
                    };
                    let from = point().expect("gesture needs x,y");
                    let to = point().unwrap_or(from);
                    shell.automation.gestures.push((at, from, to));
                }
                _ => rest.push(flag),
            }
        }
        (shell, rest)
    }
}

#[cfg(test)]
mod tests {
    use super::ShellArgs;

    #[test]
    fn shell_arguments_are_taken_and_the_rest_kept_in_order() {
        let args = "--no-content --bot --perf --mute --join 10.0.0.2 --screenshot 3:a.png --windowed 640x360 --window-at -8,40 --seed 1 --exit-after 4"
            .split(' ')
            .map(str::to_owned);
        let (shell, rest) = ShellArgs::parse(args);
        assert!(shell.perf && shell.mute);
        assert_eq!((shell.size, shell.position), (Some((640, 360)), Some((-8, 40))));
        assert_eq!(shell.automation.screenshots, vec![(3.0, "a.png".to_owned())]);
        assert_eq!(shell.automation.exit_after, Some(4.0));
        assert_eq!(rest, ["--no-content", "--bot", "--join", "10.0.0.2", "--seed", "1"]);
    }
}
