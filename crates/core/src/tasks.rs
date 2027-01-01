//! Which app buttons the bar shows, and matching windows to apps.

/// The app that is also the desktop.
pub const EXPLORER: &str = "Microsoft.Windows.Explorer";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub id: String,
    pub windows: Vec<isize>,
    pub pinned: bool,
}

/// `order` is the user's arrangement and survives between calls; new apps go to its end.
/// `windows` are `(window, app id)`, front to back.
pub fn arrange(order: &mut Vec<String>, pins: &[String], windows: &[(isize, String)], hidden: &[String]) -> Vec<Task> {
    let mut seen = std::collections::HashSet::new();
    order.retain(|id| (pins.contains(id) || windows.iter().any(|w| w.1 == *id)) && seen.insert(id.clone()));
    for p in pins {
        if !order.contains(p) {
            // After the pin before it, so that pins keep their order when nothing was moved.
            let i = pins.iter().position(|x| x == p).unwrap_or(0);
            let at = pins[..i].iter().rev().find_map(|q| order.iter().position(|o| o == q)).map_or(0, |x| x + 1);
            order.insert(at, p.clone());
        }
    }
    // Older windows are at the back.
    for (_, id) in windows.iter().rev() {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    order.iter().filter(|id| !hidden.contains(id)).map(|id| Task { id: id.clone(), windows: windows.iter().filter(|w| w.1 == *id).map(|w| w.0).collect(), pinned: pins.contains(id) }).collect()
}

/// Pins first and in their order, then the rest as it was. For when the pins become known after the open windows.
pub fn pins_first(order: &mut [String], pins: &[String]) {
    order.sort_by_key(|id| pins.iter().position(|p| p == id).unwrap_or(pins.len()));
}

/// Finds the installed app a window belongs to. `apps` are `(id, program behind the shortcut)`.
pub fn match_app(aumid: &str, exe: &str, apps: &[(&str, &str)]) -> Option<usize> {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    if !aumid.is_empty() {
        if let Some(i) = apps.iter().position(|a| same(a.0, aumid)) {
            return Some(i);
        }
    }
    if exe.is_empty() {
        return None;
    }
    // Folder windows do not say whose they are.
    if exe.to_lowercase().ends_with("\\explorer.exe") {
        if let Some(i) = apps.iter().position(|a| same(a.0, EXPLORER)) {
            return Some(i);
        }
    }
    if let Some(i) = apps.iter().position(|a| same(a.1, exe)) {
        return Some(i);
    }
    // Launchers that update themselves: `…\Name\Update.exe` or `…\Name\Name.exe` starts `…\Name\app-1.2\Name.exe`.
    let split = |p: &str| p.rfind('\\').map(|i| (p[..=i].to_lowercase(), p[i + 1..].to_lowercase()));
    let (dir, name) = split(exe)?;
    let same_name = apps.iter().enumerate().filter_map(|(i, a)| {
        let (d, n) = split(a.1)?;
        ((n == "update.exe" || n == name) && dir.starts_with(&d)).then_some((i, d.len()))
    }).reduce(|best, cand| if cand.1 > best.1 { cand } else { best }).map(|(i, _)| i);
    // Games are below the folder of Steam, but they are not Steam.
    if same_name.is_some() || dir.contains("\\steamapps\\") {
        return same_name;
    }
    // Programs that leave their windows to a helper further down: `…\Steam.exe` to `…\bin\steamwebhelper.exe`,
    // `…\Name.Launcher.exe` to `…\v1.2\Name.Client.exe`.
    apps.iter().enumerate().filter_map(|(i, a)| {
        let (d, n) = split(a.1)?;
        let own = n.trim_end_matches(".exe").trim_end_matches("launcher").trim_end_matches(['.', '-', '_', ' ']);
        (own.len() > 2 && name.starts_with(own) && dir.len() > d.len() && dir.starts_with(&d)).then_some((i, d.len()))
    }).reduce(|best, cand| if cand.1 > best.1 { cand } else { best }).map(|(i, _)| i)
}

/// The pins, with those that cannot be started exchanged for the app they stand for. That is a helper pinned
/// from its window, or a name that only the shortcut on the taskbar uses. `shortcuts` are what is pinned there,
/// `(id, program)`. If the program is in no list of apps, it goes by its path. A pin that nobody recognises stays as it is.
pub fn mend(pins: &[String], shortcuts: &[(String, String)], apps: &[(&str, &str)]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for p in pins {
        let known = apps.iter().find(|a| a.0 == p).or_else(|| apps.iter().find(|a| a.0.eq_ignore_ascii_case(p))).map(|a| a.0);
        let exe = if p.contains(":\\") { p } else { shortcuts.iter().find(|s| s.0 == *p).map_or("", |s| &s.1) };
        let app = if known.is_some() { None } else { match_app("", exe, apps) };
        let id = match (known, app) {
            (Some(id), _) => id,
            (None, Some(i)) => apps[i].0,
            (None, None) if exe.is_empty() || apps.is_empty() => p,
            (None, None) => exe,
        };
        let id = id.to_string();
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn ids(t: &[Task]) -> String {
        t.iter().map(|t| t.id.as_str()).collect()
    }
    #[test]
    fn pins_first_then_open_ones() {
        let mut o = vec![];
        let w = [(1, "x".to_string()), (2, "b".into()), (3, "y".into()), (4, "x".into())];
        let t = arrange(&mut o, &s(&["a", "b"]), &w, &[]);
        assert_eq!(ids(&t), "abxy");
        assert_eq!((t[2].windows.as_slice(), t[2].pinned, t[0].windows.len()), (&[1, 4][..], false, 0));
        // Moved by the user: the arrangement holds, a closed app leaves, a new pin finds its place.
        o = s(&["x", "a", "b", "y"]);
        let t = arrange(&mut o, &s(&["a", "c", "b"]), &w[..2], &[]);
        assert_eq!(ids(&t), "xacb");
        assert_eq!(ids(&arrange(&mut o, &s(&["a"]), &w, &s(&["x"]))), "aby");
    }
    #[test]
    fn a_helper_belongs_to_its_app() {
        let apps = [("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Go", r"C:\P\go.exe")];
        assert_eq!(match_app("", r"C:\Steam\bin\cef\steamwebhelper.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\P\Vpn\v5.1\Vpn.Client.exe", &apps), Some(1));
        assert_eq!(match_app("", r"C:\Steam\steamapps\common\World\steamworld.exe", &apps), None, "a game is not Steam");
        assert_eq!(match_app("", r"C:\Steam\steamreport.exe", &apps), None, "next to the app, not below it");
        assert_eq!(match_app("", r"C:\P\Other\gopher.exe", &apps), None, "too short a name to go by");
    }
    #[test]
    fn nearest_matching_installed_app_beats_a_generic_ancestor() {
        let apps = [("parent", r"C:\Apps\Update.exe"), ("child", r"C:\Apps\Child\Update.exe")];
        assert_eq!(match_app("", r"C:\Apps\Child\app-1.2\Child.exe", &apps), Some(1));
        assert_eq!(match_app("", r"C:\Apps\Child2\app-1.2\Child2.exe", &apps), Some(0));
        let equal = [("first", r"C:\Apps\Update.exe"), ("second", r"C:\Apps\Child.exe")];
        assert_eq!(match_app("", r"C:\Apps\app-1.2\Child.exe", &equal), Some(0));
        let helpers = [("parent", r"C:\Apps\Helper.Launcher.exe"), ("child", r"C:\Apps\Child\Helper.Launcher.exe")];
        assert_eq!(match_app("", r"C:\Apps\Child\bin\Helper.Client.exe", &helpers), Some(1));
    }
    #[test]
    fn pins_that_cannot_be_started_are_exchanged() {
        let apps = [("Edge", r"C:\Edge\msedge.exe"), ("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe")];
        let shortcuts = [("Vpn.Taskbar", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Only.Pinned", r"D:\only.exe"), ("Edge", r"C:\old.exe")];
        let shortcuts = shortcuts.map(|(id, exe)| (id.to_string(), exe.to_string()));
        let pins = s(&["Edge", r"C:\Steam\bin\cef\steamwebhelper.exe", "Vpn.Taskbar", "Gone", r"C:\other.exe", "Steam", "Only.Pinned"]);
        let good = mend(&pins, &shortcuts, &apps);
        assert_eq!(good, s(&["Edge", "Steam", "Vpn", "Gone", r"C:\other.exe", r"D:\only.exe"]));
        assert_eq!(mend(&good, &shortcuts, &apps), good);
        assert_eq!(mend(&pins, &shortcuts, &[]), pins, "before the apps are known");
    }
    #[test]
    fn pins_that_come_late_still_lead() {
        let w = [(1, "c".to_string()), (2, "x".into()), (3, "a".into())];
        let mut o = vec![];
        arrange(&mut o, &[], &w, &[]);
        let pins = s(&["a", "b", "c"]);
        pins_first(&mut o, &pins);
        assert_eq!(ids(&arrange(&mut o, &pins, &w, &[])), "abcx");
    }
    #[test]
    fn whose_window() {
        let apps = [
            ("Brave", r"C:\Brave\brave.exe"),
            ("Discord.Discord", r"C:\L\Discord\Update.exe"),
            ("Edge", r"C:\Edge\msedge.exe"),
            ("Kit", r"C:\Windows\explorer.exe"),
            ("Microsoft.Windows.Explorer", ""),
        ];
        assert_eq!(match_app("", r"C:\Windows\Explorer.EXE", &apps), Some(4));
        assert_eq!(match_app("brave", r"C:\other.exe", &apps), Some(0));
        assert_eq!(match_app("", r"c:\edge\MSEDGE.exe", &apps), Some(2));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Discord.exe", &apps), Some(1));
        let apps = [("Discord.Discord", r"C:\L\Discord\Discord.exe")];
        assert_eq!(match_app("", r"C:\L\discord\app-1.0\Discord.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Tool.exe", &apps), None);
        assert_eq!(match_app("Unknown", r"C:\L\tool.exe", &apps), None);
        assert_eq!(match_app("", "", &[("a", "")]), None);
    }
}
#[cfg(test)] mod pin_id_case_regression {
 use super::*;
 fn s(v:&[&str])->Vec<String>{v.iter().map(|x|x.to_string()).collect()}
 #[test] fn installed_app_identifier_is_canonicalized_when_pin_case_differs(){
  let apps=[("Discord.Discord",r"C:\Discord\Update.exe"),("Brave",r"C:\Brave\brave.exe")];
  let pins=s(&["discord.discord","Discord.Discord","BRAVE","Unknown"]);
  let result=mend(&pins,&[],&apps);
  assert_eq!(result,s(&["Discord.Discord","Brave","Unknown"]));
  let mut order=vec![];let windows=[(42,"Discord.Discord".to_string())];
  let tasks=arrange(&mut order,&result,&windows,&[]);assert_eq!(tasks.len(),3);assert_eq!(tasks[0].windows,vec![42]);assert!(tasks[0].pinned);
 }
 #[test] fn unknown_and_no_catalog_keep_existing_semantics(){
  let pins=s(&["Alpha","alpha",r"C:\other.exe"]);assert_eq!(mend(&pins,&[],&[]),pins);
 }
 #[test] fn exact_catalog_identity_precedes_stale_shortcut_and_case_match(){
  let apps=[("APP",r"C:\A\a.exe"),("App",r"C:\B\b.exe"),("Other",r"C:\Other\other.exe")];
  let shortcuts=[("app".to_string(),r"C:\Other\other.exe".to_string())];
  assert_eq!(mend(&s(&["App","app","APP"]),&shortcuts,&apps),s(&["App","APP"]));
  assert_eq!(mend(&s(&["C:\\Unknown\\App.exe","c:\\unknown\\app.exe"]),&[],&apps),s(&["C:\\Unknown\\App.exe","c:\\unknown\\app.exe"]));
 }
}
