//! A pane replayed from a recording among a window's live ones
//! ([`Pane`]): its program is long gone, and the window's keyboard and its own
//! time are its viewer's.

use std::{cell::RefCell, rc::Rc};

use serde_json::{Value, json};
use stencil_effects::Effects;
use stencil_markdown_view::Markdown;
use stencil_term::{Config, Inbox, Screen, Silent, SurfaceClock, Terminal};
use stencil_ui::{Document, NodeId, Plugin as _, Tag};
use tern_surface::replay::{Look, Pane};

use crate::support::apc;

/// A window with a field that has the keyboard, over a replayed pane.
struct Window {
	ui:    Document,
	/// The field.
	field: NodeId,
	pane:  Pane,
	term:  Rc<RefCell<Terminal>>,
	/// What the terminal has yet to take in.
	inbox: Inbox,
	/// The last frame the program sent.
	seq:   u64,
	/// The window's time (ms).
	now:   f64,
}

impl Window {
	/// A pane whose program opened a session holding `dock`.
	fn new(dock: Value) -> Self {
		Effects::register();
		Markdown::register();
		let mut ui = Document::new();
		Effects::install(&mut ui);
		stencil_kit::install(&mut ui, &[&stencil_theme_geist::GEIST, &stencil_theme_geist::PRODUCT]);
		stencil_kit::add_sheets(&mut ui, stencil_markdown_view::SHEETS);
		Markdown::install(&mut ui);
		stencil_kit::add_sheets(&mut ui, &[stencil_termview::SHEET]);
		stencil_kit::add_sheets(&mut ui, tern_surface::SHEETS);
		ui.set_viewport(1000.0, 800.0, 1.0);
		let body = ui.body();
		let field = ui.create(Tag::Input);
		ui.append(body, field);
		let screen = Screen::with_config(100, 30, Config { surfaces: true, ..Config::default() });
		let inbox = Inbox::new();
		let term = Rc::new(RefCell::new(Terminal::remote(screen, Silent, &inbox)));
		let look = Look { embedded: true, ..Look::default() };
		let pane = Pane::mount(&mut ui, body, Rc::clone(&term), look);
		let mut window = Self { ui, field, pane, term, inbox, seq: 0, now: 0.0 };
		window.write(&apc("q", &json!({"q": "hello", "v": [1], "app": "omp"})));
		window.write(&apc("o", &json!({"id": "s1", "mode": "inline", "role": "omp.session"})));
		window.ops(json!([
			["add", "main", "s1", null, {"id": "main", "k": "col"}],
			["add", "dock", "s1", null, dock],
		]));
		window.draw(0.0, 0);
		window.ui.focus(field);
		window
	}

	/// Has the terminal take in `bytes`.
	fn write(&self, bytes: &[u8]) {
		self.inbox.push(bytes);
		self.term.borrow_mut().pump();
	}

	/// Has it take in `ops` as one frame of the session.
	fn ops(&mut self, ops: Value) {
		self.seq += 1;
		let frame = json!({"sf": "s1", "s": self.seq, "ops": ops});
		self.write(&apc("f", &frame));
	}

	/// Draws the window `ms` later, the recording at moment `at`; whether the
	/// pane asks for another frame, now or at some time.
	fn draw(&mut self, ms: f64, at: u32) -> bool {
		self.now += ms;
		{
			let mut term = self.term.borrow_mut();
			term.set_surface_clock(SurfaceClock::Recorded(at));
			term.pump();
		}
		let Self { ui, pane, now, .. } = self;
		ui.begin_layout_batch();
		ui.update(*now);
		pane.sync(ui);
		let more = pane.tick(ui);
		ui.update(*now);
		ui.finish_layout(|ui| pane.fit(ui));
		more || ui.next_timer_due().is_some()
	}

	/// The text of the one element of class `class`.
	fn text(&self, class: &str) -> String {
		let found = self.ui.query_all(class).expect("a selector");
		self.ui.text_content(found[0])
	}
}

#[test]
fn a_replayed_program_leaves_the_keyboard_with_the_viewer() {
	let agent = |more: Value| {
		let mut props = json!({"name": "UxDialogs", "status": "running", "collapsible": true});
		let more = more.as_object().expect("props").clone();
		props.as_object_mut().expect("props").extend(more);
		props
	};
	let mut window = Window::new(json!({"id": "dock", "k": "col", "c": [
		{"id": "name", "k": "el", "p": {"tag": "input"}},
		{"id": "agent", "k": "agent", "p": agent(json!({"reveal": 1}))},
		{"id": "tray", "k": "col", "p": {"role": "omp.tray", "focus": 1}, "c": [
			{"id": "card", "k": "row", "p": {"role": "omp.tray.card", "ref": "card", "status": "running"},
				"c": [{"id": "card.name", "k": "text", "p": {"text": "card"}}]},
		]},
	]}));
	// Each of these takes it in the pane of a live program.
	let tape = json!({"id": "layer", "k": "col", "c": [
		{"id": "over", "k": "overlay", "p": {"role": "omp.overlay.tape", "size": "full"}, "c": [
			{"id": "tape", "k": "col", "p": {"role": "omp.tape", "start": 0, "now": 9_000}, "c": [
				{"id": "lane", "k": "col", "p": {"role": "omp.tape.lane", "ref": "a", "name": "a"}},
			]},
		]},
	]});
	for (what, ops) in [
		("a field", json!([["focus", "name"]])),
		("a thread", json!([["set", "agent", {"open": true, "reveal": 2}]])),
		("the tray", json!([["set", "tray", {"focus": 2}]])),
		("the tape", json!([["add", "layer", "s1", null, tape]])),
	] {
		window.ops(ops);
		for _ in 0..3 {
			window.draw(16.0, 1_000);
			assert_eq!(window.ui.focused(), Some(window.field), "{what} took it");
		}
	}
	assert!(window.text(".sf-tape").contains('a'), "it shows all the same");
}

#[test]
fn a_replayed_programs_timers_stand_while_it_is_paused() {
	let mut window = Window::new(json!({"id": "dock", "k": "col", "c": [
		{"id": "timer", "k": "elapsed", "p": {"age": 2_000, "format": "short"}},
	]}));
	let timer = |window: &Window| window.text("[role=timer]");
	assert_eq!(timer(&window), "2.0s");
	assert!(window.draw(1_000.0, 1_000), "it asks for the next tenth");
	assert_eq!(timer(&window), "3.0s");
	window.draw(500.0, 1_000);
	assert!(!window.draw(60_000.0, 1_000), "paused, it asks for nothing");
	assert_eq!(timer(&window), "3.0s");
	window.draw(1_000.0, 5_000);
	assert_eq!(timer(&window), "7.0s", "at four times the speed");
}
