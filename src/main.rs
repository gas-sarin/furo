mod game;
mod ui;
mod wl;

fn main() -> Result<(), Box<dyn std::error::Error>> { wl::run(ui::App::new()) }
