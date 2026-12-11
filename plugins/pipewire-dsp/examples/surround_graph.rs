use logilux::{
    dsp::{FREQUENCIES, pipewire::surround_graph},
    model::PlaybackLayout,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let layout = match args.next().as_deref() {
        Some("5.1") => PlaybackLayout::Surround51,
        Some("7.1") => PlaybackLayout::Surround71,
        _ => return Err("Pass 5.1 or 7.1".into()),
    };
    let mut gains = [0.; 10];
    if let Some(gain) = args.next() {
        let band = FREQUENCIES.iter().position(|&band| band == 1000.).unwrap();
        gains[band] = gain.parse()?;
    }
    if args.next().is_some() {
        return Err("Pass at most one optional 1 kHz EQ gain after the layout".into());
    }
    println!("{}", surround_graph(layout, uuid::Uuid::new_v4(), gains)?);
    Ok(())
}
