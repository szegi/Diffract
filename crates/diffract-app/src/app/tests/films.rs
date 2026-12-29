//! Records the animated pictures of the README from the real app.
//!
//! Needs ffmpeg. Run it with
//! `cargo test --release -p diffract films -- --ignored`.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use diffract_core::Side;
use eframe::egui::{pos2, vec2, Event, Key, Modifiers, Pos2, Rect};
use egui_kittest::kittest::Queryable;
use serde_json::{json, Value};

use super::driver::{Driver, TestFolder};
use crate::app::{Action, LargeAction, ManyAction, Start};
use crate::model::labels::SortSuggestion;
use crate::model::{FilterMode, View};

struct Film {
    name: &'static str,
    driver: Driver,
    folder: TestFolder,
    /// What ffmpeg reads: every picture and how long it stays.
    list: String,
    frames: usize,
    pointer: Pos2,
}

impl Film {
    fn new(name: &'static str) -> Film {
        let mut driver = Driver::with(vec2(1180.0, 700.0), Start::default());
        driver.harness.set_render_cursor(true);
        let mut film = Film {
            name,
            driver,
            folder: TestFolder::new(&format!("film-{name}")),
            list: String::new(),
            frames: 0,
            pointer: pos2(600.0, 360.0),
        };
        film.point_at(film.pointer);
        film
    }

    fn shot(&mut self, milliseconds: u32) {
        let path = self.folder.path(&format!("{:04}.png", self.frames));
        self.driver.harness.render().unwrap().save(&path).unwrap();
        let path = path.display().to_string().replace('\\', "/");
        let seconds = f64::from(milliseconds) / 1000.0;
        writeln!(self.list, "file '{path}'\nduration {seconds}").unwrap();
        self.frames += 1;
    }

    fn point_at(&mut self, at: Pos2) {
        self.driver.harness.hover_at(at);
        self.driver.harness.run_steps(2);
        self.pointer = at;
    }

    fn move_to(&mut self, target: Pos2) {
        const STEPS: u8 = 6;
        let start = self.pointer;
        for step in 1..=STEPS {
            let t = f32::from(step) / f32::from(STEPS);
            self.point_at(start.lerp(target, t * t * (3.0 - 2.0 * t)));
            self.shot(45);
        }
    }

    fn click_at(&mut self, target: Pos2, hold: u32) {
        self.move_to(target);
        self.driver.harness.drag_at(target);
        self.driver.harness.drop_at(target);
        self.driver.settle();
        self.shot(hold);
    }

    /// Where the n-th thing with this label is.
    fn place(&self, label: &str, index: usize) -> Rect {
        let mut nodes = self.driver.harness.query_all_by_label(label);
        let node = nodes.nth(index);
        node.unwrap_or_else(|| panic!("no {label}")).rect()
    }

    fn click(&mut self, label: &str, hold: u32) {
        let center = self.place(label, 0).center();
        self.click_at(center, hold);
    }

    /// Click a difference in the list.
    fn click_difference(&mut self, path: &str, hold: u32) {
        let model = &mut self.driver.app().model;
        let mode = model.settings.list_mode;
        let comparison = model.comparison.clone().unwrap();
        let session = comparison.session().unwrap();
        let mut changes = session.cmp.changes.iter();
        let change = changes.position(|c| c.path() == path).unwrap();
        let row = model.changes.row_of(change, session, mode);
        self.click_row(row.unwrap(), hold);
    }

    fn click_row(&mut self, row: usize, hold: u32) {
        let place = self.driver.app().sidebar.bring_row(row);
        self.driver.harness.run_steps(2);
        self.click_at(place + vec2(120.0, 0.0), hold);
    }

    fn type_text(&mut self, text: &str, hold: u32) {
        for character in text.chars() {
            let event = Event::Text(character.to_string());
            self.driver.harness.event(event);
            self.driver.harness.run_steps(2);
            self.shot(90);
        }
        self.driver.settle();
        self.shot(hold);
    }

    fn act(&mut self, action: Action, hold: u32) {
        self.driver.act(action);
        self.shot(hold);
    }

    fn save(self) {
        let list = self.folder.path("list.txt");
        // The last picture has to be named once more for its time to count.
        let last = self.list.lines().rev().nth(1).unwrap();
        fs::write(&list, format!("{}{last}\n", self.list)).unwrap();
        let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        let filter = "scale=1040:-2:flags=lanczos,split[a][b];\
                      [a]palettegen=max_colors=160:stats_mode=full[p];\
                      [b][p]paletteuse=dither=none:diff_mode=rectangle";
        let status = Command::new("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "concat",
                "-safe",
                "0",
                "-i",
            ])
            .arg(&list)
            .args(["-fps_mode", "vfr", "-filter_complex", filter, "-loop", "0"])
            .arg(docs.join(format!("{}.gif", self.name)))
            .status()
            .expect("ffmpeg is installed");
        assert!(status.success());
    }
}

fn text(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap()
}

#[test]
#[ignore = "records docs/overview.gif"]
fn films_overview() {
    let mut film = Film::new("overview");
    film.shot(700);
    film.click("Load the sample", 1500);
    for path in ["status", "customer.tier", "payment.captured"] {
        film.click_difference(path, 1000);
    }
    film.click("Next", 900);
    film.click("Inline", 1500);
    film.click("Edit", 1700);
    film.save();
}

#[test]
#[ignore = "records docs/changes.gif"]
fn films_changes() {
    let mut film = Film::new("changes");
    film.driver.click("Load the sample");
    film.shot(900);
    for (path, hold) in [
        ("customer.name", 2200),
        ("customer.address.postcode", 1700),
        ("metadata.campaign", 1900),
        ("items[1]", 2200),
        ("shipping.eta", 1900),
    ] {
        film.click_difference(path, hold);
    }
    film.save();
}

#[test]
#[ignore = "records docs/filter.gif"]
fn films_filter() {
    let mut film = Film::new("filter");
    film.driver.click("Load the sample");
    film.shot(700);
    film.move_to(pos2(500.0, 22.0));
    for (word, mode) in [
        ("city", FilterMode::Both),
        ("price", FilterMode::Both),
        ("mug", FilterMode::Values),
    ] {
        film.driver.app().model.settings.filter_mode = mode;
        film.driver.press(Modifiers::COMMAND, Key::F);
        film.type_text(word, 2000);
    }
    film.save();
}

/// Two versions of a list of products.
fn products() -> [String; 2] {
    const MATERIALS: [&str; 8] = [
        "Oak", "Linen", "Stone", "Wool", "Glass", "Copper", "Walnut", "Cotton",
    ];
    const THINGS: [&str; 7] = ["lamp", "mug", "rug", "vase", "chair", "shelf", "tray"];
    let mut old: Vec<Value> = Vec::new();
    for i in 0..240 {
        old.push(json!({
            "id": 1000 + i,
            "name": format!("{} {}", MATERIALS[i * 5 % 8], THINGS[i * 3 % 7]),
            "price": (i * 137 % 391 + 9) as f64 + 0.5,
            "stock": i * 53 % 91,
            "status": "active",
        }));
    }
    let mut new = old.clone();
    for (i, item) in new.iter_mut().enumerate() {
        if i % 4 == 1 {
            let price = item["price"].as_f64().unwrap() * 1.1;
            item["price"] = json!((price * 100.0).round() / 100.0);
        }
        if i % 11 == 3 {
            item["status"] = json!(1);
        }
        if i % 17 == 5 {
            item["discount"] = json!(0.15);
        }
    }
    new.remove(37);
    let stool =
        json!({"id": 2001, "name": "Rattan stool", "price": 89.0, "stock": 12, "status": "active"});
    new.insert(9, stool);
    [old, new].map(|items| text(&json!({ "items": items })))
}

fn with_products(name: &'static str, view: View) -> Film {
    let mut film = Film::new(name);
    let [old, new] = products();
    let documents = [("products-old.json", &*old), ("products-new.json", &*new)];
    film.driver.set_named(documents);
    film.driver.set_view(view);
    film
}

#[test]
#[ignore = "records docs/groups.gif"]
fn films_groups() {
    let mut film = with_products("groups", View::Split);
    film.shot(1800);
    film.click_row(0, 1300);
    film.click_row(2, 1200);
    film.click_row(0, 900);
    film.click_row(1, 1300);
    film.save();
}

#[test]
#[ignore = "records docs/table.gif"]
fn films_table() {
    let mut film = with_products("table", View::Table);
    film.shot(1300);
    film.click("Changed rows only", 1300);
    // The header of the price column, then a changed price.
    let header = pos2(570.0, 99.0);
    film.click_at(header, 1100);
    film.click_at(header, 1300);
    film.click_at(pos2(570.0, 190.0), 1700);
    film.save();
}

#[test]
#[ignore = "records docs/many.gif"]
fn films_many() {
    let base = json!({
        "service": "checkout", "version": "4.2.0", "timeoutMs": 3000, "retries": 3,
        "features": {"newCart": true, "applePay": true, "betaPricing": false},
        "limits": {"maxItems": 50, "maxTotal": 10000},
        "endpoints": {"payments": "https://pay.example.com", "stock": "https://stock.example.com"},
    });
    let mut film = Film::new("many");
    film.driver
        .set_named([("prod.json", &text(&base)), ("", "")]);
    film.driver.set_view(View::Many);
    film.shot(1000);

    let changed = |changes: &[(&str, Value)]| {
        let mut file = base.clone();
        for (path, value) in changes {
            match file.pointer_mut(path) {
                Some(place) => *place = value.clone(),
                None => file[&path[1..]] = value.clone(),
            }
        }
        text(&file)
    };
    let dev = changed(&[
        ("/version", json!("4.3.0-dev")),
        ("/timeoutMs", json!(10000)),
        ("/features/betaPricing", json!(true)),
        ("/endpoints/payments", json!("http://localhost:8081")),
        ("/debug", json!(true)),
    ]);
    let staging = changed(&[
        ("/version", json!("4.3.0-rc1")),
        ("/features/betaPricing", json!(true)),
        (
            "/endpoints/payments",
            json!("https://pay.staging.example.com"),
        ),
    ]);
    let europe = changed(&[("/retries", json!(5)), ("/limits/maxTotal", json!(8000))]);
    for (name, file) in [
        ("dev.json", dev),
        ("staging.json", staging),
        ("prod-eu.json", europe),
    ] {
        film.driver.app().many.add(name, file);
        film.driver.settle();
        film.shot(850);
    }
    film.click("Only where targets disagree", 1500);
    let pair = ManyAction::OpenPair {
        target: 0,
        path: "endpoints.payments".into(),
    };
    film.act(Action::Many(pair), 2200);
    film.save();
}

#[test]
#[ignore = "records docs/options.gif"]
fn films_options() {
    let person = |name: &str, joined: &str| json!({"name": name, "joined": joined});
    let left = json!({"generatedAt": "2026-12-01T08:00:00Z", "people": [
        person("Zofia", "2024-03-01"), person("Adam", "2021-11-15"), person("Maja", "2023-06-30"),
    ]});
    let right = json!({"generatedAt": "2026-12-02T08:00:00Z", "people": [
        person("Adam", "2021-11-15"), person("Maja", "2023-07-01"), person("Zofia", "2024-03-01"),
    ]});
    let mut film = Film::new("options");
    film.driver.set_documents(&text(&left), &text(&right));
    film.driver.set_view(View::Split);
    film.shot(1300);
    film.click_difference("generatedAt", 900);
    film.click("Ignore this path", 1700);
    let by_name = SortSuggestion {
        path: "people".into(),
        field: "name".into(),
    };
    film.act(Action::SortArray(by_name), 2600);
    film.click("Options", 2400);
    film.save();
}

#[test]
#[ignore = "records docs/large.gif"]
fn films_large() {
    const RECORDS: u64 = 1_500_000;
    let record = |id: u64, status: &str, total: f64| {
        let customer = id * 7 % 90_000;
        let city = id % 300;
        format!("{{\"id\":{id},\"customer\":{{\"id\":{customer},\"city\":\"City {city}\"}},\"status\":\"{status}\",\"total\":{total},\"currency\":\"PLN\"}}")
    };
    let mut film = Film::new("large");
    let folder = TestFolder::with_short_path("demo");
    let (mut old, mut new) = (String::new(), String::from("["));
    new.push_str(&record(RECORDS + 1, "open", 12.0));
    for step in 0..RECORDS {
        writeln!(old, "{}", record(step, "open", (step % 900) as f64 + 0.5)).unwrap();
        let id = step * 1_000_003 % RECORDS;
        if id % 40_000 == 7 {
            continue;
        }
        let status = if id % 25 == 0 { "shipped" } else { "open" };
        let extra = if id % 900 == 5 { 1.5 } else { 0.5 };
        write!(new, ",\n{}", record(id, status, (id % 900) as f64 + extra)).unwrap();
    }
    new.push(']');
    film.driver.set_view(View::Large);
    film.shot(500);
    for (side, name, text) in [
        (Side::Left, "orders-old.ndjson", &old),
        (Side::Right, "orders-new.json", &new),
    ] {
        let path = folder.write(name, text);
        film.driver.app().large.set_file(side, &path);
        film.driver.harness.run_steps(2);
        film.shot(700);
    }
    let button = film.place("Compare files", 0).center();
    film.move_to(button);
    film.driver.harness.drag_at(button);
    film.driver.harness.drop_at(button);
    film.driver.harness.run_steps(4);
    // Real time, about three pictures a second.
    while film.driver.app().large.is_running() {
        let start = Instant::now();
        std::thread::sleep(std::time::Duration::from_millis(300));
        film.driver.harness.run_steps(2);
        film.shot(start.elapsed().as_millis() as u32);
    }
    film.driver.settle();
    film.shot(2600);
    film.act(Action::Large(LargeAction::ViewSample(1)), 2600);
    film.act(Action::Large(LargeAction::OpenSample(1)), 2200);
    film.save();
}
