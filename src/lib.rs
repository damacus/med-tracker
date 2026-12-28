pub const WORDMARK: &str = env!("MEDTRACKER_WORDMARK");

pub mod app;
pub mod controllers;
mod discovery;
pub mod initializers;
pub mod models;
mod request_trace;
pub mod telemetry;
pub mod views;

#[cfg(test)]
#[path = "../tests/support/template.rs"]
mod template;
