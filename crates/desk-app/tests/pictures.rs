//! Pictures of the example, checked against its numbers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{keep, session};
use desk_app::picture::{AtomLines, Below, Names, PictureWish, render_spectrum};
use desk_core::model::SpectrumKind;

fn pixels(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let of = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
    (of(16), of(20))
}

#[test]
fn every_spectrum_becomes_a_picture_an_ai_can_read() {
    let s = session();
    s.work_through();
    use SpectrumKind::{Carbon, Cosy, Dept135, Hmbc, Hsqc, Proton};
    for kind in [Proton, Carbon, Dept135, Cosy, Hsqc, Hmbc] {
        let spectrum = s.spectrum(kind);
        let wish = PictureWish { spectrum: spectrum.id.clone(), names: Names::Ids, ..PictureWish::default() };
        let start = std::time::Instant::now();
        let (png, text) = render_spectrum(&s.app, &wish).unwrap();
        println!("{kind:?}: {} ms, {} kB, {}", start.elapsed().as_millis(), png.len() / 1000, text.en);
        assert_eq!(pixels(&png), (1600, 1200));
        keep(&format!("{}.png", spectrum.label.replace('/', "-")), &png);
    }
    // Too many pixels are not sent.
    let wish = PictureWish { spectrum: s.spectrum(Hmbc).id, pixels: 5000, ..PictureWish::default() };
    assert_eq!(pixels(&render_spectrum(&s.app, &wish).unwrap().0).0, 2000);
}

#[test]
fn sections_and_slices() {
    let s = session();
    s.work_through();
    let hmbc = s.spectrum(SpectrumKind::Hmbc).id;
    let methyl = s.atom(17.83).id;
    let wish = PictureWish {
        spectrum: hmbc.clone(),
        region: Some(vec![[70.0, 10.0], [3.1, 0.6]]),
        names: Names::Ids,
        chosen: vec![methyl],
        ..PictureWish::default()
    };
    let (png, text) = render_spectrum(&s.app, &wish).unwrap();
    println!("{}", text.en);
    keep("section.png", &png);
    let below = [199.95, 163.11, 57.93].map(|at| Below { spectrum: hmbc.clone(), at: Some(at), gain: None });
    let wish = PictureWish {
        spectrum: s.spectrum(SpectrumKind::Proton).id,
        region: Some(vec![[2.95, 2.5]]),
        below: below.to_vec(),
        ..PictureWish::default()
    };
    let (png, text) = render_spectrum(&s.app, &wish).unwrap();
    println!("{}", text.en);
    keep("slices.png", &png);
    let wish = PictureWish {
        spectrum: s.spectrum(SpectrumKind::Carbon).id,
        region: Some(vec![[50.0, 10.0]]),
        below: vec![Below { spectrum: s.spectrum(SpectrumKind::Dept135).id, at: None, gain: None }],
        atoms: AtomLines::None,
        ..PictureWish::default()
    };
    keep("dept.png", &render_spectrum(&s.app, &wish).unwrap().0);
}
