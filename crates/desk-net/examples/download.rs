//! `download <address> <size> <md5> <folder>`: the download as the app does it, for trying it out by hand.
#![allow(clippy::print_stdout)]

use desk_net::{Parts, Patience, Stop, What, fetch};
use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [url, size, md5, folder] = arguments.as_slice() else {
        return Err("usage: download <address> <size> <md5> <folder>".into());
    };
    let what = What { name: url.clone(), size: size.parse()?, md5: md5.clone() };
    let parts = Parts::open(Path::new(folder), &what, 64 << 20)?;
    println!("{} of {} bytes are there", parts.held(), what.size);
    let begun = Instant::now();
    let mut last = Instant::now();
    fetch(url, &parts, Patience::default(), &Stop::default(), &mut |n| {
        if last.elapsed().as_secs() >= 10 {
            last = Instant::now();
            println!("{:4} s {n}", begun.elapsed().as_secs());
        }
    })?;
    println!("arrived after {:.1} s", begun.elapsed().as_secs_f64());
    println!("checksum fits: {:?}", parts.verify(&Stop::default(), &mut |_| {})?);
    println!("checked after {:.1} s", begun.elapsed().as_secs_f64());
    Ok(())
}
