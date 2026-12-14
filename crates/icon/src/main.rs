use std::{env, error::Error, process::ExitCode};

fn main() -> ExitCode {
  match run() {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => {
      eprintln!("Icon rendering failed: {error}");
      ExitCode::FAILURE
    }
  }
}

fn run() -> Result<(), Box<dyn Error>> {
  let mut developer = false;
  let mut output = None;
  for argument in env::args().skip(1) {
    if argument == "--dev" {
      developer = true;
    } else if argument.starts_with('-') || output.is_some() {
      return Err("Usage: tendkit-icon [--dev] <output.png>".into());
    } else {
      output = Some(argument);
    }
  }
  let output = output.ok_or("Usage: tendkit-icon [--dev] <output.png>")?;
  let mut pixmap = resvg::tiny_skia::Pixmap::decode_png(include_bytes!("../../../apps/tendkit-desktop/macos/icon.png"))?;
  if developer {
    let svg = include_str!("../../../apps/tendkit-desktop/macos/badge.svg");
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default(), &resvg::usvg::Resolvers::default())?;
    let mut badge = resvg::tiny_skia::Pixmap::new(pixmap.width(), pixmap.height()).ok_or("Cannot allocate badge bitmap")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut badge.as_mut());
    let paint = resvg::tiny_skia::PixmapPaint { blend_mode: resvg::tiny_skia::BlendMode::SourceAtop, ..Default::default() };
    pixmap.draw_pixmap(0, 0, badge.as_ref(), &paint, resvg::tiny_skia::Transform::identity(), None);
  }
  pixmap.save_png(&output)?;
  println!("Wrote {output}");
  Ok(())
}
