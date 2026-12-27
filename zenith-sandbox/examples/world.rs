#[path = "support/world_app.rs"]
mod world_app;

fn main() {
    zenith::launch::<world_app::InteractiveWorld>().expect("Failed to launch zenith engine loop!");
}
