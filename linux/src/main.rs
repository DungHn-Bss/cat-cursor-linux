mod effects;
mod follower;
mod lang;
mod math;
mod model;
mod platform;
mod pose;
mod renderer;
mod rig;
mod sounds;
mod studio;
mod studio_draw;
mod style;
mod toys;
mod tray;

use std::f32::consts::PI;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use follower::{Follower, MouseSample};
use math::{wrap_angle, V2};
use model::Model;
use platform::Backend;
use pose::Act;
use style::Style;
use toys::Plaything;

fn run_logic_test() -> bool {
    let mut ok = true;
    let mut check = |name: &str, cond: bool, note: &str| {
        println!("{} {} {}", if cond { "PASS" } else { "FAIL" }, name, note);
        ok = ok && cond;
    };

    let run = |secs: f64, f: &mut Follower, g: &dyn Fn(f64, usize) -> MouseSample| -> Vec<Act> {
        let mut acts = Vec::new();
        let steps = (secs * 60.0) as usize;
        for i in 0..steps {
            f.step(1.0 / 60.0, g(i as f64 / 60.0, i));
            acts.push(f.anim.act);
        }
        acts
    };
    let at = |x: f32, y: f32| MouseSample {
        p: V2::new(x, y),
        ..Default::default()
    };
    let fresh = || {
        let mut f = Follower::default();
        f.size = 0.72;
        f.jump(V2::new(500.0, 500.0));
        run(1.5, &mut f, &|_, _| at(500.0, 500.0));
        f
    };

    let f = fresh();
    check("settles to idle", f.anim.act == Act::Idle, f.anim.act.raw());

    let mut f = fresh();
    let acts = run(0.6, &mut f, &|_, _| at(900.0, 500.0));
    check("runs right", acts.contains(&Act::Run), "");
    check("catches up right", (f.pos - V2::new(900.0, 500.0)).len() < 45.0, "");

    let mut f = fresh();
    let acts = run(1.0, &mut f, &|t, _| at(500.0 + 90.0 * t as f32, 500.0));
    check("slow move walks", acts.contains(&Act::Walk), "");

    let mut f = fresh();
    let acts = run(0.1, &mut f, &|_, i| MouseSample {
        p: V2::new(500.0, 500.0),
        left_clicks: if i == 2 { 1 } else { 0 },
        ..Default::default()
    });
    check("left click", acts.contains(&Act::LeftPaw), "");

    let mut f = fresh();
    let acts = run(0.1, &mut f, &|_, i| MouseSample {
        p: V2::new(500.0, 500.0),
        right_clicks: if i == 2 { 1 } else { 0 },
        ..Default::default()
    });
    check("right click", acts.contains(&Act::RightPaw), "");

    let mut f = fresh();
    let acts = run(0.1, &mut f, &|_, i| MouseSample {
        p: V2::new(500.0, 500.0),
        other_clicks: if i == 2 { 1 } else { 0 },
        ..Default::default()
    });
    check("middle click", acts.contains(&Act::BothPaws), "");

    let mut f = fresh();
    let acts = run(0.4, &mut f, &|_, _| MouseSample {
        p: V2::new(500.0, 500.0),
        scroll: 4.0,
        ..Default::default()
    });
    check("scroll rolls", acts.contains(&Act::Roll), "");

    let mut f = fresh();
    let acts = run(1.6, &mut f, &|t, _| {
        at(500.0 + 35.0 * (t as f32 * 2.0 * PI * 3.0).sin(), 500.0)
    });
    check("gentle shake purrs", acts.contains(&Act::Purr) && !acts.contains(&Act::Fall), "");

    let mut f = fresh();
    let acts = run(1.6, &mut f, &|t, _| {
        at(500.0 + 150.0 * (t as f32 * 2.0 * PI * 4.0).sin(), 500.0)
    });
    check("hard shake falls", acts.contains(&Act::Fall) && !acts.contains(&Act::Purr), "");

    let mut f = fresh();
    let acts = run(60.0, &mut f, &|_, _| at(500.0, 500.0));
    check("sits then sleeps", acts.contains(&Act::Sit) && f.anim.act == Act::Sleep, "");

    let mut f = fresh();
    f.toy = Plaything::Yarn;
    let acts = run(40.0, &mut f, &|_, _| at(500.0, 500.0));
    check("plays with yarn when idle", acts.contains(&Act::Play), "");

    let mut f = fresh();
    run(0.6, &mut f, &|_, _| at(900.0, 500.0));
    run(1.5, &mut f, &|_, _| at(900.0, 500.0));
    check(
        "turns back to face viewer",
        wrap_angle(f.anim.heading + 0.8).abs() < 0.15,
        &format!("{}", f.anim.heading),
    );

    let builtins = Style::builtins();
    check("has 12 built-ins + 6 heroes", builtins.len() == 18, &format!("{}", builtins.len()));
    let langs = lang::all();
    check("loads embedded languages", langs.len() >= 5, &format!("{}", langs.len()));

    for _ in 0..50 {
        let r = Style::random();
        let json = serde_json::to_string(&r).unwrap();
        let back: Style = serde_json::from_str(&json).unwrap();
        if back != r {
            check("style serde roundtrip", false, "");
            break;
        }
    }
    check("style serde roundtrip", true, "");

    ok
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--logictest") {
        std::process::exit(if run_logic_test() { 0 } else { 1 });
    }

    if let Some(i) = args.iter().position(|a| a == "--render-test") {
        let out = args.get(i + 1).map(|s| s.as_str()).unwrap_or("/tmp/cat_test.png");
        let style_id = args.get(i + 2).map(|s| s.as_str()).unwrap_or("marmalade");
        let style = Style::builtins()
            .into_iter()
            .find(|s| s.id == style_id)
            .unwrap_or_else(|| Style::builtins()[0].clone());
        match renderer::render_test_png(out, &style) {
            Ok(()) => {
                println!("Rendered {} to {}", style.name, out);
                return;
            }
            Err(e) => {
                eprintln!("Render test failed: {}", e);
                std::process::exit(1);
            }
        }
    }

    if args.iter().any(|a| a == "--settings") {
        if let Err(e) = studio::run_studio() {
            eprintln!("{}", e);
            std::process::exit(1);
        }
        return;
    }

    // For a keyboard shortcut set in the desktop's own settings: the running cat picks the change up.
    if args.iter().any(|a| a == "--toggle") {
        let mut m = Model::load();
        m.config.enabled = !m.config.enabled;
        m.save_config();
        return;
    }

    let mut backend = Backend::Auto;
    if let Some(i) = args.iter().position(|a| a == "--backend") {
        if let Some(b) = args.get(i + 1) {
            backend = match b.as_str() {
                "wayland" => Backend::Wayland,
                "x11" => Backend::X11,
                "gnome" => Backend::Gnome,
                _ => Backend::Auto,
            };
        }
    }

    let duration_secs = args
        .iter()
        .position(|a| a == "--duration")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse::<f64>().ok());

    let backend = backend.resolve();
    if backend == Backend::Gnome {
        // The cat is an X11 window here, but the OpenGL driver would prepare for Wayland and draw nothing.
        // Empty and not removed, because without the variable it tries "wayland-0" by itself.
        std::env::set_var("WAYLAND_DISPLAY", "");
    }

    let model = Arc::new(Mutex::new(Model::load()));
    if args.iter().any(|a| a == "--companion") {
        model.lock().unwrap().config.companion = true;
    }
    if let Some(i) = args.iter().position(|a| a == "--style") {
        if let Some(id) = args.get(i + 1) {
            model.lock().unwrap().config.selected = id.clone();
        }
    }

    let running = Arc::new(AtomicBool::new(true));
    if let Ok(mut signals) = signal_hook::iterator::Signals::new([signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM]) {
        let running = Arc::clone(&running);
        std::thread::spawn(move || {
            if signals.forever().next().is_some() {
                running.store(false, std::sync::atomic::Ordering::Relaxed);
            }
        });
    }

    let (tx, rx) = mpsc::channel();
    tray::spawn_tray(Arc::clone(&model), tx);

    let res = match backend {
        Backend::Wayland | Backend::Auto => platform::wayland::run_wayland(model, rx, running, duration_secs),
        Backend::X11 => platform::x11::run_x11(model, rx, running, duration_secs, None),
        Backend::Gnome => platform::gnome::listen()
            .and_then(|p| platform::x11::run_x11(model, rx, running, duration_secs, Some(p))),
    };

    if let Err(e) = res {
        log::error!("{}", e);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_backend_for_the_desktop() {
        assert_eq!(Backend::detect(false, "GNOME"), Backend::X11);
        assert_eq!(Backend::detect(true, "ubuntu:GNOME"), Backend::Gnome);
        assert_eq!(Backend::detect(true, "KDE"), Backend::Wayland);
        assert_eq!(Backend::detect(true, ""), Backend::Wayland);
    }

    #[test]
    fn copies_keep_their_names() {
        assert_eq!(model::copy_name("Fox"), "My Fox");
        assert_eq!(model::copy_name("My Fox"), "My Fox");
        assert_eq!(Style::default().says(), "MEOW!");
        assert_eq!(Style { word: "Hello".into(), ..Style::default() }.says(), "Hello");
    }

    #[test]
    fn adds_and_removes_a_language() {
        let dir = std::env::temp_dir().join(format!("cat-cursor-test-{}", std::process::id()));
        std::env::set_var("CATCURSOR_DIR", &dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("in.json");
        std::fs::write(&file, "{").unwrap();
        assert!(lang::add(&file).is_err());
        std::fs::write(&file, r#"{"language":"Nederlands","code":"../nl","texts":{"tab.style":"Stijl"}}"#).unwrap();
        let id = lang::add(&file).unwrap();
        assert_eq!(id, "own-nl"); // the file can't leave its folder
        assert!(lang::all().iter().any(|l| l.id == id && l.texts["tab.style"] == "Stijl"));
        lang::remove(&id);
        assert!(!lang::all().iter().any(|l| l.id == id));
        std::fs::write(&file, lang::template()).unwrap();
        assert!(lang::add(&file).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn logic_suite() {
        assert!(run_logic_test());
    }
}
