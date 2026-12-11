use logilux::{dsp::pipewire::surround_graph, model::PlaybackLayout};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let layout = match std::env::args().nth(1).as_deref() {
        Some("5.1") => PlaybackLayout::Surround51,
        Some("7.1") => PlaybackLayout::Surround71,
        _ => return Err("Pass 5.1 or 7.1".into()),
    };
    println!("{}", surround_graph(layout, uuid::Uuid::new_v4())?);
    Ok(())
}
