//! End-to-end check on a real Windows desktop: starts the app, uses it with a
//! synthetic mouse, keyboard and pen, and looks at the screen.
//!
//! `cargo run --release --example drive -- path\to\teach-it.exe out_folder`

#[cfg(not(windows))]
fn main() {
    eprintln!("Only on Windows.");
}

#[cfg(windows)]
#[path = "drive/desktop.rs"]
mod desktop;

#[cfg(windows)]
fn main() {
    lesson::main();
}

#[cfg(windows)]
mod lesson {
    use super::desktop::*;
    use std::path::PathBuf;
    use teach_core::color::Color;
    use teach_core::geom::{pt, IRect, Point};
    use teach_core::image::Image;
    use teach_it::settings::Settings;
    use teach_it::windows::events::Role;
    use teach_it::windows::screen::{capture, monitors};
    use teach_ui::panel::Event;
    use teach_ui::{Action, Format, PanelKind};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

    struct Report {
        out: PathBuf,
        failed: u32,
    }

    impl Report {
        fn check(&mut self, what: &str, ok: bool) {
            println!("{} {what}", if ok { "ok    " } else { "FAILED" });
            self.failed += u32::from(!ok);
        }

        fn shot(&self, name: &str) -> Image {
            wait(250);
            let image = capture(monitors()[0].area).expect("screen");
            std::fs::write(self.out.join(format!("{name}.png")), image.to_png()).unwrap();
            image
        }
    }

    fn wave(from: Point, w: f32, h: f32) -> Vec<Point> {
        (0..=90)
            .map(|i| {
                let t = i as f32 / 90.0;
                from + pt(t * w, (t * 9.0).sin() * h)
            })
            .collect()
    }

    fn circle(c: Point, r: f32) -> Vec<Point> {
        (0..=70)
            .map(|i| {
                let a = i as f32 / 70.0 * std::f32::consts::TAU;
                let wobble = 1.0 + 0.04 * (a * 5.0).sin();
                c + pt(a.cos(), a.sin()) * (r * wobble)
            })
            .collect()
    }

    fn close(a: Color, b: Color) -> bool {
        a.r.abs_diff(b.r) < 14 && a.g.abs_diff(b.g) < 14 && a.b.abs_diff(b.b) < 14
    }

    /// How many pixels of an area have a color.
    fn count(image: &Image, area: IRect, color: Color) -> usize {
        (area.y0..area.y1)
            .flat_map(|y| (area.x0..area.x1).map(move |x| (x, y)))
            .filter(|&(x, y)| image.color_at(x, y).is_some_and(|c| close(c, color)))
            .count()
    }

    pub fn main() {
        prepare();
        let mut args = std::env::args().skip(1);
        let exe = args.next().expect("path of the app");
        let out = PathBuf::from(args.next().unwrap_or(".".into()));
        std::fs::create_dir_all(&out).unwrap();
        let mut r = Report { out, failed: 0 };
        println!("screens: {:?}", monitors());
        open_chat();
        wait(500);
        let before = r.shot("0-before");
        hidden_from_students(&exe, &mut r, &before);
        whole_lesson(&exe, &mut r);
        println!("{} failed", r.failed);
        std::process::exit(r.failed.min(1) as i32);
    }

    /// With the default settings the toolbar must not appear in captures.
    fn hidden_from_students(exe: &str, r: &mut Report, before: &Image) {
        let mut app = App::start(exe, &Settings::default());
        let place = window(Role::Toolbar);
        r.check("the toolbar opens", place.is_some());
        let Some(place) = place else { return };
        let now = r.shot("1-what-students-see");
        r.check(
            "students do not see the toolbar",
            count(&now, place, PAPER) == count(before, place, PAPER),
        );
        shortcut('1');
        r.check("a shortcut starts drawing", window(Role::Canvas).is_some());
        println!("pens: {:?}", window(Role::Pens));
        let area = monitors()[0].area;
        drag(&wave(pt(300.0, area.height() as f32 * 0.4), 400.0, 60.0));
        let now = r.shot("2-students-see-the-drawing");
        let red = Settings::default().color;
        let ink = count(&now, IRect::new(290, 0, 720, area.y1), red);
        println!("drawing: {ink} pixels");
        r.check("students see the drawing", ink > 900);
        if ink == 0 {
            println!("canvas after: {:?}", window(Role::Canvas));
            click(button(Action::Draw));
            println!("canvas after click: {:?}", window(Role::Canvas));
            drag(&wave(pt(300.0, area.height() as f32 * 0.6), 400.0, 60.0));
            let now = r.shot("2b-second-try");
            println!("second try: {}", count(&now, area, red));
            keys(&[VK_CONTROL, VK_S]);
            println!("kept: {}", class().shots().len());
            if let Some(p) = class().path(0) {
                std::fs::copy(p, r.out.join("2c-kept.png")).unwrap();
            }
        }
        r.check("the app closes in two clicks", app.quit());
    }

    fn whole_lesson(exe: &str, r: &mut Report) {
        // Visible, so that the pictures show the interface.
        let settings = Settings {
            hidden_from_share: false,
            pinned: vec![PanelKind::Colors],
            ..Settings::default()
        };
        let red = settings.color;
        let mut app = App::start(exe, &settings);
        let (idle, cpu) = app.usage();
        wait(3000);
        let used = app.usage().1 - cpu;
        println!(
            "memory at rest: {idle:.1} MB, processor: {:.2} %",
            used / 0.03
        );
        let area = monitors()[0].area;
        let (w, h) = (area.width() as f32, area.height() as f32);

        // Mouse.
        click(button(Action::Draw));
        r.shot("3-pens");
        r.check("the pens open", window(Role::Pens).is_some());
        drag(&wave(pt(300.0, h * 0.25), 400.0, 40.0));
        r.check("the pens close when drawing", window(Role::Pens).is_none());
        drag(&circle(pt(w * 0.5, h * 0.6), 110.0));
        let now = r.shot("4-drawing");
        println!("memory while drawing: {:.1} MB", app.usage().0);
        let right = IRect::new((w * 0.5) as i32 + 60, 0, w as i32 - 260, h as i32);
        r.check("the mouse draws", count(&now, right, red) > 200);

        // Pen: the end of the stroke must be thicker than its start.
        keys(&[VK_DELETE]);
        let line: Vec<Point> = (0..60)
            // Not straight, or it would become a perfect line of even width.
            .map(|i| {
                pt(
                    300.0 + i as f32 * 6.0,
                    h * 0.5 + (i as f32 * 0.2).sin() * 30.0,
                )
            })
            .collect();
        let injected = pen_stroke(&line);
        let now = r.shot("5-pen");
        let part = |x: i32| count(&now, IRect::new(x, 0, x + 60, h as i32), red);
        let (thin, thick) = (part(320), part(580));
        println!("pen stroke: {thin} then {thick} pixels");
        if injected {
            r.check("a pen draws with pressure", thin > 0 && thick > thin);
        } else {
            println!("skipped: this machine cannot simulate a pen");
        }

        // Sharing.
        keys(&[VK_CONTROL, VK_C]);
        let png = clipboard_png();
        r.check("Ctrl+C copies a PNG", png.is_some());
        r.check("Ctrl+C copies a bitmap", clipboard_has_bitmap());
        if let Some(png) = png {
            std::fs::write(r.out.join("6-copied.png"), png).unwrap();
        }
        r.shot("7-message");

        // Mouse free again.
        keys(&[VK_ESCAPE]);
        let clicks = chat_clicks();
        click(pt(w * 0.5, h * 0.8));
        r.check("the mouse is free again", chat_clicks() == clicks + 1);
        let now = r.shot("8-mouse-free");
        r.check(
            "the drawing stays",
            count(&now, IRect::new(300, 0, 660, h as i32), red) > 100,
        );

        // Zoom.
        move_to(pt(w * 0.3, h * 0.5));
        shortcut('2');
        wait(400);
        wheel(2);
        wait(400);
        drag(&wave(pt(w * 0.3, h * 0.7), 300.0, 40.0));
        r.shot("9-zoom");
        println!("memory while zoomed: {:.1} MB", app.usage().0);
        keys(&[VK_ESCAPE]);

        // Board and typing.
        click(button(Action::Board));
        let now = r.shot("10-board");
        let middle = now.color_at((w * 0.6) as i32, (h * 0.6) as i32);
        r.check(
            "the board covers the screen",
            middle.is_some_and(|c| close(c, teach_ui::panel::BLACKBOARD)),
        );
        drag(&wave(pt(300.0, h * 0.3), 400.0, 50.0));
        keys(&[VK_T]);
        click(pt(300.0, h * 0.6));
        for c in [VK_H, VK_E, VK_L, VK_L, VK_O] {
            keys(&[c]);
        }
        r.shot("11-board-writing");
        println!("memory on the board: {:.1} MB", app.usage().0);

        // Color dropper.
        shortcut('4');
        move_to(pt(500.0, h * 0.3));
        r.shot("12-dropper");
        r.check("the dropper opens", window(Role::Picker).is_some());
        click(pt(w * 0.6, h * 0.6));
        r.check("the dropper closes", window(Role::Picker).is_none());

        // Class summary: the screen copied before is in, the board joins.
        keys(&[VK_CONTROL, VK_S]);
        r.check("two pictures were kept", class().shots().len() == 2);
        click(button(Action::Summary));
        r.shot("13-summary");
        println!("memory with the summary: {:.1} MB", app.usage().0);
        r.check("the summary opens", window(Role::Summary).is_some());
        click(summary_button(Event::Export(Format::Pdf)));
        wait(1000);
        r.shot("14-pdf-ready");
        let pdf = class().folder().and_then(|f| {
            let mut files = std::fs::read_dir(f).ok()?.flatten().map(|e| e.path());
            files.find(|p| p.extension().is_some_and(|e| e == "pdf"))
        });
        r.check("the PDF is there", pdf.is_some());
        r.check("the PDF can be pasted", clipboard_has_files());
        if let Some(pdf) = pdf {
            std::fs::copy(pdf, r.out.join("summary.pdf")).unwrap();
        }

        // Back to the chat.
        keys(&[VK_CONTROL, VK_C]);
        let pastes = chat_pastes();
        keys(&[VK_CONTROL, VK_V]);
        wait(500);
        r.check(
            "Ctrl+V goes back to the chat and pastes there",
            chat_pastes() > pastes,
        );

        shortcut('1');
        keys(&[VK_DELETE]);
        keys(&[VK_ESCAPE]);
        wait(1500);
        println!("memory after the lesson: {:.1} MB", app.usage().0);
        r.shot("15-end");
        r.check("the board was saved", data_file("board.json").exists());
        r.check("the app closes again", app.quit());
        r.check("no crash was logged", !data_file("crash.txt").exists());
    }
}
