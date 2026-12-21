use super::{
    DesktopApp, application_dirs, fuzzy_query_apps, get_icon_from_desktop_entry, guess_icon_with,
    parse_desktop_file, validate_icon_with,
};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn sample_app(id: &str, name: &str, exec: &str, usage_score: i32) -> DesktopApp {
    DesktopApp {
        id: id.to_string(),
        name: name.to_string(),
        icon: format!("{id}-icon"),
        comment: String::new(),
        generic_name: String::new(),
        exec_string: exec.to_string(),
        categories: vec!["Development".to_string()],
        keywords: vec![],
        run_in_terminal: false,
        usage_score,
        score: None,
    }
}

#[test]
fn empty_fuzzy_query_returns_all_apps_without_20_cap_and_sorts_by_usage_then_name() {
    let mut apps = Vec::new();
    for idx in 0..25 {
        apps.push(sample_app(
            &format!("app-{idx}.desktop"),
            &format!("App {idx:02}"),
            &format!("app{idx}"),
            if idx == 12 { 100 } else { 0 },
        ));
    }
    let all = fuzzy_query_apps(&apps, "");
    assert_eq!(all.len(), 25);
    assert_eq!(all[0].id, "app-12.desktop");
    assert_eq!(all[1].id, "app-0.desktop");
}

#[test]
fn non_empty_fuzzy_query_matches_qml_weights_ignores_categories_and_caps_at_15() {
    let mut apps = Vec::new();
    for idx in 0..18 {
        apps.push(sample_app(
            &format!("term-{idx}.desktop"),
            &format!("Term {idx:02}"),
            "term",
            0,
        ));
    }
    apps.push(sample_app(
        "unrelated.desktop",
        "Unrelated",
        "unrelated",
        50,
    ));
    assert!(fuzzy_query_apps(&apps, "development").is_empty());

    let results = fuzzy_query_apps(&apps, "term");
    assert_eq!(results.len(), 15);
    assert_eq!(results[0].score, Some(90 + 55 + 45));
}

#[test]
fn guess_icon_and_validate_icon_match_app_search_qml_precedence() {
    let mut kitty = sample_app("kitty.desktop", "Kitty", "kitty", 0);
    kitty.icon = "kitty".to_string();
    kitty.keywords = vec!["terminal".to_string()];
    let apps = vec![kitty];

    assert_eq!(
        get_icon_from_desktop_entry(&apps, "terminal"),
        Some("kitty")
    );
    assert_eq!(
        guess_icon_with(&apps, "code-url-handler", |_| false),
        "visual-studio-code"
    );
    assert_eq!(
        guess_icon_with(&apps, "steam_app_730", |_| false),
        "steam_icon_730"
    );
    assert_eq!(
        guess_icon_with(&apps, "Minecraft 1.21", |_| false),
        "minecraft"
    );
    assert_eq!(
        guess_icon_with(&apps, "org.xfce.polkit", |_| false),
        "system-lock-screen"
    );
    assert_eq!(
        guess_icon_with(&apps, "gcr-prompter", |_| false),
        "system-lock-screen"
    );
    assert_eq!(
        guess_icon_with(&apps, "org.mozilla.firefox", |name| name == "firefox"),
        "firefox"
    );
    assert_eq!(
        guess_icon_with(&apps, "My Cool App", |name| name == "my-cool-app"),
        "my-cool-app"
    );
    assert_eq!(
        validate_icon_with("/nonexistent/icon.png", |_| false),
        "image-missing"
    );
    assert_eq!(validate_icon_with("kitty", |n| n == "kitty"), "kitty");
    assert_eq!(validate_icon_with("", |_| true), "image-missing");
}

#[test]
fn parse_desktop_file_skips_hidden_entries_and_scans_user_and_system_dirs() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("wiredos-hidden-{nanos}.desktop"));
    fs::write(
        &path,
        "[Desktop Entry]\nName=Hidden App\nExec=/bin/true\nHidden=true\n",
    )
    .unwrap();
    assert!(parse_desktop_file(&path).is_none());
    let _ = fs::remove_file(path);

    let dirs = application_dirs();
    assert!(
        dirs.iter()
            .any(|d| d.ends_with(".local/share/applications"))
    );
    assert!(
        dirs.iter()
            .any(|d| d == Path::new("/usr/share/applications"))
    );
    assert!(
        dirs.iter()
            .any(|d| d == Path::new("/var/lib/flatpak/exports/share/applications"))
    );
    assert!(
        dirs.iter()
            .any(|d| d.ends_with(".local/share/flatpak/exports/share/applications"))
    );
}

#[test]
fn desktop_override_priority_and_incremental_create_delete() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::temp_dir().join(format!("wiredos-apps-{nanos}"));
    let local_dir = base.join("local");
    let sys_dir = base.join("sys");
    let flatpak_dir = base.join("flatpak");
    fs::create_dir_all(&local_dir).unwrap();
    fs::create_dir_all(&sys_dir).unwrap();
    fs::create_dir_all(&flatpak_dir).unwrap();

    // System entry
    fs::write(
        sys_dir.join("dup.desktop"),
        "[Desktop Entry]\nName=System Dup\nExec=/bin/false\n",
    )
    .unwrap();
    // Local override for the same desktop ID
    fs::write(
        local_dir.join("dup.desktop"),
        "[Desktop Entry]\nName=Local Dup\nExec=/bin/true\n",
    )
    .unwrap();
    // Flatpak entry
    let fp_path = flatpak_dir.join("org.example.App.desktop");
    fs::write(
        &fp_path,
        "[Desktop Entry]\nName=Flatpak App\nExec=/bin/true\n",
    )
    .unwrap();

    let dirs = vec![local_dir, sys_dir, flatpak_dir, base.join("missing")];
    let apps = super::scan_desktop_apps_in_dirs_for_desktops(&dirs, &[]);
    assert_eq!(apps.len(), 2);
    assert_eq!(
        apps.iter().find(|a| a.id == "dup.desktop").unwrap().name,
        "Local Dup"
    );
    assert!(apps.iter().any(|a| a.id == "org.example.App.desktop"));

    // Incremental delete
    fs::remove_file(&fp_path).unwrap();
    let apps_after = super::scan_desktop_apps_in_dirs_for_desktops(&dirs, &[]);
    assert_eq!(apps_after.len(), 1);
    assert!(!apps_after.iter().any(|a| a.id == "org.example.App.desktop"));

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn desktop_only_show_in_and_not_show_in() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("wiredos-showin-{nanos}"));
    fs::create_dir_all(&dir).unwrap();

    let only_hypr = dir.join("hypr.desktop");
    fs::write(
        &only_hypr,
        "[Desktop Entry]\nName=Hypr Tool\nExec=/bin/true\nOnlyShowIn=Hyprland;\n",
    )
    .unwrap();
    let not_hypr = dir.join("gnome.desktop");
    fs::write(
        &not_hypr,
        "[Desktop Entry]\nName=Gnome Tool\nExec=/bin/true\nNotShowIn=Hyprland;\n",
    )
    .unwrap();

    let hypr = vec!["hyprland".to_string()];
    assert!(super::parse_desktop_file_for_desktops(&only_hypr, &hypr).is_some());
    assert!(super::parse_desktop_file_for_desktops(&not_hypr, &hypr).is_none());

    let gnome = vec!["gnome".to_string()];
    assert!(super::parse_desktop_file_for_desktops(&only_hypr, &gnome).is_none());
    assert!(super::parse_desktop_file_for_desktops(&not_hypr, &gnome).is_some());

    let _ = fs::remove_dir_all(&dir);
}
