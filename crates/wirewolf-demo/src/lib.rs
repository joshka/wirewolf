//! The scripted demo (`wirewolf_core::demo`) as WebAssembly, so the website can run the real
//! dashboard with no server behind it.
//!
//! [`DemoServer`] holds a [`Hub`] and answers the reads of `docs/api.md` as JSON text.
//! `site/demo/api.js` maps the dashboard's requests onto it. `site/build.mjs` builds both.

use jiff::Timestamp;
use serde::Serialize;
use tokio::sync::broadcast::{Receiver, error::TryRecvError};
use wasm_bindgen::prelude::*;
use wirewolf_core::demo::{self, Demo};
use wirewolf_core::model::Event;
use wirewolf_core::{Hub, brief, export};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(message: &str);
}

fn json<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).expect("model types serialize")
}

fn time(s: Option<String>) -> Option<Timestamp> {
    s.and_then(|s| s.parse().ok())
}

#[wasm_bindgen]
pub struct DemoServer {
    hub: Hub,
    demo: Demo,
    events: Receiver<Event>,
}

#[wasm_bindgen]
impl DemoServer {
    /// Starts the demo in `scenario`, or in `healthy` if there's no such scenario.
    #[wasm_bindgen(constructor)]
    pub fn new(scenario: &str) -> Self {
        std::panic::set_hook(Box::new(|p| console_error(&p.to_string())));
        let scenario = if demo::scenarios().iter().any(|s| s.id == scenario) { scenario } else { "healthy" };
        let hub = Hub::new(demo::meta(scenario));
        let demo = Demo::new(hub.clone(), scenario, Timestamp::now());
        // Subscribed after the first snapshot: new listeners read that from `now`.
        let events = hub.subscribe();
        Self { hub, demo, events }
    }

    pub fn meta(&self) -> String {
        json(&self.hub.meta())
    }

    pub fn now(&self) -> String {
        json(&self.hub.snapshot())
    }

    pub fn config(&self) -> String {
        json(&self.hub.config())
    }

    pub fn history(&self, hop: Option<String>, since: Option<String>, until: Option<String>) -> String {
        json(&self.hub.samples(hop.as_deref(), time(since), time(until)))
    }

    pub fn speed(&self) -> String {
        json(&self.hub.speed_runs())
    }

    pub fn incidents(&self) -> String {
        json(&self.hub.incidents())
    }

    pub fn incident(&self, id: &str) -> Option<String> {
        self.hub.incident(id).map(|i| json(&i))
    }

    pub fn activity(&self) -> String {
        json(&self.hub.activity())
    }

    /// The brief wrapped in a request to explain it, for one incident or the current state.
    pub fn prompt(&self, incident: Option<String>, redact: bool) -> Option<String> {
        let incident = match incident {
            Some(id) => Some(self.hub.incident(&id)?),
            None => None,
        };
        let base = self.hub.config().map_or_else(brief::Options::default, |v| brief::Options::for_config(&v.config));
        brief::of_hub(&self.hub, incident.as_ref(), &brief::Options { redact, ..base }).map(|b| brief::prompt(&b))
    }

    pub fn history_csv(&self, hop: Option<String>, since: Option<String>, until: Option<String>) -> String {
        export::history_csv(&self.hub.samples(hop.as_deref(), time(since), time(until)))
    }

    pub fn incidents_csv(&self) -> String {
        export::incidents_csv(&self.hub.incidents())
    }

    pub fn speed_csv(&self) -> String {
        export::speed_csv(&self.hub.speed_runs())
    }

    /// Milliseconds between calls to [`DemoServer::tick`].
    pub fn tick_ms() -> u32 {
        demo::TICK.as_millis() as u32
    }

    /// Milliseconds between calls to [`DemoServer::step_speed`].
    pub fn speed_step_ms() -> u32 {
        demo::SPEED_STEP.as_millis() as u32
    }

    pub fn tick(&self) {
        self.demo.tick(Timestamp::now());
    }

    pub fn step_speed(&mut self) {
        self.demo.step_speed();
    }

    /// Returns false if a speed test is already running.
    pub fn run_speed(&mut self) -> bool {
        self.demo.run_speed(Timestamp::now())
    }

    /// Returns false if there's no such scenario.
    pub fn set_scenario(&mut self, id: &str) -> bool {
        self.demo.set_scenario(id, Timestamp::now())
    }

    /// The events since the last call, as a JSON array of `{type, data}`.
    pub fn drain(&mut self) -> String {
        let mut events = Vec::new();
        loop {
            match self.events.try_recv() {
                Ok(event) => events.push(event),
                Err(TryRecvError::Lagged(_)) => {}
                Err(TryRecvError::Empty | TryRecvError::Closed) => return json(&events),
            }
        }
    }
}
