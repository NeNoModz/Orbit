// Timed region includes validation and destruction. Input allocation and disk IO are excluded.
#[allow(dead_code)]
#[path="../../../crates/jaxe-gpu/src/pipeline/blobs/aurora_payload.rs"]
mod disk;
use std::{hint::black_box, time::Instant, sync::Arc};
fn main() {
    for size in [4096,65536,1048576] {
        let data=vec![42u8;size];
        let file=[disk::header(&data).as_slice(), &data].concat();
        let count=16777216/size;
        let mut times=[vec![],vec![]];
        for trial in 0..22 {
            for side in [trial%2,1-trial%2] {
                let files:Vec<_>=(0..count).map(|_| file.clone()).collect();
                let start=Instant::now();
                for f in files {
                    let payload=disk::Payload::from_disk(black_box(f)).unwrap();
                    if side==0 {
                        let old=Arc::<[u8]>::from(payload.bytes());
                        black_box(old.as_ref());
                    } else {
                        black_box(payload.bytes());
                    }
                }
                if trial>=1 {times[side].push(start.elapsed().as_nanos()/count as u128);}
            }
        }
        for t in &mut times {t.sort_unstable();}
        println!("{size} bytes with copy {} ns borrowed {} ns",times[0][10],times[1][10]);
    }
}
